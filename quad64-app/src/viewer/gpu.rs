use crate::memory::release_unused;
use crate::viewer::floors::FloorMesh;
use crate::viewer::scene::{Scene, SceneCombiner, SceneInputs, SceneMesh, SceneTexture, Vertex};
use crate::viewer::walls::{ShownWalls, StripVertex, WallBox};
use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu::util::DeviceExt;
use eframe::{egui, wgpu};
use glam::{Mat4, Vec4};
use quad64_sm64::{CulledFace, TextureFilter, TextureWrap, Translucency};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, LazyLock};

pub const CORNFLOWER_BLUE: [f64; 3] = [100.0 / 255.0, 149.0 / 255.0, 237.0 / 255.0];
pub const FRAME_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
const LEAK_STENCIL: u32 = 1;
const WALL_CHUNK: usize = 900_000;
const BOX_VERTICES: u32 = 36;
const SAMPLES: u32 = 4;
const DECAL_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: -64,
    slope_scale: -1.0,
    clamp: 0.0,
};

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: Mat4,
    view: Mat4,
    eye: [f32; 4],
    depth_offset: f32,
    is_lighting_on: u32,
    padding: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Draw {
    pub model: usize,
    pub transform: Mat4,
    pub absent: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    transform: Mat4,
    grayness: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub scene: Arc<Scene>,
    pub view_proj: Mat4,
    pub view: Mat4,
    pub eye: Vec4,
    pub depth_offset: f32,
    pub draws: Vec<Draw>,
    pub lines: Vec<LineVertex>,
    pub floors: Option<Arc<FloorMesh>>,
    pub walls: Option<ShownWalls>,
    pub clear: [f64; 3],
    pub wireframe: bool,
    pub cull_back_faces: bool,
    pub lighting: bool,
    pub translucency: bool,
}

impl Frame {
    pub fn show_floors(&mut self, area: u8, floors: Arc<FloorMesh>) {
        if let Some(models) = self.scene.areas.get(&area) {
            for draw in &mut self.draws {
                if draw.model == models.collision {
                    draw.model = models.floors;
                }
            }
        }
        self.floors = Some(floors);
    }
}

type GpuTextures = HashMap<SceneTexture, wgpu::TextureView>;

static BLANK_TEXTURE: LazyLock<SceneTexture> = LazyLock::new(|| SceneTexture {
    width: 1,
    height: 1,
    rgba: [0xFF; 4].into(),
    wrap: [TextureWrap::Repeat; 2],
    filter: TextureFilter::Linear,
});

struct MeshPlace {
    base_vertex: i32,
    triangles: Range<u32>,
    edges: Range<u32>,
    material: u64,
}

struct GpuMesh {
    place: MeshPlace,
    material: wgpu::BindGroup,
    combiner: SceneCombiner,
    translucency: Option<Translucency>,
}

struct GpuModel {
    meshes: Vec<GpuMesh>,
    outline: Option<MeshPlace>,
}

struct GpuScene {
    id: u64,
    models: Vec<GpuModel>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
}

struct Target {
    size: [u32; 2],
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    multisampled: wgpu::TextureView,
    depth: wgpu::TextureView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MeshStyle {
    combiner: SceneCombiner,
    culled: Option<CulledFace>,
    writes_depth: bool,
    is_decal: bool,
    is_wire: bool,
    is_solid: bool,
}

impl MeshStyle {
    fn new(mesh: &GpuMesh, frame: &Frame) -> Self {
        let translucency = mesh.translucency.filter(|_| !frame.wireframe);
        let is_solid = translucency.is_some() && !frame.translucency;
        let forced = (frame.cull_back_faces && !frame.wireframe).then_some(CulledFace::Back);
        Self {
            combiner: mesh.combiner,
            culled: translucency.and_then(|t| t.culled).or(forced),
            writes_depth: is_solid || translucency.is_none_or(|t| t.writes_depth),
            is_decal: translucency.is_some_and(|t| t.is_decal),
            is_wire: frame.wireframe,
            is_solid,
        }
    }
}

struct GpuWalls {
    boxes: Vec<(wgpu::Buffer, u32)>,
    strips: Vec<(wgpu::Buffer, u32)>,
}

struct Pipelines {
    outline: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    boxes: wgpu::RenderPipeline,
    strips: wgpu::RenderPipeline,
    floors: wgpu::RenderPipeline,
}

struct MeshPipelines {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    built: HashMap<MeshStyle, wgpu::RenderPipeline>,
}

pub struct Renderer {
    pipelines: Pipelines,
    mesh_pipelines: MeshPipelines,
    camera: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    samplers: HashMap<([TextureWrap; 2], TextureFilter), wgpu::Sampler>,
    textures: GpuTextures,
    scene: Option<GpuScene>,
    walls: Option<(u64, Vec<GpuWalls>)>,
    floors: Option<(u64, Vec<(wgpu::Buffer, u32)>)>,
    target: Option<Target>,
}

fn address_mode(wrap: TextureWrap) -> wgpu::AddressMode {
    match wrap {
        TextureWrap::Repeat => wgpu::AddressMode::Repeat,
        TextureWrap::ClampToEdge => wgpu::AddressMode::ClampToEdge,
        TextureWrap::MirroredRepeat => wgpu::AddressMode::MirrorRepeat,
    }
}

fn filter_mode(filter: TextureFilter) -> wgpu::FilterMode {
    match filter {
        TextureFilter::Point => wgpu::FilterMode::Nearest,
        TextureFilter::Linear => wgpu::FilterMode::Linear,
    }
}

fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &SceneTexture,
) -> wgpu::TextureView {
    let gpu = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("viewer surface"),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &texture.rgba,
    );
    gpu.create_view(&Default::default())
}

fn wall_buffers<T: Pod>(device: &wgpu::Device, items: &[T]) -> Vec<(wgpu::Buffer, u32)> {
    items
        .chunks(WALL_CHUNK)
        .map(|chunk| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("viewer invisible walls"),
                contents: bytemuck::cast_slice(chunk),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, chunk.len() as u32)
        })
        .collect()
}

const MESH_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 8 => Snorm8x4];
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4];
const MESH_BUFFERS: [Option<wgpu::VertexBufferLayout>; 2] = [
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &MESH_ATTRIBUTES,
    }),
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Instance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &INSTANCE_ATTRIBUTES,
    }),
];

fn solid_depth() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::LessEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

struct PipelineParts<'a> {
    label: &'a str,
    layout: &'a wgpu::PipelineLayout,
    shader: &'a wgpu::ShaderModule,
    vertex: &'a str,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    fragment: &'a str,
    constants: &'a [(&'a str, f64)],
    topology: wgpu::PrimitiveTopology,
    cull_mode: Option<wgpu::Face>,
    blend: Option<wgpu::BlendState>,
    depth: wgpu::DepthStencilState,
}

impl PipelineParts<'_> {
    fn build(self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.label),
            layout: Some(self.layout),
            vertex: wgpu::VertexState {
                module: self.shader,
                entry_point: Some(self.vertex),
                compilation_options: Default::default(),
                buffers: self.buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: self.topology,
                cull_mode: self.cull_mode,
                ..Default::default()
            },
            depth_stencil: Some(self.depth),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: self.shader,
                entry_point: Some(self.fragment),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: self.constants,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: FRAME_FORMAT,
                    blend: self.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

impl MeshPipelines {
    fn new(
        device: &wgpu::Device,
        shader: wgpu::ShaderModule,
        camera: &wgpu::BindGroupLayout,
        texture: &wgpu::BindGroupLayout,
    ) -> Self {
        Self {
            shader,
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("viewer textured"),
                bind_group_layouts: &[Some(camera), Some(texture)],
                immediate_size: 0,
            }),
            built: HashMap::new(),
        }
    }

    fn build(&self, device: &wgpu::Device, style: MeshStyle) -> wgpu::RenderPipeline {
        let SceneCombiner { mode, cycles } = style.combiner;
        let [first_color, first_alpha, second_color, second_alpha] = cycles.map(f64::from);
        PipelineParts {
            label: "viewer mesh",
            layout: &self.layout,
            shader: &self.shader,
            vertex: "mesh_vertex",
            buffers: &MESH_BUFFERS,
            fragment: "mesh_fragment",
            constants: &[
                ("mode", f64::from(mode)),
                ("first_color", first_color),
                ("first_alpha", first_alpha),
                ("second_color", second_color),
                ("second_alpha", second_alpha),
            ],
            topology: if style.is_wire {
                wgpu::PrimitiveTopology::LineList
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            cull_mode: style.culled.map(|face| match face {
                CulledFace::Back => wgpu::Face::Back,
                CulledFace::Front => wgpu::Face::Front,
            }),
            blend: (!style.is_solid).then_some(wgpu::BlendState::ALPHA_BLENDING),
            depth: wgpu::DepthStencilState {
                depth_write_enabled: Some(style.writes_depth),
                bias: if style.is_decal {
                    DECAL_BIAS
                } else {
                    Default::default()
                },
                ..solid_depth()
            },
        }
        .build(device)
    }

    fn prepare(&mut self, device: &wgpu::Device, styles: impl Iterator<Item = MeshStyle>) {
        let missing: HashSet<_> = styles.filter(|s| !self.built.contains_key(s)).collect();
        let built: Vec<_> = missing
            .into_par_iter()
            .map(|style| (style, self.build(device, style)))
            .collect();
        self.built.extend(built);
    }
}

fn pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    camera: &wgpu::BindGroupLayout,
) -> Pipelines {
    use wgpu::PrimitiveTopology::{LineList, TriangleList};
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("viewer lines"),
        bind_group_layouts: &[Some(camera)],
        immediate_size: 0,
    });
    let line_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
    let line_buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<LineVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &line_attributes,
    })];
    let wall_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4];
    let box_buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<WallBox>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wall_attributes,
    })];
    let strip_buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<StripVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wall_attributes,
    })];
    let wall_depth = wgpu::DepthStencilState {
        depth_write_enabled: Some(false),
        bias: wgpu::DepthBiasState {
            constant: -4,
            slope_scale: -2.0,
            clamp: 0.0,
        },
        ..solid_depth()
    };
    let once = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::NotEqual,
        pass_op: wgpu::StencilOperation::Replace,
        ..Default::default()
    };
    let leak_depth = wgpu::DepthStencilState {
        stencil: wgpu::StencilState {
            front: once,
            back: once,
            read_mask: 0xFF,
            write_mask: 0xFF,
        },
        ..wall_depth.clone()
    };
    let build = |label, vertex, buffers: &[_], topology, blend, depth: &wgpu::DepthStencilState| {
        PipelineParts {
            label,
            layout: &layout,
            shader,
            vertex,
            buffers,
            fragment: "line_fragment",
            constants: &[],
            topology,
            cull_mode: None,
            blend,
            depth: depth.clone(),
        }
        .build(device)
    };
    let lines = |label, vertex, buffers: &[_]| {
        build(label, vertex, buffers, LineList, None, &solid_depth())
    };
    let wall = |label, vertex, buffers: &[_], depth| {
        let alpha = Some(wgpu::BlendState::ALPHA_BLENDING);
        build(label, vertex, buffers, TriangleList, alpha, depth)
    };
    Pipelines {
        outline: lines("viewer outline", "outline_vertex", &MESH_BUFFERS),
        lines: lines("viewer lines", "line_vertex", &line_buffers),
        boxes: wall(
            "viewer invisible walls",
            "box_vertex",
            &box_buffers,
            &wall_depth,
        ),
        strips: wall(
            "viewer leaky walls",
            "strip_vertex",
            &strip_buffers,
            &leak_depth,
        ),
        floors: wall(
            "viewer floor effects",
            "strip_vertex",
            &strip_buffers,
            &wall_depth,
        ),
    }
}

fn attachment(
    device: &wgpu::Device,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("viewer target"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewer camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewer texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewer camera"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewer camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        Self {
            pipelines: pipelines(device, &shader, &camera_layout),
            mesh_pipelines: MeshPipelines::new(device, shader, &camera_layout, &texture_layout),
            camera,
            camera_group,
            texture_layout,
            samplers: HashMap::new(),
            textures: GpuTextures::default(),
            scene: None,
            walls: None,
            floors: None,
            target: None,
        }
    }

    fn texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        known: &mut GpuTextures,
        texture: Option<&SceneTexture>,
    ) -> (wgpu::TextureView, wgpu::Sampler) {
        let limit = device.limits().max_texture_dimension_2d;
        let texture = texture
            .filter(|t| t.width <= limit && t.height <= limit)
            .unwrap_or(&BLANK_TEXTURE);
        let (wrap, filter) = (texture.wrap, texture.filter);
        let view = match self.textures.get(texture) {
            Some(view) => view.clone(),
            None => match known.remove_entry(texture) {
                Some((texture, view)) => self.textures.entry(texture).or_insert(view).clone(),
                None => {
                    let view = upload_texture(device, queue, texture);
                    self.textures.insert(texture.clone(), view.clone());
                    view
                }
            },
        };
        let sampler = self.samplers.entry((wrap, filter)).or_insert_with(|| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("viewer surface"),
                address_mode_u: address_mode(wrap[0]),
                address_mode_v: address_mode(wrap[1]),
                mag_filter: filter_mode(filter),
                min_filter: filter_mode(filter),
                ..Default::default()
            })
        });
        (view, sampler.clone())
    }

    fn material(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        known: &mut GpuTextures,
        mesh: &SceneMesh,
        uniform: wgpu::BufferBinding,
    ) -> wgpu::BindGroup {
        let first = self.texture(device, queue, known, mesh.texture.as_ref());
        let second = match &mesh.second_texture {
            Some(texture) => self.texture(device, queue, known, Some(texture)),
            None => first.clone(),
        };
        let resources = [
            wgpu::BindingResource::TextureView(&first.0),
            wgpu::BindingResource::Sampler(&first.1),
            wgpu::BindingResource::TextureView(&second.0),
            wgpu::BindingResource::Sampler(&second.1),
            wgpu::BindingResource::Buffer(uniform),
        ];
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewer material"),
            layout: &self.texture_layout,
            entries: &entries,
        })
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> bool {
        if self.scene.as_ref().is_some_and(|s| s.id == scene.id) {
            return false;
        }
        self.scene = None;
        let mut known = std::mem::take(&mut self.textures);
        let alignment = device.limits().min_uniform_buffer_offset_alignment as usize;
        let stride = size_of::<SceneInputs>().next_multiple_of(alignment);
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut materials: Vec<u8> = Vec::new();
        let mut placed = |mesh: &SceneMesh| {
            let base_vertex = vertices.len() as i32;
            vertices.extend_from_slice(&mesh.vertices);
            let first = indices.len() as u32;
            indices.extend_from_slice(&mesh.triangles);
            let last = indices.len() as u32;
            indices.extend(mesh.edges());
            let (triangles, edges) = (first..last, last..indices.len() as u32);
            let material = materials.len() as u64;
            materials.extend_from_slice(bytemuck::bytes_of(&mesh.material.inputs));
            materials.resize(material as usize + stride, 0);
            MeshPlace {
                base_vertex,
                triangles,
                edges,
                material,
            }
        };
        let places: Vec<_> = scene
            .models
            .iter()
            .map(|model| {
                let shown = model.meshes.iter().filter(|m| !m.triangles.is_empty());
                let outline = model.outline.as_ref().filter(|m| !m.triangles.is_empty());
                (
                    shown.map(|m| (m, placed(m))).collect::<Vec<_>>(),
                    outline.map(&mut placed),
                )
            })
            .collect();
        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let materials = buffer("viewer materials", &materials, wgpu::BufferUsages::UNIFORM);
        let models = places
            .into_iter()
            .map(|(meshes, outline)| GpuModel {
                meshes: meshes
                    .into_iter()
                    .map(|(mesh, place)| {
                        let uniform = wgpu::BufferBinding {
                            buffer: &materials,
                            offset: place.material,
                            size: wgpu::BufferSize::new(size_of::<SceneInputs>() as u64),
                        };
                        GpuMesh {
                            material: self.material(device, queue, &mut known, mesh, uniform),
                            combiner: mesh.material.combiner,
                            translucency: mesh.translucency,
                            place,
                        }
                    })
                    .collect(),
                outline,
            })
            .collect();
        self.scene = Some(GpuScene {
            id: scene.id,
            models,
            vertices: buffer(
                "viewer vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "viewer indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
        });
        true
    }

    fn upload_walls(&mut self, device: &wgpu::Device, shown: Option<&ShownWalls>) {
        let Some(mesh) = shown.map(|s| &s.mesh) else {
            self.walls = None;
            return;
        };
        if self.walls.as_ref().is_some_and(|(id, _)| *id == mesh.id) {
            return;
        }
        let buffers = mesh
            .layers
            .iter()
            .map(|layer| GpuWalls {
                boxes: wall_buffers(device, &layer.boxes),
                strips: wall_buffers(device, &layer.strips),
            })
            .collect();
        self.walls = Some((mesh.id, buffers));
    }

    fn resize(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        let limit = device.limits().max_texture_dimension_2d;
        let size = size.map(|s| s.clamp(1, limit));
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let texture = attachment(
            device,
            size,
            FRAME_FORMAT,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let none = wgpu::TextureUsages::empty();
        self.target = Some(Target {
            size,
            view: view(&texture),
            multisampled: view(&attachment(device, size, FRAME_FORMAT, SAMPLES, none)),
            depth: view(&attachment(device, size, DEPTH_FORMAT, SAMPLES, none)),
            texture,
        });
    }

    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame,
        size: [u32; 2],
    ) {
        if self.upload(device, queue, &frame.scene) {
            release_unused();
        }
        self.upload_walls(device, frame.walls.as_ref());
        self.floors = frame.floors.as_ref().map(|mesh| match self.floors.take() {
            Some((id, buffers)) if id == mesh.id => (id, buffers),
            _ => (mesh.id, wall_buffers(device, &mesh.object_vertices)),
        });
        self.resize(device, size);
        let camera = CameraUniform {
            view_proj: frame.view_proj,
            view: frame.view,
            eye: frame.eye.into(),
            depth_offset: frame.depth_offset,
            is_lighting_on: frame.lighting.into(),
            padding: [0.0; 2],
        };
        queue.write_buffer(&self.camera, 0, bytemuck::bytes_of(&camera));
        let vertex_buffer = |label, contents: &[u8]| {
            (!contents.is_empty()).then(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage: wgpu::BufferUsages::VERTEX,
                })
            })
        };
        let transforms: Vec<Instance> = frame
            .draws
            .iter()
            .map(|d| Instance {
                transform: d.transform,
                grayness: [f32::from(u8::from(d.absent)); 4],
            })
            .collect();
        let instances = vertex_buffer("viewer instances", bytemuck::cast_slice(&transforms));
        let lines = vertex_buffer("viewer lines", bytemuck::cast_slice(&frame.lines));
        let (Some(target), Some(scene)) = (&self.target, &self.scene) else {
            return;
        };
        let mut visible: Vec<(u32, &GpuMesh, MeshStyle)> = (0..)
            .zip(&frame.draws)
            .filter_map(|(i, draw)| Some((i, scene.models.get(draw.model)?)))
            .flat_map(|(i, model)| model.meshes.iter().map(move |mesh| (i, mesh)))
            .map(|(i, mesh)| (i, mesh, MeshStyle::new(mesh, frame)))
            .collect();
        visible.sort_by_key(|(_, mesh, _)| mesh.translucency.map(|t| t.layer));
        let runs = visible.chunk_by(|(_, _, a), (_, _, b)| a == b);
        self.mesh_pipelines
            .prepare(device, runs.clone().map(|run| run[0].2));
        let [r, g, b] = frame.clear;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("viewer"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.multisampled,
                depth_slice: None,
                resolve_target: Some(&target.view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.camera_group, &[]);
        if let Some(instances) = instances.as_ref().filter(|_| scene.indices.size() > 0) {
            pass.set_vertex_buffer(0, scene.vertices.slice(..));
            pass.set_index_buffer(scene.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_vertex_buffer(1, instances.slice(..));
            for run in runs {
                pass.set_pipeline(&self.mesh_pipelines.built[&run[0].2]);
                for (i, mesh, _) in run {
                    let indices = if frame.wireframe {
                        &mesh.place.edges
                    } else {
                        &mesh.place.triangles
                    };
                    pass.set_bind_group(1, &mesh.material, &[]);
                    pass.draw_indexed(indices.clone(), mesh.place.base_vertex, *i..*i + 1);
                }
            }
            if !frame.wireframe {
                pass.set_pipeline(&self.pipelines.outline);
                for (i, draw) in frame.draws.iter().enumerate() {
                    let i = i as u32;
                    let model = scene.models.get(draw.model);
                    if let Some(place) = model.and_then(|m| m.outline.as_ref()) {
                        pass.draw_indexed(place.edges.clone(), place.base_vertex, i..i + 1);
                    }
                }
            }
        }
        for (buffer, count) in self.floors.iter().flat_map(|(_, buffers)| buffers) {
            pass.set_pipeline(&self.pipelines.floors);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let Some(lines) = &lines {
            pass.set_pipeline(&self.pipelines.lines);
            pass.set_vertex_buffer(0, lines.slice(..));
            pass.draw(0..frame.lines.len() as u32, 0..1);
        }
        if let (Some(shown), Some((_, buffers))) = (&frame.walls, &self.walls) {
            pass.set_stencil_reference(LEAK_STENCIL);
            for index in &shown.layers {
                let GpuWalls { boxes, strips } = &buffers[*index];
                pass.set_pipeline(&self.pipelines.boxes);
                for (buffer, count) in boxes {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..BOX_VERTICES, 0..*count);
                }
                pass.set_pipeline(&self.pipelines.strips);
                for (buffer, count) in strips {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            }
        }
    }

    pub fn output(&self) -> Option<&wgpu::Texture> {
        self.target.as_ref().map(|t| &t.texture)
    }
}

struct Blit {
    renderer: Renderer,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    origin: wgpu::Buffer,
    group: Option<([u32; 2], wgpu::BindGroup)>,
}

impl Blit {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("blit.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewer blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewer blit"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let linear = [("linear_target", f64::from(u8::from(format.is_srgb())))];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("viewer blit"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("blit_vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("blit_fragment"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &linear,
                    ..Default::default()
                },
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            renderer: Renderer::new(device),
            pipeline,
            layout,
            origin: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("viewer blit origin"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            group: None,
        }
    }

    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame,
        origin: [f32; 2],
        size: [u32; 2],
    ) {
        self.renderer.render(device, queue, encoder, frame, size);
        let origin = [origin[0], origin[1], 0.0, 0.0];
        queue.write_buffer(&self.origin, 0, bytemuck::bytes_of(&origin));
        let Some(target) = &self.renderer.target else {
            return;
        };
        if self.group.as_ref().is_some_and(|(s, _)| *s == target.size) {
            return;
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewer blit"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&target.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.origin.as_entire_binding(),
                },
            ],
        });
        self.group = Some((target.size, group));
    }
}

pub struct ViewportCallback {
    pub frame: Frame,
    pub rect: egui::Rect,
    pub format: wgpu::TextureFormat,
}

impl CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let scale = screen.pixels_per_point;
        let min = (self.rect.min.to_vec2() * scale).round();
        let max = (self.rect.max.to_vec2() * scale).round();
        let size = [max.x - min.x, max.y - min.y].map(|v| v.max(1.0) as u32);
        resources
            .entry::<Blit>()
            .or_insert_with(|| Blit::new(device, self.format))
            .prepare(device, queue, encoder, &self.frame, min.into(), size);
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        if let Some(blit) = resources.get::<Blit>()
            && let Some((_, group)) = &blit.group
        {
            pass.set_pipeline(&blit.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
