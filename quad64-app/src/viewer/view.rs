use crate::selection::{ItemRef, Selection};
use crate::service::RomService;
use crate::settings::Settings;
use crate::viewer::camera::{Camera, CameraMode, OrbitTarget};
use crate::viewer::floors::FloorOverlay;
use crate::viewer::gizmo::{GizmoMode, Projector};
use crate::viewer::gpu::{CORNFLOWER_BLUE, Draw, Frame, LineVertex};
use crate::viewer::picking::{is_parallel, nearest};
use crate::viewer::scene::{Bounds, Scene};
use crate::viewer::walls::WallOverlay;
use eframe::{egui, wgpu};
use glam::{Mat4, Vec2, Vec3};
use quad64_sm64::{ObjectData, ObjectKind, ObjectRef, RomSession};
use std::sync::Arc;

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const LIME: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const YELLOW: [f32; 4] = [1.0, 1.0, 0.0, 1.0];
const GRAY: [f32; 4] = [0.4, 0.4, 0.4, 1.0];
const FLOOR: [f32; 4] = [0.35, 0.35, 0.4, 1.0];
const FLOOR_EXTENT: i32 = 10_000;
const FLOOR_STEP: usize = 500;
const SELECTED_SCALE: f32 = 1.001;
const BOX_MARGIN: f32 = 25.0;
const DEFAULT_BOX: Bounds = Bounds {
    lower: Vec3::splat(-150.0),
    upper: Vec3::splat(150.0),
};

const BOX_LOOP: [[bool; 3]; 18] = {
    const U: bool = true;
    const L: bool = false;
    [
        [U, U, L],
        [L, U, L],
        [L, U, U],
        [U, U, L],
        [U, U, U],
        [L, U, U],
        [L, L, U],
        [L, L, L],
        [U, L, L],
        [L, L, U],
        [U, L, U],
        [U, L, L],
        [L, U, L],
        [L, L, L],
        [L, U, U],
        [U, L, U],
        [U, U, U],
        [U, L, L],
    ]
};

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
    scene: Option<(u64, Arc<Scene>)>,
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
        let level = service.session().and_then(|s| s.level().ok());
        let revision = level.map_or(0, |l| l.revision);
        if let Some((known, scene)) = &self.scene
            && *known == revision
        {
            return scene.clone();
        }
        let scene = Arc::new(level.map_or_else(Scene::empty, Scene::from_level));
        self.scene = Some((revision, scene.clone()));
        scene
    }
}

pub fn object_transform(data: &ObjectData, scale: f32) -> Mat4 {
    let [x, y, z] = data.rotation.map(|r| f32::from(r).to_radians());
    Mat4::from_translation(Vec3::from(data.position.map(f32::from)))
        * Mat4::from_rotation_x(x)
        * Mat4::from_rotation_y(y)
        * Mat4::from_rotation_z(z)
        * Mat4::from_scale(Vec3::splat(scale))
}

pub fn object_bounds(scene: &Scene, model_id: u16) -> Bounds {
    scene
        .object_model(model_id)
        .map_or(DEFAULT_BOX, |(_, model)| Bounds {
            lower: model.bounds.lower - BOX_MARGIN,
            upper: model.bounds.upper + BOX_MARGIN,
        })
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
    let corner = |c: [bool; 3]| {
        let pick = |i: usize| {
            if c[i] {
                bounds.upper[i]
            } else {
                bounds.lower[i]
            }
        };
        LineVertex {
            position: transform
                .transform_point3(Vec3::new(pick(0), pick(1), pick(2)))
                .into(),
            color,
        }
    };
    for i in 0..BOX_LOOP.len() {
        lines.push(corner(BOX_LOOP[i]));
        lines.push(corner(BOX_LOOP[(i + 1) % BOX_LOOP.len()]));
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

pub fn frame_for(
    session: Option<&RomSession>,
    scene: Arc<Scene>,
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
        eye,
        depth_offset,
        draws: Vec::new(),
        lines: Vec::new(),
        floors: None,
        walls: None,
        clear: CORNFLOWER_BLUE,
        wireframe: settings.wireframe,
        cull_back_faces: settings.backface_culling,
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
            Some(models.collision)
        } else {
            models.visual
        };
        frame.draws.extend(model.map(|model| Draw {
            model,
            transform: Mat4::IDENTITY,
            absent: false,
        }));
    }
    for entry in &objects {
        let absent = session
            .zip(act)
            .is_some_and(|(s, act)| !s.is_in_act(&entry.object, act));
        let data = entry.object.data();
        let selected = selection.contains(ItemRef::Object(entry.id));
        let transform = object_transform(data, if selected { SELECTED_SCALE } else { 1.0 });
        if settings.draw_object_models
            && let Some((model, _)) = scene.object_model(data.model_id)
        {
            frame.draws.push(Draw {
                model,
                transform,
                absent,
            });
        }
        let color = match entry.id.kind {
            _ if selected => YELLOW,
            _ if absent => GRAY,
            ObjectKind::Regular => RED,
            ObjectKind::Macro => BLUE,
            ObjectKind::Special => LIME,
        };
        push_box(
            &mut frame.lines,
            transform,
            object_bounds(scene, data.model_id),
            color,
        );
    }
    frame
}

pub fn pick(
    session: &RomSession,
    scene: &Scene,
    projector: &Projector,
    pointer: Vec2,
) -> Option<ObjectRef> {
    let area = session.current_area_id().ok()?;
    let objects = session.list_objects(area).ok()?;
    let boxes = objects.iter().map(|entry| {
        let data = entry.object.data();
        (
            entry.id,
            object_transform(data, 1.0),
            object_bounds(scene, data.model_id),
        )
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
