use crate::selection::{ItemRef, Selection};
use crate::service::RomService;
use crate::settings::Settings;
use crate::viewer::camera::{Camera, CameraMode, OrbitTarget};
use crate::viewer::floors::FloorOverlay;
use crate::viewer::formations::FormationCoins;
use crate::viewer::gizmo::{GizmoMode, Projector};
use crate::viewer::gpu::{CORNFLOWER_BLUE, Draw, Frame, LineVertex};
use crate::viewer::picking::{is_parallel, nearest};
use crate::viewer::scene::{Bounds, DEFAULT_BOX, Scene, SceneObject};
use crate::viewer::walls::WallOverlay;
use eframe::{egui, wgpu};
use glam::{Mat4, Vec2, Vec3};
use quad64_sm64::{ObjectData, ObjectEntry, ObjectKind, ObjectRef, RomSession};
use std::sync::Arc;

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const LIME: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const YELLOW: [f32; 4] = [1.0, 1.0, 0.0, 1.0];
const ORANGE: [f32; 4] = [1.0, 0.5, 0.0, 1.0];
const GRAY: [f32; 4] = [0.4, 0.4, 0.4, 1.0];
const FLOOR: [f32; 4] = [0.35, 0.35, 0.4, 1.0];
const FLOOR_EXTENT: i32 = 10_000;
const FLOOR_STEP: usize = 500;
const SELECTED_SCALE: f32 = 1.001;

#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    Look,
    Pan,
    Gizmo {
        axis: usize,
        mode: GizmoMode,
        press: Vec2,
        last: Vec2,
        total: f32,
        start: Vec<(ObjectRef, ObjectData)>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PadDrag {
    pub offset: Vec2,
    pub start: Vec<(ObjectRef, ObjectData)>,
}

pub struct ViewportState {
    pub camera: Camera,
    pub format: Option<wgpu::TextureFormat>,
    pub gizmo: GizmoMode,
    pub drag: Option<Drag>,
    pub pad: Option<PadDrag>,
    pub keep_on_ground: bool,
    pub object_speed: f32,
    pub rect: egui::Rect,
    pub takes_keys: bool,
    pub walls: WallOverlay,
    pub floors: FloorOverlay,
    scene: Option<([u64; 2], Arc<Scene>)>,
    coins: Option<(CoinsKey, Arc<FormationCoins>)>,
}

type CoinsKey = ([u64; 2], u8, u8);

fn revision(service: &RomService) -> [u64; 2] {
    let session = service.session();
    let level = session.and_then(|s| s.level().ok());
    [
        level.map_or(0, |l| l.revision),
        session.map_or(0, RomSession::revision),
    ]
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            format: None,
            gizmo: GizmoMode::default(),
            drag: None,
            pad: None,
            keep_on_ground: false,
            object_speed: 1.0,
            rect: egui::Rect::NOTHING,
            takes_keys: false,
            walls: WallOverlay::default(),
            floors: FloorOverlay::default(),
            scene: None,
            coins: None,
        }
    }
}

impl ViewportState {
    pub fn steps_objects(&mut self) -> bool {
        std::mem::take(&mut self.takes_keys)
            && self.camera.mode() != CameraMode::Fly
            && !matches!(self.drag, Some(Drag::Gizmo { .. }))
    }

    pub fn scene(&mut self, service: &RomService) -> Arc<Scene> {
        let session = service.session();
        let revision = revision(service);
        if let Some((known, scene)) = &mut self.scene
            && known[0] == revision[0]
            && (known[1] == revision[1] || session.is_none_or(|s| scene.has_all_objects(s)))
        {
            *known = revision;
            return scene.clone();
        }
        let scene = Arc::new(session.map_or_else(Scene::empty, Scene::from_session));
        self.scene = Some((revision, scene.clone()));
        scene
    }

    pub fn coins(&mut self, service: &RomService, act: Option<u8>) -> Arc<FormationCoins> {
        let Some((session, area)) = service.session().zip(service.current_area_id()) else {
            return Arc::default();
        };
        let key = (revision(service), area, service.game_act(act));
        if let Some((known, coins)) = &self.coins
            && *known == key
        {
            return coins.clone();
        }
        let coins = Arc::new(FormationCoins::new(session, area, key.2));
        self.coins = Some((key, coins.clone()));
        coins
    }
}

pub fn object_transform(data: &ObjectData) -> Mat4 {
    let [x, y, z] = data.rotation.map(|r| f32::from(r).to_radians());
    Mat4::from_translation(Vec3::from(data.position.map(f32::from)))
        * Mat4::from_rotation_x(x)
        * Mat4::from_rotation_y(y)
        * Mat4::from_rotation_z(z)
}

struct Placement {
    transform: Mat4,
    facing: Mat4,
}

impl Placement {
    fn of_coin(place: Vec3, view: Mat4) -> Self {
        let facing = Mat4::from_quat(view.to_scale_rotation_translation().1.inverse());
        Self {
            transform: Mat4::from_translation(place) * facing,
            facing,
        }
    }

    fn new(data: &ObjectData, object: Option<&SceneObject>, view: Mat4) -> Self {
        let scale = Mat4::from_scale(object.map_or(Vec3::ONE, |o| o.scale));
        let facing = Mat4::from_quat(view.to_scale_rotation_translation().1.inverse());
        let unscaled = if object.is_some_and(|o| o.faces_camera) {
            Mat4::from_translation(Vec3::from(data.position.map(f32::from))) * facing
        } else {
            object_transform(data)
        };
        Self {
            transform: unscaled * scale,
            facing: facing * scale,
        }
    }

    fn of_part(&self, pivot: Option<Vec3>) -> Mat4 {
        pivot.map_or(self.transform, |pivot| {
            Mat4::from_translation(self.transform.transform_point3(pivot)) * self.facing
        })
    }

    fn of_box(&self, object: Option<&SceneObject>) -> (Mat4, Bounds) {
        object.map_or((self.transform, DEFAULT_BOX), |o| {
            (self.of_part(o.bounds_pivot), o.bounds)
        })
    }
}

pub fn orbit_target(session: Option<&RomSession>, selection: &Selection) -> Option<OrbitTarget> {
    let Some(ItemRef::Object(id)) = selection.primary() else {
        return None;
    };
    let object = session?.object(id).ok()?;
    Some(OrbitTarget {
        position: object.data().position,
        y_rotation: object.data().rotation[1],
    })
}

fn push_box(lines: &mut Vec<LineVertex>, transform: Mat4, bounds: Bounds, color: [f32; 4]) {
    let corner = |index: usize| {
        let is_upper = glam::BVec3::from_array([0, 1, 2].map(|axis| index >> axis & 1 == 1));
        let corner = Vec3::select(is_upper, bounds.upper, bounds.lower);
        LineVertex {
            position: transform.transform_point3(corner).into(),
            color,
        }
    };
    for axis in [1, 2, 4] {
        for from in (0..8).filter(|index| index & axis == 0) {
            lines.extend([corner(from), corner(from | axis)]);
        }
    }
}

fn floor_grid() -> Vec<LineVertex> {
    let e = FLOOR_EXTENT as f32;
    (-FLOOR_EXTENT..=FLOOR_EXTENT)
        .step_by(FLOOR_STEP)
        .flat_map(|i| {
            let i_f = i as f32;
            let color = |axis| if i == 0 { axis } else { FLOOR };
            [
                ([-e, 0.0, i_f], color(RED)),
                ([e, 0.0, i_f], color(RED)),
                ([i_f, 0.0, -e], color(BLUE)),
                ([i_f, 0.0, e], color(BLUE)),
            ]
        })
        .map(|(position, color)| LineVertex { position, color })
        .collect()
}

pub fn projector(camera: &Camera, settings: &Settings, size: Vec2) -> Projector {
    let lens = camera.lens(settings.field_of_view, size, settings.near, settings.far);
    Projector {
        view: camera.view(),
        projection: lens.projection,
        near: lens.near,
        far: lens.far,
        size,
    }
}

fn is_hidden(entry: &ObjectEntry, selection: &Selection, settings: &Settings) -> bool {
    settings.hide_objects_without_acts
        && entry.object.never_appears()
        && !selection.contains(ItemRef::Object(entry.id))
}

pub fn frame_for(
    session: Option<&RomSession>,
    scene: Arc<Scene>,
    coins: &FormationCoins,
    selection: &Selection,
    act: Option<u8>,
    settings: &Settings,
    projector: &Projector,
) -> Frame {
    let camera = projector.view.inverse();
    let (eye, depth_offset) = if is_parallel(projector.projection) {
        (camera.z_axis, projector.projection.z_axis.z)
    } else {
        (camera.w_axis, projector.projection.w_axis.z)
    };
    let mut frame = Frame {
        view_proj: projector.projection * projector.view,
        view: projector.view,
        eye,
        depth_offset,
        draws: Vec::new(),
        lines: Vec::new(),
        floors: None,
        walls: None,
        clear: CORNFLOWER_BLUE,
        wireframe: settings.wireframe,
        cull_back_faces: settings.backface_culling,
        lighting: settings.lighting,
        translucency: settings.translucency,
        scene,
    };
    let area = session.and_then(|s| s.current_area_id().ok());
    let objects = session
        .zip(area)
        .and_then(|(s, area)| s.list_objects(area).ok());
    let (Some(area), Some(objects)) = (area, objects) else {
        frame.clear = [0.0; 3];
        frame.lines = floor_grid();
        return frame;
    };
    let scene = &frame.scene;
    if let Some(models) = scene.areas.get(&area) {
        let model = if settings.render_collision_map {
            Some((models.collision, Vec3::ZERO))
        } else {
            models.visual.map(|visual| (visual, models.visual_offset))
        };
        frame.draws.extend(model.map(|(model, offset)| Draw {
            model,
            transform: Mat4::from_translation(offset),
            absent: false,
        }));
        let water = models
            .water
            .iter()
            .filter(|water| !settings.render_collision_map && water.is_shown(act, settings));
        frame.draws.extend(water.map(|water| Draw {
            model: water.model,
            transform: Mat4::IDENTITY,
            absent: false,
        }));
    }
    for entry in objects
        .iter()
        .filter(|e| !is_hidden(e, selection, settings))
    {
        let absent = session
            .zip(act)
            .is_some_and(|(s, act)| !s.is_in_act(&entry.object, act));
        let data = entry.object.data();
        let selected = selection.contains(ItemRef::Object(entry.id));
        let object = scene.object(data);
        let placement = Placement::new(data, object, projector.view);
        let enlarged = Mat4::from_scale(Vec3::splat(if selected { SELECTED_SCALE } else { 1.0 }));
        if settings.draw_object_models {
            let parts = object.into_iter().flat_map(|o| &o.parts);
            frame.draws.extend(parts.map(|part| Draw {
                model: part.model,
                transform: placement.of_part(part.pivot) * enlarged,
                absent,
            }));
            for place in coins.of(entry.id) {
                let placement = Placement::of_coin(*place, projector.view);
                frame.draws.extend(scene.coin.parts.iter().map(|part| Draw {
                    model: part.model,
                    transform: placement.of_part(part.pivot) * enlarged,
                    absent,
                }));
            }
        }
        let color_or = |usual| match () {
            _ if selected => YELLOW,
            _ if absent => GRAY,
            _ => usual,
        };
        let color = color_or(match entry.id.kind {
            ObjectKind::Regular => RED,
            ObjectKind::Macro => BLUE,
            ObjectKind::Special => LIME,
        });
        let (transform, bounds) = placement.of_box(object);
        push_box(&mut frame.lines, transform * enlarged, bounds, color);
        if let Some(bounds) = coins.bounds(entry.id, &scene.coin) {
            let color = color_or(ORANGE);
            push_box(&mut frame.lines, Mat4::IDENTITY, bounds, color);
        }
    }
    frame
}

pub fn pick(
    session: &RomSession,
    scene: &Scene,
    coins: &FormationCoins,
    selection: &Selection,
    settings: &Settings,
    projector: &Projector,
    pointer: Vec2,
) -> Option<ObjectRef> {
    let area = session.current_area_id().ok()?;
    let objects = session.list_objects(area).ok()?;
    let shown = objects
        .iter()
        .filter(|e| !is_hidden(e, selection, settings));
    let boxes = shown.flat_map(|entry| {
        let data = entry.object.data();
        let object = scene.object(data);
        let (transform, bounds) = Placement::new(data, object, projector.view).of_box(object);
        let coin = scene.coin.bounds_any_way();
        let around = move |place: &Vec3| (entry.id, Mat4::from_translation(*place), coin);
        let places = coins.of(entry.id).iter().map(around);
        std::iter::once((entry.id, transform, bounds)).chain(places)
    });
    let collision = &session.level().ok()?.area(area)?.collision;
    nearest(
        &projector.ray(pointer),
        projector.near,
        projector.far,
        boxes,
        collision.triangles().map(|t| t.map(Vec3::from)),
    )
}
