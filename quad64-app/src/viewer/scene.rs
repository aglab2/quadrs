use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use quad64_sm64::{
    CollisionMap, Fast3DModel, LoadedLevel, Mesh, ModelSource, ModelTexture, TextureWrap,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

const COLLISION_OUTLINE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub wrap: [TextureWrap; 2],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneMesh {
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<u32>,
    pub edges: Vec<u32>,
    pub texture: Option<SceneTexture>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub lower: Vec3,
    pub upper: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneModel {
    pub meshes: Vec<SceneMesh>,
    pub outline: Option<SceneMesh>,
    pub bounds: Bounds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaModels {
    pub visual: Option<usize>,
    pub collision: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub id: u64,
    pub models: Vec<SceneModel>,
    pub objects: BTreeMap<u16, usize>,
    pub areas: BTreeMap<u8, AreaModels>,
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn edges(triangles: &[u32]) -> Vec<u32> {
    triangles
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|t| [t[0], t[1], t[1], t[2], t[2], t[0]])
        .collect()
}

fn texture(t: &ModelTexture) -> Option<SceneTexture> {
    let expected = t.width as usize * t.height as usize * 4;
    (expected > 0 && t.rgba.len() == expected).then(|| SceneTexture {
        width: t.width,
        height: t.height,
        rgba: t.rgba.clone(),
        wrap: [t.wrap_s, t.wrap_t],
    })
}

impl SceneMesh {
    fn from_mesh(mesh: &Mesh) -> Self {
        let vertices = mesh
            .positions
            .iter()
            .zip(&mesh.tex_coords)
            .zip(&mesh.colors)
            .map(|((position, uv), color)| Vertex {
                position: *position,
                uv: *uv,
                color: *color,
            })
            .collect();
        Self {
            vertices,
            edges: edges(&mesh.indices),
            triangles: mesh.indices.clone(),
            texture: texture(&mesh.texture),
        }
    }
}

impl SceneModel {
    pub fn from_model(model: &Fast3DModel) -> Self {
        let mut points = model
            .meshes
            .iter()
            .flat_map(|m| &m.positions)
            .map(|p| Vec3::from(*p));
        let first = points.next().unwrap_or(Vec3::NEG_ONE);
        let (lower, upper) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        Self {
            meshes: model.meshes.iter().map(SceneMesh::from_mesh).collect(),
            outline: None,
            bounds: Bounds { lower, upper },
        }
    }

    pub fn from_collision(map: &CollisionMap) -> Self {
        let mesh = |color: [f32; 4], triangles: Vec<u32>| SceneMesh {
            vertices: map
                .vertices
                .iter()
                .map(|v| Vertex {
                    position: v.map(f32::from),
                    uv: [0.0; 2],
                    color,
                })
                .collect(),
            edges: edges(&triangles),
            triangles,
            texture: None,
        };
        let count = map.vertices.len();
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for (i, surface) in map.surfaces.iter().enumerate() {
            let color = surface_color(i);
            for t in surface
                .indices
                .iter()
                .filter(|t| t.iter().all(|i| (*i as usize) < count))
            {
                for index in t {
                    triangles.push(vertices.len() as u32);
                    vertices.push(Vertex {
                        position: map.vertices[*index as usize].map(f32::from),
                        uv: [0.0; 2],
                        color,
                    });
                }
            }
        }
        let outline = mesh(
            COLLISION_OUTLINE,
            map.surfaces
                .iter()
                .flat_map(|s| &s.indices)
                .filter(|t| t.iter().all(|i| (*i as usize) < count))
                .flat_map(|t| t.map(u32::from))
                .collect(),
        );
        let points = || map.vertices.iter().map(|v| Vec3::from(v.map(f32::from)));
        Self {
            bounds: Bounds {
                lower: points().fold(Vec3::ZERO, Vec3::min),
                upper: points().fold(Vec3::ZERO, Vec3::max),
            },
            meshes: vec![SceneMesh {
                edges: edges(&triangles),
                vertices,
                triangles,
                texture: None,
            }],
            outline: Some(outline),
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.meshes.iter().map(|m| m.triangles.len() / 3).sum()
    }
}

fn surface_color(index: usize) -> [f32; 4] {
    let hue = (index as f32 * 0.618_034).fract() * 6.0;
    let level = [0.95, 0.75, 0.55][index % 3];
    let channel = |offset: f32| {
        let h = (hue + offset) % 6.0;
        let ramp = (2.0 - (h - 2.0).abs()).clamp(0.0, 1.0);
        level * (0.35 + 0.65 * ramp)
    };
    [channel(2.0), channel(0.0), channel(4.0), 1.0]
}

impl Scene {
    pub fn from_level(level: &LoadedLevel) -> Self {
        let mut scene = Self {
            id: next_id(),
            models: Vec::new(),
            objects: BTreeMap::new(),
            areas: BTreeMap::new(),
        };
        let mut visual = BTreeMap::new();
        for model in &level.models {
            let index = scene.models.len();
            match model.source {
                ModelSource::Area(id) => {
                    visual.insert(id, index);
                }
                ModelSource::GeoModel(id) | ModelSource::DisplayListModel(id) => {
                    scene.objects.insert(id, index);
                }
            }
            scene.models.push(SceneModel::from_model(&model.model));
        }
        for area in &level.level.areas {
            let collision = scene.models.len();
            scene
                .models
                .push(SceneModel::from_collision(&area.collision));
            scene.areas.insert(
                area.area_id,
                AreaModels {
                    visual: visual.get(&area.area_id).copied(),
                    collision,
                },
            );
        }
        scene
    }

    pub fn empty() -> Self {
        Self {
            id: next_id(),
            models: Vec::new(),
            objects: BTreeMap::new(),
            areas: BTreeMap::new(),
        }
    }

    pub fn object_model(&self, model_id: u16) -> Option<(usize, &SceneModel)> {
        if model_id == 0 {
            return None;
        }
        let index = *self.objects.get(&model_id)?;
        Some((index, self.models.get(index)?))
    }
}
