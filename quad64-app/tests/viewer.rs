mod common;
#[allow(dead_code)]
#[path = "../../quad64-sm64/tests/support/golden.rs"]
mod golden;

use common::{Harness, decomp_fixture, fixture};
use eframe::{egui, wgpu};
use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec2, Vec3, Vec4};
use quad64_app::panels::viewport::{floor_text, surface_rows};
use quad64_app::viewer::floors::{FloorMesh, FloorOverlay, floor_color};
use quad64_app::viewer::formations::FormationCoins;
use quad64_app::viewer::gizmo::Projector;
use quad64_app::viewer::gpu::{Draw, LineVertex};
use quad64_app::viewer::scene::{
    Bounds, SceneMaterial, SceneMesh, SceneModel, SceneObject, ScenePart, Vertex,
};
use quad64_app::viewer::view::{Drag, ViewportState, pick, projector};
use quad64_app::viewer::walls::{ShownWalls, WALL_KINDS, WallMesh, wall_color};
use quad64_app::viewer::{
    Camera, CameraMode, Frame, LookDirection, OrbitTarget, Renderer, Scene, frame_for,
};
use quad64_app::{ItemRef, MenuAction, RomService, Selection, Settings};
use quad64_sm64::{
    AlphaMode, CombinedMaterial, Combiner, CulledFace, Fast3DState, FloorEffect, GeoSource, Light,
    LightSet, ObjectData, ObjectKind, ObjectRef, RomSession, Steepness, TextureFilter,
    Translucency, WallFinder, WallKind, build_geo_model,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const SIZE: [u32; 2] = [640, 480];
const CELLS: [usize; 2] = [80, 60];

fn golden() -> BTreeMap<String, Vec<String>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../quad64-sm64/golden/render.tsv"
    );
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| {
            let mut f = l.split('\t').map(str::to_string);
            (f.next().unwrap(), f.collect())
        })
        .collect()
}

fn regular(index: usize) -> ObjectRef {
    ObjectRef {
        area_id: 1,
        kind: ObjectKind::Regular,
        index,
    }
}

fn direction(name: &str) -> LookDirection {
    match name {
        "TOP" => LookDirection::Top,
        "BOTTOM" => LookDirection::Bottom,
        "LEFT" => LookDirection::Left,
        "RIGHT" => LookDirection::Right,
        "FRONT" => LookDirection::Front,
        "BACK" => LookDirection::Back,
        _ => panic!("{name}"),
    }
}

#[test]
fn camera_matches_the_original_step_by_step() {
    let golden = golden();
    let number = |s: &str| s.parse::<f32>().unwrap();
    let target: Vec<i16> = golden["target"]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
    let target = Some(OrbitTarget {
        position: [target[0], target[1], target[2]],
        y_rotation: target[3],
    });
    let mut camera = Camera::default();
    let steps: Vec<_> = golden
        .iter()
        .filter(|(k, _)| k.starts_with("cam:"))
        .collect();
    assert!(steps.len() > 30);
    let mut pan_offset = Vec3::ZERO;
    for (key, row) in steps {
        let words: Vec<&str> = row[0].split(' ').collect();
        let object = target.filter(|_| camera.mode() == CameraMode::Orbit);
        match words[..] {
            ["start"] => {}
            ["look", x, y] => camera.drag_look(number(x), number(y), object),
            ["pan", x, y] => {
                if camera.mode() == CameraMode::Fly {
                    let (yaw, tilt) = (camera.yaw(), -camera.pitch());
                    let up = Vec3::new(-yaw.sin() * tilt.cos(), tilt.sin(), yaw.cos() * tilt.cos());
                    pan_offset += (Vec3::Y - up) * number(y) * camera.speed * 6.0;
                }
                camera.drag_pan(number(x), number(y), object);
            }
            ["scroll", amount] => camera.advance(number(amount), object),
            ["strafe", side, _] => camera.strafe(number(side)),
            ["speed", speed, "scroll", amount] => {
                camera.speed = number(speed);
                camera.advance(number(amount), object);
            }
            ["direction", name] => {
                camera.speed = 1.0;
                pan_offset = Vec3::ZERO;
                camera.set_mode(CameraMode::Look(direction(name)), None);
            }
            ["orbit"] => camera.set_mode(CameraMode::Orbit, target),
            ["fly"] => camera.set_mode(CameraMode::Fly, None),
            _ => panic!("{key} {row:?}"),
        }
        let mut got = Vec::new();
        got.extend((camera.position() - pan_offset).to_array());
        got.extend((camera.look_at() - pan_offset).to_array());
        got.extend([camera.yaw(), camera.pitch()]);
        got.extend(camera.view().to_cols_array());
        if pan_offset != Vec3::ZERO {
            got.truncate(20);
        }
        for (i, (got, want)) in got.iter().zip(&row[1..]).enumerate() {
            let want = number(want);
            let slack = if i < 8 { 2e-3 } else { 2e-2 };
            let slack = slack + want.abs() * 1e-5;
            assert!(
                (got - want).abs() <= slack,
                "{key} {} value {i}: got {got}, want {want}",
                row[0]
            );
        }
        if words[0] == "pan" && camera.speed != 1.0 {
            camera.speed = 1.0;
        }
    }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

impl Gpu {
    fn new() -> Option<Self> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let Ok(adapter) = adapter else {
            eprintln!("skipping: no GPU adapter");
            return None;
        };
        eprintln!("adapter: {:?}", adapter.get_info().name);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let renderer = Renderer::new(&device);
        Some(Self {
            device,
            queue,
            renderer,
        })
    }

    fn submit(&mut self, frame: &Frame, size: [u32; 2]) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.renderer
            .render(&self.device, &self.queue, &mut encoder, frame, size);
        self.queue.submit([encoder.finish()]);
    }

    fn wait(&self) {
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    }

    fn image(&mut self, frame: &Frame) -> Vec<u8> {
        self.submit(frame, SIZE);
        let bytes_per_row = SIZE[0] * 4;
        assert_eq!(bytes_per_row % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT, 0);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(bytes_per_row * SIZE[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let texture = self.renderer.output().unwrap();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.wait();
        let data = buffer.slice(..).get_mapped_range().unwrap().to_vec();
        save(frame, &data);
        data
    }
}

fn save(frame: &Frame, data: &[u8]) {
    let Some(dir) = std::env::var_os("VIEWER_DUMP") else {
        return;
    };
    let path = std::path::Path::new(&dir).join(format!("{}.rgba", frame.scene.id));
    std::fs::write(path, data).unwrap();
}

fn cells(image: &[u8]) -> Vec<[f32; 3]> {
    let (w, h) = (SIZE[0] as usize, SIZE[1] as usize);
    let (cw, ch) = (w / CELLS[0], h / CELLS[1]);
    let mut out = vec![[0.0; 3]; CELLS[0] * CELLS[1]];
    for (i, px) in image.as_chunks::<4>().0.iter().enumerate() {
        let cell = &mut out[i / w / ch * CELLS[0] + i % w / cw];
        for k in 0..3 {
            cell[k] += f32::from(px[k]) / (cw * ch) as f32;
        }
    }
    out
}

struct Shot {
    key: String,
    camera: Camera,
    selection: Selection,
}

fn shots(session: &RomSession, level: u16, area: u8) -> Vec<Shot> {
    let mut selection = Selection::default();
    let mut camera = Camera::default();
    let shot = |name: &str, camera: &Camera, selection: &Selection| Shot {
        key: format!("{level:02X}:{area:02X}:{name}"),
        camera: camera.clone(),
        selection: selection.clone(),
    };
    let fly = shot("fly", &camera, &selection);
    camera.set_mode(CameraMode::Look(LookDirection::Top), None);
    let top = shot("top", &camera, &selection);
    let id = ObjectRef {
        area_id: area,
        ..regular(1)
    };
    selection.select(ItemRef::Object(id));
    let data = *session.object(id).unwrap().data();
    camera.set_mode(
        CameraMode::Orbit,
        Some(OrbitTarget {
            position: data.position,
            y_rotation: data.rotation[1],
        }),
    );
    vec![fly, top, shot("orbit", &camera, &selection)]
}

#[test]
fn rendered_levels_match_the_original_viewer() {
    if let Some(rom) = fixture() {
        compare_renders(rom);
    }
}

#[test]
fn decomp_levels_render_like_the_retail_rom_in_the_original_viewer() {
    if let Some(rom) = decomp_fixture() {
        compare_renders(rom);
    }
}

// The original shows models as they are stored, in a wide box, and a wider one where there is no model.
// It does not know surfaces with moving textures and water.
fn with_original_objects(session: &RomSession) -> Scene {
    let level = session.level().unwrap();
    let mut scene = Scene::from_session(session);
    for (id, area) in &scene.areas {
        let model = level.area_model(*id).unwrap();
        let mut layout = (**model.geo_layout.as_ref().unwrap()).clone();
        layout.display_lists.retain(|list| list.moving.is_none());
        let mut state = Fast3DState::default();
        let (model, ..) = build_geo_model(session.segments().unwrap(), &mut state, &layout);
        scene.models[area.visual.unwrap()] = SceneModel::from_model(&model);
    }
    for area in scene.areas.values_mut() {
        area.water.clear();
    }
    let around = |low: Vec3, high: Vec3, margin| Bounds {
        lower: low - margin,
        upper: high + margin,
    };
    for (key, object) in &mut scene.objects {
        let model = level
            .model(GeoSource::Model(key.model_id))
            .filter(|_| key.model_id != 0);
        let points = model.into_iter().flat_map(|m| &m.model.meshes);
        let points: Vec<_> = points.flat_map(|m| &m.positions).copied().collect();
        let first = points.first().map_or(Vec3::NEG_ONE, |p| Vec3::from(*p));
        let (low, high) = points
            .into_iter()
            .map(Vec3::from)
            .fold((first, first), |(l, h), p| (l.min(p), h.max(p)));
        *object = SceneObject {
            parts: Vec::new(),
            scale: Vec3::ONE,
            faces_camera: false,
            bounds: match model {
                Some(_) => around(low, high, 25.0),
                None => around(Vec3::ZERO, Vec3::ZERO, 150.0),
            },
            bounds_pivot: None,
        };
        if let Some(model) = model {
            object.parts.push(ScenePart {
                model: scene.models.len(),
                pivot: None,
            });
            scene.models.push(SceneModel::from_model(&model.model));
        }
    }
    scene
}

// The original draws every surface as an opaque texture multiplied by its shade, half a texel off.
// It divides the colors of lights by 256.
fn like_the_original(mut scene: Scene) -> Scene {
    for mesh in scene.models.iter_mut().flat_map(|m| &mut m.meshes) {
        if let Some(texture) = &mut mesh.texture {
            if texture.filter == TextureFilter::Linear {
                let size = [texture.width, texture.height];
                for vertex in &mut mesh.vertices {
                    vertex.uv = [0, 1].map(|i| vertex.uv[i] - 0.5 / size[i] as f32);
                }
            }
            texture.filter = TextureFilter::Linear;
        }
        let mut lighting = mesh.material.inputs.lighting;
        lighting.lights[0].color = lighting.lights[0].color.map(|c| c * 255.0 / 256.0);
        mesh.material = SceneMaterial::default();
        mesh.material.inputs.lighting = lighting;
        mesh.translucency = None;
        for vertex in &mut mesh.vertices {
            vertex.color[3] = 1.0;
        }
    }
    scene
}

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const HALF_GREEN: [f32; 4] = [0.0, 1.0, 0.0, 0.5];
const HALF_BLUE: [f32; 4] = [0.0, 0.0, 1.0, 0.5];

fn screen_quad(z: f32, color: [f32; 4]) -> SceneMesh {
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    SceneMesh {
        vertices: corners
            .map(|[x, y]| Vertex {
                position: [x, y, z],
                uv: [0.0; 2],
                color,
                normal: [0; 4],
            })
            .to_vec(),
        triangles: vec![0, 1, 2, 0, 2, 3],
        ..SceneMesh::default()
    }
}

fn translucent_quad(z: f32, color: [f32; 4], translucency: Translucency) -> SceneMesh {
    let material = CombinedMaterial {
        combiner: Combiner::one_cycle(0xFF_FFFF_FFFE_793C),
        environment: [0; 4],
        primitive: [0; 4],
        primitive_lod: 0,
        alpha: AlphaMode::Translucent,
        translucency: Some(translucency),
    };
    SceneMesh {
        material: SceneMaterial::new(&material, [1.0, 1.0, 0.0, 0.0]),
        translucency: material.translucency,
        ..screen_quad(z, color)
    }
}

fn lit_quad(gpu: &mut Gpu, set: &LightSet, view: Mat4, transform: Mat4, lighting: bool) -> [u8; 3] {
    let mut quad = screen_quad(0.5, [1.0; 4]);
    for vertex in &mut quad.vertices {
        vertex.normal = [0, 0, 127, 0];
    }
    quad.material.inputs.lighting = set.into();
    let mut scene = Scene::empty();
    scene.models.push(SceneModel {
        meshes: vec![quad],
        outline: None,
    });
    let image = gpu.image(&Frame {
        eye: Vec4::ZERO,
        depth_offset: 0.0,
        floors: None,
        walls: None,
        scene: Arc::new(scene),
        view_proj: transform.inverse(),
        view,
        draws: vec![Draw {
            model: 0,
            transform,
            absent: false,
        }],
        lines: Vec::new(),
        clear: [0.0; 3],
        wireframe: false,
        cull_back_faces: false,
        translucency: true,
        lighting,
    });
    let at = ((SIZE[1] / 2 * SIZE[0] + SIZE[0] / 2) * 4) as usize;
    [image[at], image[at + 1], image[at + 2]]
}

fn assert_close(got: [u8; 3], expected: [u8; 3]) {
    let is_close = std::iter::zip(got, expected).all(|(a, b)| a.abs_diff(b) <= 2);
    assert!(is_close, "{got:?} instead of {expected:?}");
}

#[test]
fn lit_surfaces_get_darker_as_they_turn_away_from_the_camera() {
    let Some(mut gpu) = Gpu::new() else { return };
    let set = LightSet {
        ambient: [51; 3],
        lights: vec![Light {
            color: [128, 64, 0],
            direction: [0, 0, 40],
        }],
    };
    let mut is_close = |view, transform, lighting, expected| {
        assert_close(
            lit_quad(&mut gpu, &set, view, transform, lighting),
            expected,
        );
    };
    let turned = |degrees: f32| Mat4::from_rotation_y(degrees.to_radians());
    let facing = [179, 115, 51];
    is_close(Mat4::IDENTITY, Mat4::IDENTITY, true, facing);
    is_close(turned(60.0), Mat4::IDENTITY, true, [115, 83, 51]);
    is_close(Mat4::IDENTITY, turned(60.0), true, [115, 83, 51]);
    is_close(turned(-60.0), turned(60.0), true, facing);
    is_close(turned(180.0), Mat4::IDENTITY, true, [51, 51, 51]);
    is_close(
        Mat4::IDENTITY,
        Mat4::from_scale(Vec3::splat(3.0)),
        true,
        facing,
    );
    is_close(turned(180.0), Mat4::IDENTITY, false, [128, 64, 0]);
}

#[test]
fn every_light_of_a_set_adds_up() {
    let Some(mut gpu) = Gpu::new() else { return };
    let light = |color, direction| Light { color, direction };
    let mut shade = |lights: Vec<Light>| {
        let ambient = [10; 3];
        let set = LightSet { ambient, lights };
        lit_quad(&mut gpu, &set, Mat4::IDENTITY, Mat4::IDENTITY, true)
    };
    let front = [0, 0, 40];
    assert_close(shade(Vec::new()), [10; 3]);
    let three = vec![
        light([100, 0, 0], front),
        light([0, 0, 200], [0, 0, -40]),
        light([0, 100, 0], [40, 0, 40]),
    ];
    assert_close(shade(three), [110, 81, 10]);
    let nine = (0..9).map(|i| light([i * 5, 20, 40], front)).collect();
    assert_close(shade(nine), [190, 190, 255]);
}

#[test]
fn translucent_surfaces_blend_with_what_is_behind_them() {
    let Some(mut gpu) = Gpu::new() else { return };
    let mut center_of = |meshes: Vec<SceneMesh>, translucency: bool| {
        let mut scene = Scene::empty();
        scene.models.push(SceneModel {
            meshes,
            outline: None,
        });
        let image = gpu.image(&Frame {
            eye: Vec4::ZERO,
            depth_offset: 0.0,
            floors: None,
            walls: None,
            scene: Arc::new(scene),
            view_proj: Mat4::IDENTITY,
            view: Mat4::IDENTITY,
            draws: vec![Draw {
                model: 0,
                transform: Mat4::IDENTITY,
                absent: false,
            }],
            lines: Vec::new(),
            clear: [0.0; 3],
            wireframe: false,
            cull_back_faces: false,
            translucency,
            lighting: true,
        });
        let at = ((SIZE[1] / 2 * SIZE[0] + SIZE[0] / 2) * 4) as usize;
        [image[at], image[at + 1], image[at + 2]].map(|c| (f32::from(c) / 255.0 * 4.0).round())
    };
    let surface = Translucency {
        layer: 5,
        culled: None,
        writes_depth: false,
        is_decal: false,
    };
    let green = |z: f32| translucent_quad(z, HALF_GREEN, surface);
    let wall = || screen_quad(0.5, RED);
    assert_eq!(
        center_of(vec![green(0.2), green(0.3), wall()], false),
        [0.0, 4.0, 0.0]
    );
    assert_eq!(center_of(vec![green(0.8), wall()], false), [4.0, 0.0, 0.0]);
    let mut center = |meshes| center_of(meshes, true);

    assert_eq!(center(vec![green(0.2), wall()]), [2.0, 2.0, 0.0]);
    assert_eq!(center(vec![green(0.8), wall()]), [4.0, 0.0, 0.0]);

    let blue = |layer, writes_depth| {
        let style = Translucency {
            layer,
            writes_depth,
            ..surface
        };
        translucent_quad(0.1, HALF_BLUE, style)
    };
    assert_eq!(
        center(vec![blue(6, false), green(0.2), wall()]),
        [1.0, 1.0, 2.0]
    );
    assert_eq!(
        center(vec![blue(4, false), green(0.2), wall()]),
        [1.0, 2.0, 1.0]
    );
    assert_eq!(
        center(vec![blue(4, true), green(0.2), wall()]),
        [2.0, 0.0, 2.0]
    );

    let culled = |face| {
        let style = Translucency {
            culled: Some(face),
            ..surface
        };
        translucent_quad(0.2, HALF_GREEN, style)
    };
    assert_eq!(
        center(vec![culled(CulledFace::Back), wall()]),
        [2.0, 2.0, 0.0]
    );
    assert_eq!(
        center(vec![culled(CulledFace::Front), wall()]),
        [4.0, 0.0, 0.0]
    );
}

fn compare_renders(rom: PathBuf) {
    let Some(mut gpu) = Gpu::new() else { return };
    let golden = golden();
    let settings = Settings {
        lighting: false,
        ..Settings::default()
    };
    let mut session = RomSession::open(rom).unwrap();
    let mut worst: Vec<String> = Vec::new();
    let mut compared = 0;
    for key in golden.keys().filter_map(|k| k.strip_prefix("tri:")) {
        let level = u16::from_str_radix(&key[..2], 16).unwrap();
        let area = u8::from_str_radix(&key[3..], 16).unwrap();
        session.load_level(level).unwrap();
        session.load_area(area).unwrap();
        let scene = with_original_objects(&session);
        let visual = scene.areas[&area].visual.unwrap();
        assert_eq!(
            scene.models[visual].triangle_count().to_string(),
            golden[&format!("tri:{key}")][0]
        );
        let scene = Arc::new(like_the_original(scene));
        for shot in shots(&session, level, area) {
            let view = projector(
                &shot.camera,
                &settings,
                Vec2::new(SIZE[0] as f32, SIZE[1] as f32),
            );
            let frame = frame_for(
                Some(&session),
                scene.clone(),
                &FormationCoins::default(),
                &shot.selection,
                None,
                &settings,
                &view,
            );
            let got = cells(&gpu.image(&frame));
            let want = &golden[&format!("img:{}", shot.key)][0];
            let want: Vec<[f32; 3]> = (0..got.len())
                .map(|i| {
                    [0, 1, 2].map(|k| {
                        let at = (i * 3 + k) * 2;
                        f32::from(u8::from_str_radix(&want[at..at + 2], 16).unwrap())
                    })
                })
                .collect();
            let errors: Vec<f32> = got
                .iter()
                .zip(&want)
                .map(|(g, w)| (0..3).map(|k| (g[k] - w[k]).abs()).sum::<f32>() / 3.0)
                .collect();
            let mean = errors.iter().sum::<f32>() / errors.len() as f32;
            let off = errors.iter().filter(|e| **e > 24.0).count() as f32 / errors.len() as f32;
            eprintln!(
                "{}: mean {mean:.2}/255, cells off {:.2}%",
                shot.key,
                off * 100.0
            );
            if mean > 3.0 || off > 0.02 {
                worst.push(format!(
                    "{}: mean {mean:.2}, off {:.2}%",
                    shot.key,
                    off * 100.0
                ));
            }
            compared += 1;
        }
    }
    assert_eq!(compared, 18);
    assert!(worst.is_empty(), "{worst:#?}");
}

#[test]
fn sky_made_of_tiles_has_no_seams() {
    const SKY_LAYER: u8 = 6;
    const SKY_TILE: [u32; 2] = [32, 64];
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../_testing/EFTJDE.z64");
    if !std::path::Path::new(path).exists() {
        eprintln!("skipping: no {path}");
        return;
    }
    let mut session = RomSession::open(path).unwrap();
    session.load_level(0x09).unwrap();
    let level = session.level().unwrap();
    let scene = Scene::from_session(&session);
    let model = &scene.models[scene.areas[&1].visual.unwrap()];
    let meshes = &level.area_model(1).unwrap().model.meshes;
    let sky: Vec<_> = model
        .meshes
        .iter()
        .zip(meshes)
        .filter(|(_, m)| {
            m.triangle_layers[0] == SKY_LAYER && [m.texture.width, m.texture.height] == SKY_TILE
        })
        .map(|(mesh, _)| mesh)
        .collect();
    assert_eq!(sky.len(), 16);
    for mesh in sky {
        let columns = mesh.vertices.iter().map(|v| v.uv[0] * SKY_TILE[0] as f32);
        let rows = mesh.vertices.iter().map(|v| v.uv[1] * SKY_TILE[1] as f32);
        assert_eq!(columns.clone().fold(f32::MAX, f32::min), 0.5);
        assert_eq!(columns.fold(f32::MIN, f32::max), 31.5);
        assert!(rows.into_iter().all(|row| (0.5..=63.5).contains(&row)));
    }
}

#[test]
fn picking_matches_the_original_color_picking() {
    let Some(rom) = fixture() else { return };
    let golden = golden();
    let settings = Settings::default();
    let mut session = RomSession::open(rom).unwrap();
    let mut bad = Vec::new();
    for key in golden.keys().filter_map(|k| k.strip_prefix("tri:")) {
        let level = u16::from_str_radix(&key[..2], 16).unwrap();
        let area = u8::from_str_radix(&key[3..], 16).unwrap();
        session.load_level(level).unwrap();
        session.load_area(area).unwrap();
        let scene = with_original_objects(&session);
        for shot in shots(&session, level, area) {
            let view = projector(
                &shot.camera,
                &settings,
                Vec2::new(SIZE[0] as f32, SIZE[1] as f32),
            );
            let want: Vec<usize> = golden[&format!("pick:{}", shot.key)][0]
                .split(',')
                .map(|c| c.parse().unwrap())
                .collect();
            let mut mismatched = Vec::new();
            for (i, want) in want.iter().enumerate() {
                let cell = Vec2::new((i % CELLS[0]) as f32, (i / CELLS[0]) as f32);
                let pixel = cell * 8.0 + 4.5;
                let got = pick(
                    &session,
                    &scene,
                    &FormationCoins::default(),
                    &Selection::default(),
                    &settings,
                    &view,
                    pixel,
                );
                let code = got.map_or(0, |id| {
                    let kind = match id.kind {
                        ObjectKind::Regular => 1,
                        ObjectKind::Macro => 2,
                        ObjectKind::Special => 3,
                    };
                    kind * 1000 + id.index
                });
                if code != *want {
                    mismatched.push((i, code, *want));
                }
            }
            let hits = want.iter().filter(|c| **c != 0).count();
            eprintln!("{}: {hits} hits, {} differ", shot.key, mismatched.len());
            if mismatched.len() * 200 > want.len() {
                mismatched.truncate(8);
                bad.push(format!("{}: {mismatched:?}", shot.key));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_placeholder_floor_and_every_render_option_draw() {
    let Some(mut gpu) = Gpu::new() else { return };
    let settings = Settings::default();
    let view = projector(
        &Camera::default(),
        &settings,
        Vec2::new(SIZE[0] as f32, SIZE[1] as f32),
    );
    let selection = Selection::default();
    let empty = Arc::new(Scene::empty());
    let frame = frame_for(
        None,
        empty,
        &FormationCoins::default(),
        &selection,
        None,
        &settings,
        &view,
    );
    let floor = gpu.image(&frame);
    let lit = floor
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[..3] != [0, 0, 0])
        .count();
    assert!(lit > 2000, "{lit}");

    let Some(rom) = fixture() else { return };
    let mut session = RomSession::open(rom).unwrap();
    session.load_level(0x09).unwrap();
    let scene = Arc::new(Scene::from_session(&session));
    let mut image = |settings: &Settings| {
        let frame = frame_for(
            Some(&session),
            scene.clone(),
            &FormationCoins::default(),
            &selection,
            None,
            settings,
            &view,
        );
        gpu.image(&frame)
    };
    let normal = image(&settings);
    let mut seen = vec![normal];
    for change in [
        |s: &mut Settings| s.wireframe = true,
        |s: &mut Settings| s.backface_culling = true,
        |s: &mut Settings| s.lighting = false,
        |s: &mut Settings| s.translucency = false,
        |s: &mut Settings| s.draw_object_models = false,
        |s: &mut Settings| s.render_collision_map = true,
    ] {
        let mut changed = settings.clone();
        change(&mut changed);
        let picture = image(&changed);
        assert!(!seen.contains(&picture));
        seen.push(picture);
    }

    let frame = frame_for(
        Some(&session),
        scene.clone(),
        &FormationCoins::default(),
        &selection,
        None,
        &settings,
        &view,
    );
    let size = [1920, 1080];
    gpu.submit(&frame, size);
    gpu.wait();
    let start = std::time::Instant::now();
    const FRAMES: u32 = 30;
    for _ in 0..FRAMES {
        let frame = frame_for(
            Some(&session),
            scene.clone(),
            &FormationCoins::default(),
            &selection,
            None,
            &settings,
            &view,
        );
        gpu.submit(&frame, size);
        gpu.wait();
    }
    let per_frame = start.elapsed() / FRAMES;
    eprintln!(
        "1920x1080 frame: {per_frame:?}, {} draws",
        frame.draws.len()
    );
}

#[test]
fn objects_outside_the_selected_act_are_gray() {
    let Some(mut gpu) = Gpu::new() else { return };
    let Some(rom) = fixture() else { return };
    let mut session = RomSession::open(rom).unwrap();
    session.load_level(0x09).unwrap();
    let scene = Arc::new(Scene::from_session(&session));
    let objects = session.list_objects(1).unwrap();
    let king = objects
        .iter()
        .find(|e| session.object_name(e.object.data()).unwrap() == "King Bob-omb")
        .unwrap();
    assert_eq!(king.object.data().act_mask(), 1);
    let mut camera = Camera::default();
    let data = king.object.data();
    camera.set_mode(
        CameraMode::Orbit,
        Some(OrbitTarget {
            position: data.position,
            y_rotation: data.rotation[1],
        }),
    );
    let settings = Settings::default();
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    let view = projector(&camera, &settings, size);
    let mut image = |act| {
        let selection = Selection::default();
        let frame = frame_for(
            Some(&session),
            scene.clone(),
            &FormationCoins::default(),
            &selection,
            act,
            &settings,
            &view,
        );
        let absent = frame.draws.iter().filter(|d| d.absent).count();
        let red = frame.lines.iter().filter(|l| l.color[0] == 1.0).count();
        (gpu.image(&frame), absent, red)
    };
    let any = image(None);
    let first = image(Some(1));
    let second = image(Some(2));
    assert_eq!(any.1, 0);
    assert!(second.1 > 0 && first.1 != second.1);
    assert!(any.2 > first.2);
    let grayed = |image: &[u8]| {
        let pixels = any.0.as_chunks::<4>().0.iter();
        pixels
            .zip(image.as_chunks::<4>().0)
            .filter(|(a, b)| a != b && b[0].abs_diff(b[1]) < 3 && b[1].abs_diff(b[2]) < 3)
            .count()
    };
    let (first, second) = (grayed(&first.0), grayed(&second.0));
    eprintln!("gray pixels: {first} in act 1, {second} in act 2");
    assert!(second > first + 300);
}

const DRAWN_WALLS: [(WallKind, u16); 3] = [
    (WallKind::ExposedCeiling, 0x05),
    (WallKind::OutOfBounds, 0x09),
    (WallKind::LeakyWall, 0x09),
];

#[test]
fn invisible_walls_are_drawn_over_the_level() {
    let Some(mut gpu) = Gpu::new() else { return };
    let Some(rom) = fixture() else { return };
    let mut session = RomSession::open(rom).unwrap();
    let settings = Settings::default();
    let selection = Selection::default();
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    for (kind, level) in DRAWN_WALLS {
        session.load_level(level).unwrap();
        let area = session.current_area_id().unwrap();
        let found = session.wall_scene(area, Some(1)).unwrap();
        let walls = WallFinder::default()
            .find(&found, &AtomicBool::new(false))
            .unwrap();
        let mesh = Arc::new(WallMesh::new(&walls, found.engine.scale(), true));
        let layer = mesh
            .layers
            .iter()
            .position(|l| l.kind == kind && !l.mild)
            .unwrap();
        let scene = Arc::new(Scene::from_session(&session));
        let boxes = mesh.layers[layer].boxes.iter().map(|b| {
            let center = (Vec3::from(b.low) + Vec3::from(b.high)) / 2.0;
            (center, Vec3::new(0.7, 0.0, 0.7))
        });
        let strips = mesh.layers[layer].strips.chunks(6).map(|face| {
            let center = face.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / 6.0;
            (center, Vec3::from(face[0].lift).normalize())
        });
        let targets: Vec<_> = boxes.chain(strips).collect();
        let best = targets
            .iter()
            .step_by((targets.len() / 24).max(1))
            .map(|&(target, lift)| {
                let eye = target + lift * 900.0 + Vec3::Y * 300.0;
                let mut view = projector(&Camera::default(), &settings, size);
                view.view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
                let mut frame = frame_for(
                    Some(&session),
                    scene.clone(),
                    &FormationCoins::default(),
                    &selection,
                    None,
                    &settings,
                    &view,
                );
                let without = gpu.image(&frame);
                frame.walls = Some(ShownWalls {
                    mesh: mesh.clone(),
                    layers: vec![layer],
                });
                let with = gpu.image(&frame);
                let [r, g, b] = wall_color(kind).map(|c| f32::from(c) * 0.6);
                let blended = without
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(with.as_chunks::<4>().0)
                    .filter(|(a, b_)| {
                        a != b_
                            && [r, g, b].iter().enumerate().all(|(i, c)| {
                                (f32::from(a[i]) * 0.4 + c - f32::from(b_[i])).abs() <= 2.0
                            })
                    })
                    .count();
                (blended, with)
            })
            .max_by_key(|(blended, _)| *blended)
            .unwrap();
        eprintln!("{kind:?}: {} pixels blended once", best.0);
        if let Some(dir) = std::env::var_os("QUAD64_PICTURES") {
            let path = PathBuf::from(dir).join(format!("{kind:?}.rgba"));
            std::fs::write(path, &best.1).unwrap();
        }
        assert!(best.0 > 200, "{kind:?}: {}", best.0);
    }
}

fn wait_for_walls(h: &mut Harness) -> Arc<WallMesh> {
    let start = std::time::Instant::now();
    loop {
        h.frame(Vec::new());
        let walls = &h.state.viewport.walls;
        if let Some(mesh) = walls.mesh().filter(|_| !walls.is_searching()) {
            return mesh.clone();
        }
        assert!(start.elapsed().as_secs() < 60, "still searching");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn invisible_walls_follow_the_level_and_its_objects() {
    let Some(mut h) = loaded() else { return };
    h.frame(Vec::new());
    assert!(h.state.viewport.walls.shown().is_none());
    h.click("Invisible walls");
    let total = |m: &WallMesh| {
        WALL_KINDS
            .iter()
            .map(|k| m.count(*k, false) + m.count(*k, true))
            .sum::<usize>()
    };
    let with_objects = wait_for_walls(&mut h);
    assert!(total(&with_objects) > 0);
    let all = h.state.viewport.walls.shown().unwrap().layers.len();

    let mild = with_objects.count(WallKind::LeakyWall, true);
    h.click(&format!("Include mild ones ({mild})"));
    assert!(h.state.viewport.walls.shown().unwrap().layers.len() > all);

    h.click("Object collision");
    let level_only = wait_for_walls(&mut h);
    assert_ne!(level_only.id, with_objects.id);
    assert_ne!(total(&level_only), total(&with_objects));

    h.click("Object collision");
    let again = wait_for_walls(&mut h);
    assert_eq!(again.layers, with_objects.layers);

    h.state.apply(MenuAction::LoadLevel(0x18));
    h.frame(Vec::new());
    assert!(h.state.viewport.walls.mesh().is_none());
    let other = wait_for_walls(&mut h);
    assert_ne!(other.layers, again.layers);

    h.click("Invisible walls");
    h.frame(Vec::new());
    assert!(h.state.viewport.walls.shown().is_none());
}

fn view(h: &mut Harness) -> (egui::Rect, Projector) {
    h.frame(Vec::new());
    let rect = h.state.viewport.rect;
    let size = Vec2::new(rect.width(), rect.height());
    (
        rect,
        projector(&h.state.viewport.camera, &h.state.settings, size),
    )
}

fn on_screen(rect: egui::Rect, view: &Projector, point: Vec3) -> egui::Pos2 {
    let p = view.project(point).unwrap();
    rect.min + egui::vec2(p.x, p.y)
}

fn to_screen(h: &mut Harness, id: ObjectRef) -> egui::Pos2 {
    let (rect, view) = view(h);
    let data = *h.state.object(id).unwrap().data();
    on_screen(rect, &view, Vec3::from(data.position.map(f32::from)))
}

fn loaded() -> Option<Harness> {
    let rom = fixture()?;
    let mut h = Harness::new();
    h.size = egui::vec2(1280.0, 800.0);
    assert!(h.state.open_rom(rom));
    h.state.apply(MenuAction::LoadLevel(0x09));
    Some(h)
}

#[test]
fn clicking_and_dragging_the_gizmo_edits_the_object() {
    let Some(mut h) = loaded() else { return };
    let id = regular(1);
    h.state.select_item(ItemRef::Object(id), false);
    h.state
        .viewport
        .camera
        .set_mode(CameraMode::Orbit, orbit(&h, id));
    let at = to_screen(&mut h, id);
    h.state.selection.clear();
    h.click_at(at);
    let Some(ItemRef::Object(picked)) = h.state.selection.primary() else {
        panic!("nothing picked at {at:?}")
    };
    let id = picked;
    h.state
        .viewport
        .camera
        .set_mode(CameraMode::Orbit, orbit(&h, id));
    h.state.viewport.camera.set_mode(CameraMode::Fly, None);
    let before = *h.state.object(id).unwrap().data();
    let origin = to_screen(&mut h, id);

    h.drag(origin + egui::vec2(0.0, -60.0), egui::vec2(0.0, -50.0));
    let moved = *h.state.object(id).unwrap().data();
    assert!(moved.position[1] > before.position[1] + 20, "{moved:?}");
    assert_eq!(moved.position[0], before.position[0]);
    assert_eq!(moved.position[2], before.position[2]);
    let label = h.right_of("Y");
    let shown = h
        .visible()
        .into_iter()
        .find(|(_, p)| *p == label)
        .unwrap()
        .0;
    assert_eq!(shown, moved.position[1].to_string());
    assert!(h.state.service.is_dirty());

    h.click("Rotate");
    let (rect, view) = view(&mut h);
    let gizmo = quad64_app::panels::viewport::current_gizmo(&h.state, &view).unwrap();
    let ring = gizmo.handle(1);
    let free = (0..ring.len())
        .find(|i| {
            let p = view.project(ring[*i]).unwrap();
            gizmo.hit(&view, p) == Some(1)
        })
        .unwrap();
    let from = on_screen(rect, &view, ring[free]);
    let to = on_screen(rect, &view, ring[(free + 4) % 48]);
    h.drag(from, to - from);
    let turned = *h.state.object(id).unwrap().data();
    assert_eq!(turned.position, moved.position);
    let delta = (turned.rotation[1] - before.rotation[1]).rem_euclid(360);
    assert!((15..=40).contains(&delta), "{delta}");
    assert_eq!(turned.rotation[0], before.rotation[0]);

    h.click("Drop to ground");
    let dropped = *h.state.object(id).unwrap().data();
    let session = h.state.service.session().unwrap();
    let map = &session.level().unwrap().area(1).unwrap().collision;
    assert_eq!(dropped.position[1], map.drop_to_ground(moved.position));

    let pad = h.position("Move X/Z");
    h.drag(pad, egui::vec2(10.0, 0.0));
    let slid = *h.state.object(id).unwrap().data();
    assert_ne!(slid.position, dropped.position);
    assert_eq!(slid.position[1], dropped.position[1]);

    h.state.move_objects(&[(id, slid)], [0.0, 300.0, 0.0]);
    h.state.slide_objects(&[(id, slid)], [5.0, -7.0]);
    let [x, y, z] = slid.position;
    let followed = h.state.object(id).unwrap().data().position;
    assert_eq!(followed, [x + 5, y + 300, z - 7]);
}

fn orbit(h: &Harness, id: ObjectRef) -> Option<OrbitTarget> {
    let data = *h.state.object(id)?.data();
    Some(OrbitTarget {
        position: data.position,
        y_rotation: data.rotation[1],
    })
}

#[test]
fn mouse_and_keyboard_move_the_camera() {
    let Some(mut h) = loaded() else { return };
    let empty = view(&mut h).0.left_top() + egui::vec2(30.0, 30.0);
    let start = h.state.viewport.camera.clone();
    h.drag(empty, egui::vec2(40.0, -25.0));
    assert_ne!(h.state.viewport.camera.yaw(), start.yaw());
    assert_eq!(h.state.viewport.camera.position(), start.position());
    assert!(!h.state.service.is_dirty());
    assert_eq!(h.state.viewport.drag, None);

    let before = h.state.viewport.camera.clone();
    h.modifiers = egui::Modifiers::SHIFT;
    h.drag(empty, egui::vec2(40.0, -25.0));
    h.modifiers = egui::Modifiers::NONE;
    assert_eq!(h.state.viewport.camera.yaw(), before.yaw());
    assert_ne!(h.state.viewport.camera.position(), before.position());

    for (key, back) in [
        (egui::Key::W, egui::Key::S),
        (egui::Key::D, egui::Key::A),
        (egui::Key::ArrowUp, egui::Key::ArrowDown),
        (egui::Key::ArrowRight, egui::Key::ArrowLeft),
    ] {
        let from = h.state.viewport.camera.position();
        h.hold(key, 5);
        let there = h.state.viewport.camera.position();
        assert!(there.distance(from) > 100.0, "{key:?}");
        h.hold(back, 5);
        assert!(h.state.viewport.camera.position().distance(from) < 1.0);
    }

    let from = h.state.viewport.camera.position();
    h.scroll(empty, 1.0);
    let moved = h.state.viewport.camera.position().distance(from);
    assert!((moved - 180.0).abs() < 2.0, "{moved}");

    assert!(matches!(h.state.viewport.drag, None | Some(Drag::Look)));
    assert_ne!(h.state.viewport.camera.view(), Mat4::IDENTITY);
}

#[test]
fn floor_effects_follow_the_level_its_objects_and_the_pointer() {
    let Some(mut h) = loaded() else { return };
    let count = |h: &Harness| h.state.viewport.floors.shown().map(|m| m.floors.len());
    let golden = |id: &str| -> usize {
        let row = golden::record("floors", id);
        let walkable = |label: &str| {
            let mut effects = FloorEffect::ALL.into_iter();
            effects.any(|e| e.label() == label && e.is_walkable())
        };
        let effects = row["stand_steep_slide"].as_object().unwrap().iter();
        let counts = effects
            .filter(|(label, _)| walkable(label))
            .flat_map(|(_, c)| c.as_array().unwrap());
        counts.map(|n| n.as_u64().unwrap() as usize).sum()
    };
    assert_eq!(count(&h), None);
    assert!(!h.shows("Floor effects"));
    h.state.settings.render_collision_map = true;
    h.click("Floor effects");
    h.visible();
    let with_objects = count(&h).unwrap();
    assert_eq!(with_objects, golden("09:01:act1"));
    let shown: Vec<String> = h.visible().into_iter().map(|(text, _)| text).collect();
    let has = |label: &str| shown.iter().any(|t| t == label);
    assert!(has("Not slippery (0x15)") && has("Steep jump") && !has("Not slippery"));

    h.click("Object collision");
    h.visible();
    assert_eq!(count(&h), Some(golden("09:01:level")));
    h.click("Object collision");
    h.visible();
    assert_eq!(count(&h), Some(with_objects));

    let (_, projector) = view(&mut h);
    let service = &h.state.service;
    let floors = &h.state.viewport.floors;
    let steps = || (0..40).flat_map(|y| (0..40).map(move |x| Vec2::new(x as f32, y as f32)));
    let hit = steps().find_map(|p| floors.floor_at(service, &projector, p * projector.size / 40.0));
    let text = floor_text(&hit.unwrap(), service.session().unwrap().floor_rules());
    assert!(text[0].contains("(0x") && text.last().unwrap().contains('°'));

    h.state.apply(MenuAction::LoadLevel(0x1B));
    h.visible();
    assert_eq!(count(&h), Some(golden("1B:01:act1")));
    h.state.apply(MenuAction::LoadLevel(0x18));
    h.visible();
    assert_eq!(count(&h), Some(golden("18:01:act1")));
    let floors = h.state.viewport.floors.shown().unwrap();
    let kinds: Vec<u16> = floors.floors.iter().map(|f| f.kind).collect();
    let session = h.state.service.session().unwrap();
    let map = &session.level().unwrap().area(1).unwrap().collision;
    let rows = surface_rows(map, Some(floors), session.floor_rules());
    let listed = |kind| {
        rows.iter()
            .any(|r| r.label.ends_with(&format!("(0x{kind:02X})")))
    };
    assert!(kinds.iter().all(|k| listed(*k)));
    for row in &rows {
        let shades = kinds
            .iter()
            .find(|k| row.label.ends_with(&format!("(0x{k:02X})")));
        let want = shades.map(|k| Steepness::ALL.map(|s| floor_color(*k, s)).to_vec());
        assert_eq!(row.colors.len(), want.as_ref().map_or(1, Vec::len));
        assert!(want.is_none_or(|w| w == row.colors));
    }
    assert!(rows.iter().any(|r| r.colors.len() == 1));
    assert!(floors.floors.iter().all(|f| f.effect != FloorEffect::Death));
    h.state.settings.render_collision_map = false;
    assert!(!h.shows("Floor effects") && !h.shows("Object collision"));
    assert_eq!(count(&h), None);
    h.state.settings.render_collision_map = true;
    h.visible();
    assert!(count(&h).is_some());
    h.click("Floor effects");
    h.visible();
    assert_eq!(count(&h), None);
}

#[test]
fn floor_effects_color_walkable_floors_only() {
    let Some(mut gpu) = Gpu::new() else { return };
    let Some(rom) = fixture() else { return };
    let mut session = RomSession::open(rom).unwrap();
    let settings = Settings {
        render_collision_map: true,
        ..Settings::default()
    };
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    session.load_level(0x16).unwrap();
    let floors = session.wall_scene(1, None).unwrap();
    let lava = floors.floors().find(|f| f.effect == FloorEffect::Burning);
    let target = Vec3::from(lava.unwrap().corners[0].map(f32::from));
    let mut view = projector(&Camera::default(), &settings, size);
    let eye = Vec3::new(0.0, 6000.0, 100.0);
    view.view = glam::camera::rh::view::look_at_mat4(eye, target * 0.1, Vec3::Y);
    let scene = Arc::new(Scene::from_session(&session));
    let selection = Selection::default();
    let mut frame = frame_for(
        Some(&session),
        scene,
        &FormationCoins::default(),
        &selection,
        None,
        &settings,
        &view,
    );
    let close_to = |image: &[u8], kind, steepness| {
        let want = floor_color(kind, steepness);
        let pixels = image.as_chunks::<4>().0.iter();
        let near = |p: &&[u8; 4]| (0..3).all(|i| p[i].abs_diff(want[i]) <= 18);
        pixels.filter(near).count()
    };
    let without = gpu.image(&frame);
    frame.show_floors(1, Arc::new(FloorMesh::new(&floors)));
    let with = gpu.image(&frame);
    let [lava, slides] = [(0x01, Steepness::Stand), (0x00, Steepness::Slide)]
        .map(|(kind, steepness)| [&without, &with].map(|i| close_to(i, kind, steepness)));
    eprintln!("lava: {lava:?}, slides: {slides:?}");
    assert!(lava[0] > 5000 && lava[0] == lava[1], "{lava:?}");
    assert!(slides[1] > slides[0] + 500, "{slides:?}");
}

fn isometric(zoom: f32, center: egui::Vec2, turn: egui::Vec2) -> Camera {
    let mut camera = Camera::default();
    camera.set_mode(CameraMode::Isometric, None);
    camera.drag_look(turn.x, turn.y, None);
    camera.drag_pan(center.x, center.y, None);
    camera.advance(zoom, None);
    camera
}

#[test]
fn isometric_floors_and_objects_are_picked_where_they_are_drawn() {
    let Some(mut gpu) = Gpu::new() else { return };
    let Some(rom) = fixture() else { return };
    let mut service = RomService::new();
    service.open(rom).unwrap();
    service.load_level(0x09).unwrap();
    let settings = Settings {
        draw_object_models: false,
        render_collision_map: true,
        ..Settings::default()
    };
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    let mut floors = FloorOverlay::default();
    floors.enabled = true;
    floors.update(&service, &settings, None);
    let session = service.session().unwrap();
    let mut scene = Scene::from_session(session);
    for model in &mut scene.models {
        model.outline = None;
    }
    let scene = Arc::new(scene);
    for (zoom, center, turn) in [
        (0.0, egui::Vec2::ZERO, egui::Vec2::ZERO),
        (1500.0, egui::Vec2::ZERO, egui::Vec2::ZERO),
        (3000.0, egui::vec2(30.0, 50.0), egui::Vec2::ZERO),
        (500.0, egui::Vec2::ZERO, egui::vec2(170.0, 60.0)),
        (1000.0, egui::Vec2::ZERO, egui::vec2(-90.0, -30.0)),
    ] {
        let view = projector(&isometric(zoom, center, turn), &settings, size);
        let mut selection = Selection::default();
        let draw = |selection: &Selection| {
            let scene = scene.clone();
            let mut frame = frame_for(
                Some(session),
                scene,
                &FormationCoins::default(),
                selection,
                None,
                &settings,
                &view,
            );
            frame.show_floors(1, floors.shown().unwrap().clone());
            frame
        };
        let image = gpu.image(&draw(&selection));
        let pixels = image.as_chunks::<4>().0;
        let mut without_boxes = draw(&selection);
        without_boxes.lines.clear();
        let floor_image = gpu.image(&without_boxes);
        let floor_pixels = floor_image.as_chunks::<4>().0;
        let samples: Vec<(usize, Vec2)> = (0..SIZE[1])
            .step_by(8)
            .flat_map(|y| (0..SIZE[0]).step_by(8).map(move |x| (x, y)))
            .map(|(x, y)| {
                let pixel = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                ((y * SIZE[0] + x) as usize, pixel)
            })
            .collect();
        let hits: Vec<bool> = samples
            .iter()
            .filter_map(|(i, pixel)| Some((i, floors.floor_at(&service, &view, *pixel)?)))
            .map(|(i, floor)| {
                let want = floor_color(floor.kind, floor.steepness);
                (0..3).all(|c| floor_pixels[*i][c].abs_diff(want[c]) <= 24)
            })
            .collect();
        let right = hits.iter().filter(|h| **h).count();
        eprintln!("zoom {zoom}: {right} of {} floors", hits.len());
        assert!(hits.len() > 1000 && right * 100 > hits.len() * 95);

        let picked = samples.iter().find_map(|(_, p)| {
            Some((
                *p,
                pick(
                    session,
                    &scene,
                    &FormationCoins::default(),
                    &selection,
                    &settings,
                    &view,
                    *p,
                )?,
            ))
        });
        let (at, id) = picked.expect("an object is on the screen");
        selection.select(ItemRef::Object(id));
        let selected = gpu.image(&draw(&selection));
        let changed = pixels
            .iter()
            .zip(selected.as_chunks::<4>().0)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| Vec2::new((i % SIZE[0] as usize) as f32, (i / SIZE[0] as usize) as f32));
        let (low, high) = changed.fold((Vec2::MAX, Vec2::MIN), |(l, h), p| (l.min(p), h.max(p)));
        assert!(
            at.cmpge(low - 2.0).all() && at.cmple(high + 2.0).all(),
            "{id} at {at} is drawn in {low} to {high}"
        );
    }
}

#[test]
fn water_and_mist_can_be_turned_off_and_follow_the_act() {
    let Some(rom) = fixture() else { return };
    let mut session = RomSession::open(rom).unwrap();
    let mut drawn = |level, area, act, water, mist| {
        session.load_level(level).unwrap();
        session.load_area(area).unwrap();
        let settings = Settings {
            draw_water: water,
            draw_mist: mist,
            draw_object_models: false,
            ..Settings::default()
        };
        let scene = Arc::new(Scene::from_session(&session));
        let view = projector(&Camera::default(), &settings, Vec2::new(640.0, 480.0));
        let selection = Selection::default();
        let frame = frame_for(
            Some(&session),
            scene,
            &FormationCoins::default(),
            &selection,
            act,
            &settings,
            &view,
        );
        frame.draws.len() - 1
    };
    let (jolly_roger_bay, volcano, moat) = ((0x0C, 1), (0x16, 2), (0x10, 1));
    let mut both = |(level, area), act| drawn(level, area, act, true, true);
    assert_eq!(both(jolly_roger_bay, None), 2);
    assert_eq!(both(jolly_roger_bay, Some(1)), 2);
    assert_eq!(both(jolly_roger_bay, Some(2)), 1);
    assert_eq!(both(moat, None), 1);
    assert_eq!(drawn(0x0C, 1, Some(1), true, false), 1);
    assert_eq!(drawn(0x0C, 1, Some(1), false, true), 1);
    assert_eq!(drawn(0x0C, 1, None, false, false), 0);
    assert_eq!(drawn(volcano.0, volcano.1, None, false, false), 1);
}

#[test]
fn formations_are_drawn_and_picked_as_their_coins() {
    let Some(rom) = fixture() else { return };
    let mut service = RomService::default();
    service.open(&rom).unwrap();
    service.load_level(0x09).unwrap();
    let mut viewport = ViewportState::default();
    let session = service.session().unwrap();
    let id = ObjectRef {
        area_id: 1,
        kind: ObjectKind::Macro,
        index: 28,
    };
    let settings = Settings::default();
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    let nothing = Selection::default();
    let coins = viewport.coins(&service, None);
    let places = coins.of(id).to_vec();
    assert_eq!(places.len(), 5);
    let scene = viewport.scene(&service);
    let draws = |coins: &FormationCoins, act, settings: &Settings| {
        let view = projector(&Camera::default(), settings, size);
        let scene = scene.clone();
        frame_for(Some(session), scene, coins, &nothing, act, settings, &view).draws
    };
    let without = draws(&FormationCoins::default(), None, &settings).len();
    let with = draws(&coins, None, &settings);
    assert!(with.len() >= without + places.len());
    let hidden = Settings {
        draw_object_models: false,
        ..Settings::default()
    };
    assert_eq!(
        draws(&coins, None, &hidden),
        draws(&FormationCoins::default(), None, &hidden)
    );
    let coin_model = scene.coin.parts[0].model;
    let grays = |act| {
        let coins = draws(&coins, act, &settings);
        coins.iter().any(|d| d.model == coin_model && d.absent)
    };
    assert!(!grays(None));
    for place in &places {
        let view = Projector {
            view: look_at_mat4(*place + Vec3::new(1.0, 500.0, 0.0), *place, Vec3::Y),
            ..projector(&Camera::default(), &settings, size)
        };
        let center = size / 2.0;
        let hit = pick(session, &scene, &coins, &nothing, &settings, &view, center);
        assert_eq!(hit, Some(id));
    }
    let origin = session.object(id).unwrap().data().position;
    let origin = Vec3::from(origin.map(f32::from));
    let view = Projector {
        view: look_at_mat4(origin + Vec3::new(1.0, 500.0, 0.0), origin, Vec3::Y),
        ..projector(&Camera::default(), &settings, size)
    };
    let center = size / 2.0;
    let hit = pick(session, &scene, &coins, &nothing, &settings, &view, center);
    assert_eq!(hit, Some(id));
    let lines = |coins: &FormationCoins, selection: &Selection| {
        let scene = scene.clone();
        frame_for(
            Some(session),
            scene,
            coins,
            selection,
            None,
            &settings,
            &view,
        )
        .lines
    };
    let of_color = |lines: &[LineVertex], color| lines.iter().filter(|l| l.color == color).count();
    let mut selected = Selection::default();
    selected.select(ItemRef::Object(id));
    let boxes = lines(&coins, &nothing);
    let bare = lines(&FormationCoins::default(), &nothing);
    let (orange, yellow) = ([1.0, 0.5, 0.0, 1.0], [1.0, 1.0, 0.0, 1.0]);
    assert!(bare.iter().all(|line| boxes.contains(line)));
    assert_eq!(boxes.len() - bare.len(), of_color(&boxes, orange));
    let boxes_selected = lines(&coins, &selected);
    assert_eq!(of_color(&boxes_selected, yellow), 48);
    assert_eq!(
        of_color(&boxes_selected, orange),
        of_color(&boxes, orange) - 24
    );
    let edited = regular(0);
    let mut object = service.session().unwrap().object(edited).unwrap();
    let mut places = |change: &dyn Fn(&mut ObjectData)| {
        change(object.data_mut());
        let session = service.session_mut().unwrap();
        session.edit_object(edited, object).unwrap();
        viewport.coins(&service, None).of(edited).to_vec()
    };
    let before = places(&|data| {
        data.behavior = 0x1300_08EC;
        data.behavior_params = [0, 0x10, 0, 0];
    });
    assert_eq!(before.len(), 5);
    let moved = places(&|data| data.position[0] += 100);
    assert!(
        before
            .iter()
            .zip(&moved)
            .all(|(a, b)| *a + Vec3::X * 100.0 == *b)
    );
    assert_eq!(places(&|data| data.behavior_params[2] = 1), moved[1..]);
}

#[test]
fn objects_that_never_appear_can_be_hidden() {
    let Some(rom) = fixture() else { return };
    let mut session = RomSession::open(rom).unwrap();
    session.load_level(0x09).unwrap();
    let id = regular(0);
    let position = Vec3::from(session.object(id).unwrap().data().position.map(f32::from));
    let hiding = Settings {
        hide_objects_without_acts: true,
        ..Settings::default()
    };
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    let view = Projector {
        view: look_at_mat4(position + Vec3::new(0.0, 3000.0, 1.0), position, Vec3::Y),
        ..projector(&Camera::default(), &hiding, size)
    };
    let shown = |session: &RomSession, selection: &Selection, settings: &Settings| {
        let scene = Arc::new(Scene::from_session(session));
        let hit = pick(
            session,
            &scene,
            &FormationCoins::default(),
            selection,
            settings,
            &view,
            size / 2.0,
        );
        let frame = frame_for(
            Some(session),
            scene,
            &FormationCoins::default(),
            selection,
            None,
            settings,
            &view,
        );
        (frame.draws.len(), frame.lines.len(), hit)
    };
    let nothing = Selection::default();
    let mut selected = Selection::default();
    selected.select(ItemRef::Object(id));
    let all = shown(&session, &nothing, &hiding);
    assert_eq!(all.2, Some(id));
    assert_eq!(all, shown(&session, &nothing, &Settings::default()));

    let mut object = session.object(id).unwrap();
    object.data_mut().set_act_mask(0);
    session.edit_object(id, object).unwrap();
    assert_eq!(shown(&session, &nothing, &Settings::default()), all);
    assert_eq!(shown(&session, &selected, &hiding), all);
    let hidden = shown(&session, &nothing, &hiding);
    assert!(hidden.0 < all.0);
    assert_eq!(hidden.1, all.1 - 24);
    assert_ne!(hidden.2, Some(id));
}

#[test]
fn the_isometric_view_turns_slides_zooms_and_edits() {
    let Some(mut h) = loaded() else { return };
    let mode = h.right_of("Camera Mode:");
    h.click_at(mode);
    h.click("Isometric");
    assert_eq!(h.state.viewport.camera.mode(), CameraMode::Isometric);
    let id = regular(1);
    h.state.select_item(ItemRef::Object(id), false);
    let empty = view(&mut h).0.left_top() + egui::vec2(30.0, 30.0);
    let before = h.state.viewport.camera.clone();
    h.drag(empty, egui::vec2(40.0, -25.0));
    let turned = &h.state.viewport.camera;
    assert!((turned.yaw() - before.yaw()).abs() > 0.3);
    assert!((turned.pitch() - before.pitch()).abs() > 0.18);
    assert_eq!(turned.look_at(), before.look_at());
    for (key, back, right, down) in [
        (egui::Key::W, egui::Key::S, 0.0, 1.0),
        (egui::Key::D, egui::Key::A, -1.0, 0.0),
    ] {
        let from = to_screen(&mut h, id);
        h.hold(key, 5);
        let moved = to_screen(&mut h, id) - from;
        assert!(moved.x * right + moved.y * down > 5.0, "{key:?} {moved}");
        h.hold(back, 5);
        assert!((to_screen(&mut h, id) - from).length() < 1.0);
    }
    let start = to_screen(&mut h, id);
    h.modifiers = egui::Modifiers::SHIFT;
    h.drag(empty, egui::vec2(40.0, -25.0));
    h.modifiers = egui::Modifiers::NONE;
    let moved = to_screen(&mut h, id) - start;
    assert!(moved.x > 30.0 && moved.y < -18.0, "{moved}");
    let start = to_screen(&mut h, id);
    h.state.viewport.camera.drag_pan(40.0, -25.0, None);
    let moved = to_screen(&mut h, id) - start;
    assert!((moved - egui::vec2(40.0, -25.0)).length() < 0.1, "{moved}");

    let (rect, _) = view(&mut h);
    let to_center = rect.center() - to_screen(&mut h, id);
    h.state
        .viewport
        .camera
        .drag_pan(to_center.x, to_center.y, None);
    for notches in [0.0, 8.0, 8.0, -20.0] {
        if notches != 0.0 {
            let (_, before) = view(&mut h);
            h.scroll(empty, notches);
            let (_, after) = view(&mut h);
            let zoom = after.projection.y_axis.y / before.projection.y_axis.y;
            assert_eq!(zoom > 1.0, notches > 0.0, "{zoom}");
        }
        assert!((to_screen(&mut h, id) - rect.center()).length() < 1.0);
        let (_, view) = view(&mut h);
        let gizmo = quad64_app::panels::viewport::current_gizmo(&h.state, &view).unwrap();
        let pixels = gizmo.length / view.world_per_pixel(Vec3::ZERO);
        assert!((pixels - 90.0).abs() < 0.1, "{pixels}");

        let before = *h.state.object(id).unwrap().data();
        let handle = view.project(gizmo.handle(1)[1]).unwrap();
        let from = rect.min + egui::vec2(handle.x, handle.y - 5.0);
        let up = egui::vec2(0.0, -30.0);
        h.drag(from + egui::vec2(0.0, 25.0), up);
        let data = *h.state.object(id).unwrap().data();
        let followed = to_screen(&mut h, id) - rect.center();
        let rounding = 1.0 + 1.0 / view.world_per_pixel(Vec3::ZERO);
        assert!((followed - up).length() < rounding, "{notches}: {followed}");
        assert_eq!(
            [data.position[0], data.position[2]],
            [before.position[0], before.position[2]]
        );
        let session = h.state.service.session_mut().unwrap();
        let mut object = session.object(id).unwrap();
        object.data_mut().position = before.position;
        session.edit_object(id, object).unwrap();
    }

    h.state.viewport.camera.set_mode(CameraMode::Fly, None);
    let (_, fly) = view(&mut h);
    assert_eq!((fly.near, fly.far), (100.0, 100_000.0));
    let depth = fly.view.transform_point3(Vec3::ZERO).z;
    assert!(depth > -100_000.0 && fly.projection.w_axis.w == 0.0);
}

#[test]
fn the_collision_map_has_a_legend_with_the_colors_it_is_drawn_in() {
    let Some(mut h) = loaded() else { return };
    let not_slippery = "Not slippery (0x15)";
    assert!(!h.shows(not_slippery));
    h.state.settings.render_collision_map = true;
    assert!(h.shows(not_slippery));

    let session = h.state.service.session().unwrap();
    let map = &session.level().unwrap().area(1).unwrap().collision;
    let rows = surface_rows(map, None, session.floor_rules());
    let mut listed: Vec<[u8; 3]> = rows.iter().flat_map(|r| r.colors.clone()).collect();
    let model = SceneModel::from_collision(map);
    let mut drawn: Vec<[u8; 3]> = model.meshes[0]
        .vertices
        .iter()
        .map(|v| [0, 1, 2].map(|i| (v.color[i] * 255.0).round() as u8))
        .collect();
    for colors in [&mut listed, &mut drawn] {
        colors.sort();
        colors.dedup();
    }
    assert_eq!(listed, drawn);
    assert_eq!(listed.len(), rows.len());

    let mut split = map.clone();
    split.surfaces.extend(map.surfaces.clone());
    let vertices = SceneModel::from_collision(&split).meshes[0]
        .vertices
        .clone();
    let (first, second) = vertices.split_at(vertices.len() / 2);
    assert!(first.iter().zip(second).all(|(a, b)| a.color == b.color));
    assert_eq!(
        surface_rows(&split, None, session.floor_rules()).len(),
        rows.len()
    );

    h.click("Floor effects");
    assert!(h.shows("Steep jump") && h.shows(not_slippery));
    h.state.settings.render_collision_map = false;
    assert!(!h.shows("Steep jump") && !h.shows(not_slippery));
}

#[test]
fn objects_have_the_size_of_the_game_and_billboards_face_the_camera() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::new();
    assert!(h.state.open_rom(&rom));
    h.state.apply(MenuAction::LoadLevel(0x09));
    let settings = Settings::default();
    let view = projector(&Camera::default(), &settings, Vec2::new(640.0, 480.0));
    let backward = view.view.inverse().z_axis.truncate();
    let transforms = |h: &mut Harness, id: ObjectRef| -> Vec<Mat4> {
        let scene = h.state.viewport.scene(&h.state.service);
        let session = h.state.service.session().unwrap();
        let object = scene.object(session.object(id).unwrap().data()).unwrap();
        let models: Vec<_> = object.parts.iter().map(|p| p.model).collect();
        let position = session.object(id).unwrap().data().position;
        let frame = frame_for(
            Some(session),
            scene.clone(),
            &FormationCoins::default(),
            &Selection::default(),
            None,
            &settings,
            &view,
        );
        let draws = frame.draws.into_iter();
        draws
            .filter(|d| models.contains(&d.model))
            .map(|d| d.transform)
            .filter(|t| {
                t.w_axis
                    .truncate()
                    .distance(Vec3::from(position.map(f32::from)))
                    < 300.0
            })
            .collect()
    };
    let find = |h: &Harness, behavior: u32| {
        let objects = h.state.service.session().unwrap().list_objects(1).unwrap();
        let mut found = objects
            .iter()
            .filter(|e| e.object.data().behavior == behavior);
        found.next().unwrap().id
    };
    let facing = |t: &Mat4| t.z_axis.truncate().normalize().dot(backward) > 0.999;

    let coin = find(&h, 0x1300_3EAC);
    assert!(transforms(&mut h, coin).iter().all(facing));

    let goomba = find(&h, 0x1300_472C);
    let scale = |h: &mut Harness, id| {
        let of = transforms(h, id);
        assert!(of.iter().any(facing) && !of.iter().all(facing));
        of[0].x_axis.length()
    };
    assert!((scale(&mut h, goomba) - 1.5).abs() < 1e-3);

    let session = h.state.service.session_mut().unwrap();
    let small = *session.object(goomba).unwrap().data();
    let changed = regular(1);
    let mut object = session.object(changed).unwrap();
    let huge = object.data_mut();
    huge.model_id = small.model_id;
    huge.behavior = small.behavior;
    huge.behavior_params[1] = 1;
    session.edit_object(changed, object).unwrap();
    assert!((scale(&mut h, changed) - 3.5).abs() < 1e-3);
}
