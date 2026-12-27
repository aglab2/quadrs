use crate::settings::Settings;
use crate::viewer::floors::walkable_color;
use crate::viewer::surfaces::surface_color;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use quad64_sm64::{
    AlphaMode, CollisionMap, CombinedMaterial, Fast3DModel, LightSet, MAX_LIGHTS, Mesh,
    ModelTexture, ObjectData, ObjectModel, Pose, RomSession, TextureFilter, TextureWrap,
    Translucency, WaterKind, WaterSurface,
};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const BOX_MARGIN: f32 = 2.0;
const LEAST_BOX_SIZE: f32 = 20.0;
pub const DEFAULT_BOX: Bounds = Bounds {
    lower: Vec3::splat(-50.0),
    upper: Vec3::splat(50.0),
};
const YELLOW_COIN_MODEL: u16 = 0x74;
const COLLISION_OUTLINE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub normal: [i8; 4],
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SceneTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    pub wrap: [TextureWrap; 2],
    pub filter: TextureFilter,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SceneMaterial {
    pub combiner: SceneCombiner,
    pub inputs: SceneInputs,
}

/// Each cycle packs its four selectors from the lowest bits up, 4 bits each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SceneCombiner {
    pub mode: u32,
    pub cycles: [u16; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Pod, Zeroable)]
pub struct SceneInputs {
    pub environment: [f32; 4],
    pub primitive: [f32; 4],
    pub second_uv: [f32; 4],
    pub primitive_lod: f32,
    padding: [u32; 3],
    pub lighting: SceneLighting,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Pod, Zeroable)]
pub struct SceneLight {
    pub color: [f32; 4],
    pub direction: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Pod, Zeroable)]
pub struct SceneLighting {
    pub ambient: [f32; 4],
    pub lights: [SceneLight; MAX_LIGHTS],
    pub count: u32,
    pub is_lit: u32,
    padding: [u32; 2],
}

impl From<&LightSet> for SceneLighting {
    fn from(set: &LightSet) -> Self {
        let color = |c: [u8; 3]| (Vec3::from(c.map(f32::from)) / 255.0).extend(0.0).into();
        let mut lighting = Self {
            ambient: color(set.ambient),
            count: set.lights.len().min(MAX_LIGHTS) as u32,
            is_lit: 1,
            ..Self::default()
        };
        for (to, light) in lighting.lights.iter_mut().zip(&set.lights) {
            let direction = Vec3::from(light.direction.map(f32::from));
            *to = SceneLight {
                color: color(light.color),
                direction: direction.normalize_or_zero().extend(0.0).into(),
            };
        }
        lighting
    }
}

impl SceneCombiner {
    const OPAQUE: u32 = 1;
    const CUTOUT: u32 = 2;
    const TRANSLUCENT: u32 = 3;

    fn new(material: &CombinedMaterial) -> Self {
        let [first, second] = material.combiner.cycles;
        Self {
            cycles: [first.color, first.alpha, second.color, second.alpha].map(|terms| {
                terms
                    .into_iter()
                    .rev()
                    .fold(0, |packed, input| packed << 4 | input as u16)
            }),
            mode: match material.alpha {
                AlphaMode::Opaque => Self::OPAQUE,
                AlphaMode::Cutout => Self::CUTOUT,
                AlphaMode::Translucent => Self::TRANSLUCENT,
            },
        }
    }
}

impl SceneMaterial {
    pub fn new(material: &CombinedMaterial, second_uv: [f32; 4]) -> Self {
        let color = |c: [u8; 4]| c.map(|v| f32::from(v) / 255.0);
        Self {
            combiner: SceneCombiner::new(material),
            inputs: SceneInputs {
                environment: color(material.environment),
                primitive: color(material.primitive),
                second_uv,
                primitive_lod: f32::from(material.primitive_lod) / 256.0,
                ..SceneInputs::default()
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneMesh {
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<u32>,
    pub texture: Option<SceneTexture>,
    pub second_texture: Option<SceneTexture>,
    pub material: SceneMaterial,
    pub translucency: Option<Translucency>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub lower: Vec3,
    pub upper: Vec3,
}

impl Bounds {
    fn around(corners: Option<[[f32; 3]; 2]>) -> Self {
        let Some([low, high]) = corners.map(|c| c.map(Vec3::from)) else {
            return DEFAULT_BOX;
        };
        let center = (low + high) / 2.0;
        let reach = ((high - low) / 2.0 + BOX_MARGIN).max(Vec3::splat(LEAST_BOX_SIZE / 2.0));
        Self {
            lower: center - reach,
            upper: center + reach,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneModel {
    pub meshes: Vec<SceneMesh>,
    pub outline: Option<SceneMesh>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectKey {
    pub model_id: u16,
    pub behavior: u32,
    pub parameter: u8,
}

impl From<&ObjectData> for ObjectKey {
    fn from(data: &ObjectData) -> Self {
        Self {
            model_id: data.model_id,
            behavior: data.behavior,
            parameter: data.behavior_params[1],
        }
    }
}

/// `pivot` is set for a part that faces the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScenePart {
    pub model: usize,
    pub pivot: Option<Vec3>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    pub parts: Vec<ScenePart>,
    pub scale: Vec3,
    pub faces_camera: bool,
    pub bounds: Bounds,
    pub bounds_pivot: Option<Vec3>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaterModel {
    pub kind: WaterKind,
    pub only_act: Option<u8>,
    pub model: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreaModels {
    pub visual: Option<usize>,
    pub visual_offset: Vec3,
    pub water: Vec<WaterModel>,
    pub collision: usize,
    pub floors: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub id: u64,
    pub models: Vec<SceneModel>,
    pub objects: BTreeMap<ObjectKey, SceneObject>,
    pub coin: SceneObject,
    pub areas: BTreeMap<u8, AreaModels>,
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn shown_size(t: &ModelTexture) -> [u32; 2] {
    let axis = |stored: u32, tile: u32, wrap| {
        if wrap == TextureWrap::ClampToEdge {
            stored.max(tile)
        } else {
            stored
        }
    };
    [
        axis(t.width, t.tile[0], t.wrap_s),
        axis(t.height, t.tile[1], t.wrap_t),
    ]
}

// Filtered textures have the centers of their texels at whole coordinates on the console, but at halves on the GPU.
fn center_offset(t: &ModelTexture) -> f32 {
    match t.filter {
        TextureFilter::Point => 0.0,
        TextureFilter::Linear => 0.5,
    }
}

fn texture(t: &ModelTexture) -> Option<SceneTexture> {
    let expected = t.width as usize * t.height as usize * 4;
    if expected == 0 || t.rgba.len() != expected {
        return None;
    }
    let [width, height] = shown_size(t);
    let rgba = if [width, height] == [t.width, t.height] {
        t.rgba.clone()
    } else {
        let stored = |at: u32, size: u32, is_mirrored: bool| {
            if is_mirrored && at / size % 2 == 1 {
                size - 1 - at % size
            } else {
                at % size
            }
        };
        let texel = |x, y| {
            let x = stored(x, t.width, t.is_mirrored[0]);
            let y = stored(y, t.height, t.is_mirrored[1]);
            ((y * t.width + x) * 4) as usize
        };
        (0..height)
            .flat_map(|y| (0..width).map(move |x| texel(x, y)))
            .flat_map(|at| t.rgba[at..at + 4].iter().copied())
            .collect()
    };
    Some(SceneTexture {
        width,
        height,
        rgba,
        wrap: [t.wrap_s, t.wrap_t],
        filter: t.filter,
    })
}

impl SceneMesh {
    pub fn edges(&self) -> impl Iterator<Item = u32> {
        let (triangles, _) = self.triangles.as_chunks::<3>();
        triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[1], t[2], t[2], t[0]])
    }

    fn from_mesh(mesh: &Mesh) -> Self {
        let shown = shown_size(&mesh.texture);
        let stored = [mesh.texture.width, mesh.texture.height];
        let uv_scale = [0, 1].map(|i| stored[i] as f32 / shown[i].max(1) as f32);
        let center = center_offset(&mesh.texture);
        let uv_offset = shown.map(|size| center / size.max(1) as f32);
        let second_uv = mesh
            .second_texture
            .as_ref()
            .map_or([1.0, 1.0, 0.0, 0.0], |second| {
                let second_shown = shown_size(&second.texture).map(|size| size.max(1) as f32);
                let scale = [0, 1].map(|i| shown[i] as f32 / second_shown[i] * second.scale[i]);
                let second_center = center_offset(&second.texture);
                let offset = [0, 1].map(|i| {
                    (second.offset[i] + second_center - center * second.scale[i]) / second_shown[i]
                });
                [scale[0], scale[1], offset[0], offset[1]]
            });
        let normals = mesh.normals.iter().map(|[x, y, z]| [*x, *y, *z, 0]);
        let normals = normals.chain(std::iter::repeat([0; 4]));
        let vertices = mesh
            .positions
            .iter()
            .zip(&mesh.tex_coords)
            .zip(&mesh.colors)
            .zip(normals)
            .map(|(((position, uv), color), normal)| Vertex {
                position: *position,
                uv: [0, 1].map(|i| uv[i] * uv_scale[i] + uv_offset[i]),
                color: *color,
                normal,
            })
            .collect();
        let mut material = mesh
            .combined
            .as_ref()
            .map(|m| SceneMaterial::new(m, second_uv))
            .unwrap_or_default();
        material.inputs.lighting = mesh.lights.as_ref().map(Into::into).unwrap_or_default();
        Self {
            vertices,
            triangles: mesh.indices.clone(),
            texture: texture(&mesh.texture),
            second_texture: mesh
                .second_texture
                .as_ref()
                .and_then(|second| texture(&second.texture)),
            material,
            translucency: mesh.combined.and_then(|m| m.translucency),
        }
    }
}

impl SceneModel {
    pub fn from_model(model: &Fast3DModel) -> Self {
        Self {
            meshes: model.meshes.iter().map(SceneMesh::from_mesh).collect(),
            outline: None,
        }
    }

    pub fn from_collision(map: &CollisionMap) -> Self {
        Self::colored_collision(map, &FloorColors::new())
    }

    fn colored_collision(map: &CollisionMap, floors: &FloorColors) -> Self {
        let mesh = |color: [f32; 4], triangles: Vec<u32>| SceneMesh {
            vertices: map
                .vertices
                .iter()
                .map(|v| Vertex {
                    position: v.map(f32::from),
                    uv: [0.0; 2],
                    color,
                    normal: [0; 4],
                })
                .collect(),
            triangles,
            ..SceneMesh::default()
        };
        let count = map.vertices.len();
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for surface in &map.surfaces {
            for t in surface
                .indices
                .iter()
                .filter(|t| t.iter().all(|i| (*i as usize) < count))
            {
                let corners = t.map(|i| map.vertices[usize::from(i)]);
                let own = floors.get(&(surface.kind, corners)).copied();
                let color = own.unwrap_or_else(|| surface_color(surface.kind));
                let [r, g, b] = color.map(|c| f32::from(c) / 255.0);
                for position in corners {
                    triangles.push(vertices.len() as u32);
                    vertices.push(Vertex {
                        position: position.map(f32::from),
                        uv: [0.0; 2],
                        color: [r, g, b, 1.0],
                        normal: [0; 4],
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
        Self {
            meshes: vec![SceneMesh {
                vertices,
                triangles,
                ..SceneMesh::default()
            }],
            outline: Some(outline),
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.meshes.iter().map(|m| m.triangles.len() / 3).sum()
    }
}

impl SceneObject {
    fn unscaled(model: Option<ObjectModel>, models: &mut Vec<SceneModel>) -> Self {
        let model = model.unwrap_or_default();
        let mut add = |model: &Fast3DModel, pivot| {
            models.push(SceneModel::from_model(model));
            ScenePart {
                model: models.len() - 1,
                pivot,
            }
        };
        let is_empty = model.body.meshes.is_empty();
        let body = (!is_empty).then(|| add(&model.body, None));
        let (corners, bounds_pivot) = match &model.billboards[..] {
            [only] if is_empty => (only.model.visible_bounds(), Some(Vec3::from(only.pivot))),
            _ => (model.visible_bounds(), None),
        };
        let billboards = model
            .billboards
            .iter()
            .map(|b| add(&b.model, Some(Vec3::from(b.pivot))));
        Self {
            parts: body.into_iter().chain(billboards).collect(),
            scale: Vec3::ONE,
            faces_camera: false,
            bounds: Bounds::around(corners),
            bounds_pivot,
        }
    }

    /// Around the object however it is turned about the vertical axis.
    pub fn bounds_any_way(&self) -> Bounds {
        let Bounds { lower, upper } = self.bounds;
        let reach = lower.abs().max(upper.abs());
        let reach = reach.x.max(reach.z);
        Bounds {
            lower: Vec3::new(-reach, lower.y, -reach),
            upper: Vec3::new(reach, upper.y, reach),
        }
    }
}

type FloorColors = HashMap<(u16, [[i16; 3]; 3]), [u8; 3]>;

enum AreaSource<'a> {
    Visual(&'a Arc<Fast3DModel>),
    Collision(&'a CollisionMap),
    Floors(&'a CollisionMap, FloorColors),
}

impl AreaSource<'_> {
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Visual(a), Self::Visual(b)) => Arc::ptr_eq(a, b),
            (Self::Collision(a), Self::Collision(b)) => a == b,
            (Self::Floors(a, x), Self::Floors(b, y)) => a == b && x == y,
            _ => false,
        }
    }

    fn model(&self) -> SceneModel {
        match self {
            Self::Visual(model) => SceneModel::from_model(model),
            Self::Collision(map) => SceneModel::from_collision(map),
            Self::Floors(map, colors) => SceneModel::colored_collision(map, colors),
        }
    }
}

impl WaterModel {
    fn all(session: &RomSession, area: u8, models: &mut Vec<SceneModel>) -> Vec<Self> {
        let mut groups = BTreeMap::<_, Vec<WaterSurface>>::new();
        for surface in session.water_surfaces(area).unwrap_or_default() {
            let group = (surface.kind, surface.only_act);
            groups.entry(group).or_default().push(surface);
        }
        let mut found = Vec::new();
        for ((kind, only_act), surfaces) in groups {
            if let Ok(model) = session.water_model(area, &surfaces) {
                models.push(SceneModel::from_model(&model));
                found.push(Self {
                    kind,
                    only_act,
                    model: models.len() - 1,
                });
            }
        }
        found
    }

    pub fn is_shown(&self, act: Option<u8>, settings: &Settings) -> bool {
        let is_wanted = match self.kind {
            WaterKind::Water => settings.draw_water,
            WaterKind::Mist => settings.draw_mist,
            WaterKind::Ground => true,
        };
        is_wanted && (act.is_none() || self.only_act.is_none() || act == self.only_act)
    }
}

impl Scene {
    pub fn from_session(session: &RomSession) -> Self {
        let mut scene = Self::empty();
        let Ok(level) = session.level() else {
            return scene;
        };
        fn place_of<'a>(source: AreaSource<'a>, sources: &mut Vec<AreaSource<'a>>) -> usize {
            let known = sources.iter().position(|other| source.is_same(other));
            known.unwrap_or_else(|| {
                sources.push(source);
                sources.len() - 1
            })
        }
        let mut sources = Vec::new();
        for area in &level.level.areas {
            let visual = level.area_model(area.area_id);
            let floors = session.wall_scene(area.area_id, None).ok();
            let floor_colors = floors
                .iter()
                .flat_map(|s| s.level_floors())
                .filter_map(|f| Some(((f.kind, f.corners), walkable_color(&f)?)))
                .collect();
            let models = AreaModels {
                visual: visual
                    .map(|visual| place_of(AreaSource::Visual(&visual.model), &mut sources)),
                visual_offset: visual.map_or(Vec3::ZERO, |visual| visual.offset.into()),
                water: Vec::new(),
                collision: place_of(AreaSource::Collision(&area.collision), &mut sources),
                floors: place_of(
                    AreaSource::Floors(&area.collision, floor_colors),
                    &mut sources,
                ),
            };
            scene.areas.insert(area.area_id, models);
        }
        scene.models = sources.par_iter().map(AreaSource::model).collect();
        for (area, models) in &mut scene.areas {
            models.water = WaterModel::all(session, *area, &mut scene.models);
        }
        let mut seen = HashSet::new();
        let looks: Vec<_> = Self::placed(session)
            .filter(|data| seen.insert(ObjectKey::from(data)))
            .map(|data| (ObjectKey::from(&data), session.object_look(&data)))
            .collect();
        let mut seen = HashSet::new();
        let poses: Vec<_> = looks
            .iter()
            .map(|(key, look)| (key.model_id, look.pose))
            .filter(|pose| seen.insert(*pose))
            .collect();
        let built: Vec<_> = poses
            .par_iter()
            .with_max_len(1)
            .map(|(model_id, pose)| {
                let mut models = Vec::new();
                let model = session.object_model(*model_id, *pose);
                (SceneObject::unscaled(model, &mut models), models)
            })
            .collect();
        let mut posed = HashMap::new();
        for (pose, (mut object, models)) in poses.into_iter().zip(built) {
            for part in &mut object.parts {
                part.model += scene.models.len();
            }
            scene.models.extend(models);
            posed.insert(pose, object);
        }
        for (key, look) in looks {
            let object = SceneObject {
                scale: look.scale.into(),
                faces_camera: look.faces_camera,
                ..posed[&(key.model_id, look.pose)].clone()
            };
            scene.objects.insert(key, object);
        }
        let coin = session.object_model(YELLOW_COIN_MODEL, Pose::default());
        scene.coin = SceneObject {
            faces_camera: true,
            ..SceneObject::unscaled(coin, &mut scene.models)
        };
        scene
    }

    fn placed(session: &RomSession) -> impl Iterator<Item = ObjectData> {
        let areas = session.level().map(|l| l.area_ids()).unwrap_or_default();
        areas
            .into_iter()
            .filter_map(|area| session.list_objects(area).ok())
            .flatten()
            .map(|entry| *entry.object.data())
    }

    pub fn has_all_objects(&self, session: &RomSession) -> bool {
        Self::placed(session).all(|data| self.objects.contains_key(&ObjectKey::from(&data)))
    }

    pub fn empty() -> Self {
        Self {
            id: next_id(),
            models: Vec::new(),
            objects: BTreeMap::new(),
            coin: SceneObject::unscaled(None, &mut Vec::new()),
            areas: BTreeMap::new(),
        }
    }

    pub fn object(&self, data: &ObjectData) -> Option<&SceneObject> {
        self.objects.get(&ObjectKey::from(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quad64_sm64::{Combiner, SecondTexture};

    #[test]
    fn clamped_tiles_repeat_the_stored_texture_up_to_the_tile_edge() {
        let mesh = |wrap, is_mirrored| Mesh {
            texture: ModelTexture {
                address: 0x0700_0000,
                format: Some(0x10),
                width: 2,
                height: 1,
                stored: [2, 1],
                tile: [5, 1],
                is_partial: false,
                is_mirrored: [is_mirrored, false],
                rgba: [1, 1, 1, 1, 2, 2, 2, 2].into(),
                wrap_s: wrap,
                wrap_t: TextureWrap::Repeat,
                filter: TextureFilter::Point,
            },
            second_texture: None,
            combined: None,
            positions: vec![[0.0; 3]],
            tex_coords: vec![[2.5, 1.0]],
            colors: vec![[1.0; 4]],
            normals: Vec::new(),
            lights: None,
            indices: vec![0; 3],
            triangle_layers: vec![1],
        };
        let clamped = SceneMesh::from_mesh(&mesh(TextureWrap::ClampToEdge, false));
        let texture = clamped.texture.unwrap();
        let columns: Vec<u8> = texture.rgba.iter().step_by(4).copied().collect();
        assert_eq!(columns, [1, 2, 1, 2, 1]);
        assert_eq!(clamped.vertices[0].uv, [1.0, 1.0]);
        let mirrored = SceneMesh::from_mesh(&mesh(TextureWrap::ClampToEdge, true));
        let texture = mirrored.texture.unwrap();
        let columns: Vec<u8> = texture.rgba.iter().step_by(4).copied().collect();
        assert_eq!(columns, [1, 2, 2, 1, 1]);
        let repeated = SceneMesh::from_mesh(&mesh(TextureWrap::Repeat, false));
        assert_eq!(repeated.texture.unwrap().width, 2);
        assert_eq!(repeated.vertices[0].uv, [2.5, 1.0]);
    }

    #[test]
    fn whole_coordinates_are_centers_of_filtered_texels() {
        let texture = |size, filter| ModelTexture {
            address: 0x0700_0000,
            format: Some(0x10),
            width: size,
            height: size,
            stored: [size; 2],
            tile: [size; 2],
            is_partial: false,
            is_mirrored: [false; 2],
            rgba: vec![0xFF; (size * size * 4) as usize].into(),
            wrap_s: TextureWrap::Repeat,
            wrap_t: TextureWrap::Repeat,
            filter,
        };
        let combined = CombinedMaterial {
            combiner: Combiner::one_cycle(0),
            environment: [0; 4],
            primitive: [0; 4],
            primitive_lod: 0,
            alpha: AlphaMode::Opaque,
            translucency: None,
        };
        let texels = |filter| {
            let mesh = SceneMesh::from_mesh(&Mesh {
                texture: texture(4, filter),
                second_texture: Some(SecondTexture {
                    texture: texture(8, filter),
                    scale: [2.0; 2],
                    offset: [1.0; 2],
                }),
                combined: Some(combined),
                positions: vec![[0.0; 3]],
                tex_coords: vec![[0.75; 2]],
                colors: vec![[1.0; 4]],
                normals: Vec::new(),
                lights: None,
                indices: vec![0; 3],
                triangle_layers: vec![1],
            });
            let [scale, _, offset, _] = mesh.material.inputs.second_uv;
            let uv = mesh.vertices[0].uv[0];
            [uv * 4.0, (uv * scale + offset) * 8.0]
        };
        assert_eq!(texels(TextureFilter::Linear), [3.5, 7.5]);
        assert_eq!(texels(TextureFilter::Point), [3.0, 7.0]);
    }
}
