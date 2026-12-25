use crate::editor::ROTATION_FLAGS;
use crate::menu::MenuAction;
use crate::panels::object_list;
use crate::selection::ItemRef;
use crate::state::AppState;
use crate::viewer::floors::{FloorMesh, floor_color};
use crate::viewer::gizmo::{Gizmo, GizmoMode, Projector};
use crate::viewer::gpu::ViewportCallback;
use crate::viewer::scene::surface_color;
use crate::viewer::view::{Drag, PadDrag, orbit_target, pick, projector};
use crate::viewer::walls::{WALL_KINDS, WallOverlay, wall_color, wall_label};
use crate::viewer::{CameraMode, frame_for};
use eframe::{egui, egui_wgpu};
use glam::Vec2;
use quad64_sm64::{
    CollisionMap, Floor, FloorEffect, ObjectData, ObjectRef, Steepness, WallKind, surface_name,
};

const WHEEL_NOTCH: f32 = 180.0;
const FLY_SPEED: f32 = 50.0 / 0.010;
const MAX_STEP_SECONDS: f32 = 0.1;
const IN_OUT_SPEED: f32 = -10.0;
const SPEED_RANGE: std::ops::RangeInclusive<f32> = 1.0..=500.0;
const AXIS_COLORS: [egui::Color32; 3] = [
    egui::Color32::from_rgb(235, 64, 52),
    egui::Color32::from_rgb(60, 200, 80),
    egui::Color32::from_rgb(70, 130, 255),
];
const ACTIVE_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 230, 80);

fn vec2(v: egui::Vec2) -> Vec2 {
    Vec2::new(v.x, v.y)
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    egui::Panel::bottom("viewport_controls")
        .resizable(false)
        .show(ui, |ui| controls(ui, state));
    let (rect, response) =
        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    state.viewport.rect = rect;
    follow_selection(state);
    let size = vec2(rect.size());
    let view = projector(&state.viewport.camera, &state.settings, size);
    input(ui, state, &response, &view);
    let view = projector(&state.viewport.camera, &state.settings, size);
    let scene = state.viewport.scene(&state.service);
    state
        .viewport
        .walls
        .update(ui.ctx(), &state.service, state.browser.act);
    let act = state.selected_act();
    let game_act = state.service.game_act(state.browser.act);
    let objects = state.viewport.walls.objects.then_some(game_act);
    state.viewport.floors.update(&state.service, objects);
    let mut frame = frame_for(
        state.service.session(),
        scene,
        &state.selection,
        act,
        &state.settings,
        &view,
    );
    frame.floors = state.viewport.floors.shown().cloned();
    frame.walls = state.viewport.walls.shown();
    match state.viewport.format {
        Some(format) => {
            ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                rect,
                ViewportCallback {
                    frame,
                    rect,
                    format,
                },
            ));
        }
        None => {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "3D rendering is unavailable",
                egui::FontId::default(),
                ui.visuals().weak_text_color(),
            );
        }
    }
    let painter = ui.painter_at(rect);
    if state.viewport.grid && state.service.is_loaded() {
        grid(&painter, rect, state.viewport.grid_size);
    }
    draw_gizmo(ui, &painter, state, &view, &response);
    legends(ui, rect, state);
    if state.viewport.floors.shown().is_some() {
        let pointer = response.hover_pos().filter(|_| !response.dragged());
        let floor = pointer.and_then(|p| {
            let pointer = vec2(p - rect.min);
            let floors = &state.viewport.floors;
            floors.floor_at(&state.service, &view, pointer)
        });
        if let Some(floor) = floor {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                response.id,
                egui::PopupAnchor::Pointer,
            )
            .gap(12.0)
            .show(|ui| {
                for line in floor_text(&floor) {
                    ui.label(line);
                }
            });
        }
    }
}

pub fn floor_text(floor: &Floor) -> [String; 3] {
    let name = surface_name(floor.kind).unwrap_or("Unknown");
    let effect = match floor.second_effect {
        Some(second) => format!(
            "{}, {}",
            floor.effect.label(),
            second.label().to_lowercase()
        ),
        None => floor.effect.label().into(),
    };
    let steepness = match floor.steepness {
        Steepness::Slide if floor.steep_jump => "Slide, steep jump".into(),
        steepness => steepness.label().to_string(),
    };
    [
        format!("{name} (0x{:02X})", floor.kind),
        format!("Effect: {effect}"),
        format!("{:.1}°: {steepness}", floor.degrees),
    ]
}

fn swatch(ui: &mut egui::Ui, [r, g, b]: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(11.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
}

pub struct SurfaceRow {
    pub label: String,
    pub colors: Vec<[u8; 3]>,
}

pub fn surface_rows(map: &CollisionMap) -> Vec<SurfaceRow> {
    let mut rows: Vec<SurfaceRow> = Vec::new();
    for (i, surface) in map.surfaces.iter().enumerate() {
        let [r, g, b, _] = surface_color(i).map(|c| (c * 255.0).round() as u8);
        let name = surface_name(surface.kind).unwrap_or("Unknown");
        let label = format!("{name} (0x{:02X})", surface.kind);
        match rows.iter_mut().find(|row| row.label == label) {
            Some(row) => row.colors.push([r, g, b]),
            None => rows.push(SurfaceRow {
                label,
                colors: vec![[r, g, b]],
            }),
        }
    }
    rows
}

fn legends(ui: &mut egui::Ui, view: egui::Rect, state: &AppState) {
    const WIDTH: f32 = 210.0;
    let floors = state.viewport.floors.shown();
    let session = state.service.session();
    let area = session.and_then(|s| s.level().ok()?.area(s.current_area_id().ok()?));
    let map = area
        .filter(|_| state.settings.render_collision_map)
        .map(|a| &a.collision)
        .filter(|map| !map.surfaces.is_empty());
    if floors.is_none() && map.is_none() {
        return;
    }
    let corner = view.right_top() + egui::vec2(-WIDTH - 8.0, 8.0);
    let place = egui::Rect::from_min_size(corner, egui::vec2(WIDTH, view.height() - 16.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
        ui.set_clip_rect(view);
        ui.style_mut().interaction.selectable_labels = false;
        if let Some(mesh) = floors {
            floor_legend(ui, mesh, session.is_some_and(|s| s.is_decomp()));
        }
        if let Some(map) = map {
            surface_legend(ui, map, view.height() * 0.5);
        }
    });
}

fn surface_legend(ui: &mut egui::Ui, map: &CollisionMap, max_height: f32) {
    egui::Frame::popup(ui.style()).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        egui::ScrollArea::vertical()
            .id_salt("surface_legend")
            .max_height(max_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for row in surface_rows(map) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for color in row.colors {
                            swatch(ui, color);
                        }
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(row.label).truncate());
                    });
                }
            });
    });
}

fn floor_legend(ui: &mut egui::Ui, mesh: &FloorMesh, is_decomp: bool) {
    egui::Frame::popup(ui.style()).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for effect in &mesh.effects {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for steepness in Steepness::ALL {
                    swatch(ui, floor_color(*effect, steepness));
                }
                ui.add_space(4.0);
                ui.label(effect.label());
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for steepness in Steepness::ALL {
                swatch(ui, floor_color(FloorEffect::Default, steepness));
                ui.small(steepness.label());
            }
        });
        let game = if is_decomp {
            "HackerSM64"
        } else {
            "the retail game"
        };
        ui.small(format!(
            "Steep jumps depend on the direction Mario faces. Limits are those of {game}."
        ));
    });
}

fn grid(painter: &egui::Painter, rect: egui::Rect, lines: u32) {
    let stroke = egui::Stroke::new(1.0, egui::Color32::BLACK);
    for i in 0..lines {
        let t = i as f32 / lines as f32;
        painter.vline(rect.left() + rect.width() * t, rect.y_range(), stroke);
        painter.hline(rect.x_range(), rect.top() + rect.height() * t, stroke);
    }
}

fn follow_selection(state: &mut AppState) {
    let target = orbit_target(state.service.session(), &state.selection);
    state.viewport.camera.follow(target);
}

pub fn current_gizmo(state: &AppState, view: &Projector) -> Option<Gizmo> {
    let (_, object) = state.primary_object()?;
    if object.is_read_only() {
        return None;
    }
    let hidden = object.hidden_flags();
    let enabled = match state.viewport.gizmo {
        GizmoMode::Move => [true; 3],
        GizmoMode::Rotate => ROTATION_FLAGS.map(|f| !hidden.contains(f)),
    };
    let data = object.data();
    Some(Gizmo::new(
        state.viewport.gizmo,
        data.position,
        data.rotation,
        enabled,
        view,
    ))
}

fn draw_gizmo(
    ui: &egui::Ui,
    painter: &egui::Painter,
    state: &AppState,
    view: &Projector,
    response: &egui::Response,
) {
    let Some(gizmo) = current_gizmo(state, view) else {
        return;
    };
    let origin = response.rect.min;
    let active = match &state.viewport.drag {
        Some(Drag::Gizmo { axis, .. }) => Some(*axis),
        Some(_) => None,
        None => response
            .hover_pos()
            .and_then(|p| gizmo.hit(view, vec2(p - origin))),
    };
    if active.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    for axis in (0..3).filter(|a| gizmo.enabled[*a]) {
        let points: Option<Vec<egui::Pos2>> = gizmo
            .handle(axis)
            .into_iter()
            .map(|p| view.project(p).map(|p| origin + egui::vec2(p.x, p.y)))
            .collect();
        let Some(points) = points else { continue };
        let color = if active == Some(axis) {
            ACTIVE_COLOR
        } else {
            AXIS_COLORS[axis]
        };
        let stroke = egui::Stroke::new(3.0, color);
        if gizmo.mode == GizmoMode::Move {
            painter.arrow(points[0], points[1] - points[0], stroke);
        } else {
            painter.add(egui::Shape::line(points, stroke));
        }
    }
}

fn select(state: &mut AppState, view: &Projector, pointer: Vec2, extend: bool) {
    let scene = state.viewport.scene(&state.service);
    let hit = state
        .service
        .session()
        .and_then(|session| pick(session, &scene, view, pointer));
    if let Some(id) = hit {
        state.select_item(ItemRef::Object(id), extend);
    }
}

fn input(ui: &egui::Ui, state: &mut AppState, response: &egui::Response, view: &Projector) {
    let origin = response.rect.min;
    let modifiers = ui.input(|i| i.modifiers);
    let pointer = response.interact_pointer_pos().map(|p| vec2(p - origin));

    if response.is_pointer_button_down_on() || response.clicked() {
        response.request_focus();
    }
    if response.clicked() || response.secondary_clicked() {
        if let Some(pointer) = pointer {
            select(state, view, pointer, modifiers.command);
        }
        return;
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        let press = ui
            .input(|i| i.pointer.press_origin())
            .map(|p| vec2(p - origin));
        let grabbed = press.and_then(|p| {
            let gizmo = current_gizmo(state, view)?;
            Some((p, gizmo.mode, gizmo.hit(view, p)?))
        });
        state.viewport.drag = Some(match grabbed {
            Some((last, mode, axis)) => Drag::Gizmo {
                axis,
                mode,
                press: last,
                last,
                total: 0.0,
                start: selected_objects(state),
            },
            None if modifiers.shift => Drag::Pan,
            None => Drag::Look,
        });
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        drag(state, response.drag_delta(), pointer, modifiers.shift, view);
    } else {
        state.viewport.drag = None;
    }
    let target = orbit_target(state.service.session(), &state.selection);
    if response.hovered() {
        let notch = ui.ctx().options(|o| o.input_options.line_scroll_speed);
        let scroll = ui.input(|i| i.smooth_scroll_delta().y) / notch;
        if scroll != 0.0 {
            state.viewport.camera.advance(scroll * WHEEL_NOTCH, target);
        }
    }
    let list_focused = object_list::has_focus(ui.ctx());
    let nothing_focused = list_focused || ui.memory(|m| m.focused().is_none());
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
    }
    if response.has_focus() || (response.hovered() && nothing_focused) {
        keyboard(ui, state, modifiers, !list_focused);
    }
}

fn keyboard(ui: &egui::Ui, state: &mut AppState, modifiers: egui::Modifiers, arrows: bool) {
    use egui::Key;
    const AREAS: [Key; 8] = [
        Key::Num0,
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
    ];
    let area = ui.input(|i| AREAS.iter().position(|k| i.key_pressed(*k)));
    if let Some(area) = area.map(|a| a as u8)
        && state.service.area_ids().contains(&area)
    {
        state.apply(MenuAction::LoadArea(area));
    }
    if modifiers.any() || state.viewport.camera.mode() != CameraMode::Fly {
        return;
    }
    let (forward, side, seconds) = ui.input(|i| {
        let down = |[letter, arrow]: [Key; 2]| i.key_down(letter) || (arrows && i.key_down(arrow));
        let axis = |plus, minus| {
            if down(plus) {
                1.0
            } else if down(minus) {
                -1.0
            } else {
                0.0
            }
        };
        (
            axis([Key::W, Key::ArrowUp], [Key::S, Key::ArrowDown]),
            axis([Key::D, Key::ArrowRight], [Key::A, Key::ArrowLeft]),
            i.stable_dt.min(MAX_STEP_SECONDS),
        )
    });
    let step = FLY_SPEED * seconds;
    if forward != 0.0 {
        state.viewport.camera.advance(forward * step, None);
    }
    if side != 0.0 {
        state.viewport.camera.strafe(side * step);
    }
    if forward != 0.0 || side != 0.0 {
        ui.ctx().request_repaint();
    }
}

fn drag(
    state: &mut AppState,
    delta: egui::Vec2,
    pointer: Option<Vec2>,
    shift: bool,
    view: &Projector,
) {
    let target = orbit_target(state.service.session(), &state.selection);
    let camera = &mut state.viewport.camera;
    match &mut state.viewport.drag {
        None => {}
        Some(d @ Drag::Look) if shift => {
            *d = Drag::Pan;
            camera.drag_pan(delta.x, delta.y, target);
        }
        Some(Drag::Look) => camera.drag_look(delta.x, delta.y, target),
        Some(Drag::Pan) => camera.drag_pan(delta.x, delta.y, target),
        Some(Drag::Gizmo { .. }) => {
            if let Some(pointer) = pointer {
                drag_gizmo(state, view, pointer);
            }
        }
    }
}

fn drag_gizmo(state: &mut AppState, view: &Projector, pointer: Vec2) {
    let Some(gizmo) = current_gizmo(state, view) else {
        return;
    };
    let Some(Drag::Gizmo {
        axis,
        mode,
        press,
        last,
        total,
        start,
    }) = &mut state.viewport.drag
    else {
        return;
    };
    *total += gizmo.delta(*axis, view, *press, *last, pointer);
    *last = pointer;
    let (axis, mode, total, start) = (*axis, *mode, *total, start.clone());
    let mut amount = [0.0; 3];
    amount[axis] = total;
    match mode {
        GizmoMode::Move => state.move_objects(&start, amount),
        GizmoMode::Rotate => state.rotate_objects(&start, amount),
    }
    if mode == GizmoMode::Move && axis != 1 && state.viewport.keep_on_ground {
        state.drop_to_ground();
    }
}

fn selected_objects(state: &AppState) -> Vec<(ObjectRef, ObjectData)> {
    state
        .selection
        .objects()
        .filter_map(|id| Some((id, *state.object(id)?.data())))
        .collect()
}

fn camera_plane(yaw: f32, dx: f32, dy: f32, speed: f32) -> [f32; 2] {
    let (yaw, side) = (yaw as f64, yaw as f64 + std::f64::consts::FRAC_PI_2);
    let (mx, my) = (dx * speed, -dy * speed);
    let part = |forward: f64, sideways: f64| {
        -(forward as f32 * my).trunc() - (sideways as f32 * mx).trunc()
    };
    [part(yaw.sin(), side.sin()), part(-yaw.cos(), -side.cos())]
}

fn move_pad(ui: &mut egui::Ui, state: &mut AppState, enabled: bool) {
    let button = egui::Button::new("Move X/Z").sense(egui::Sense::drag());
    let response = ui
        .add_enabled(enabled, button)
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text("Drag to move the selected objects");
    if response.drag_started() {
        state.viewport.pad = Some(PadDrag {
            offset: Vec2::ZERO,
            start: selected_objects(state),
        });
    }
    if !response.dragged() {
        return;
    }
    let Some(drag) = &mut state.viewport.pad else {
        return;
    };
    drag.offset += vec2(response.drag_delta());
    let PadDrag { offset, start } = drag.clone();
    let speed = state.viewport.object_speed;
    let yaw = state.viewport.camera.yaw();
    let [x, z] = camera_plane(yaw, offset.x, offset.y, 30.0 * speed);
    state.move_objects(&start, [x, 0.0, z]);
    if state.viewport.keep_on_ground {
        state.drop_to_ground();
    }
}

fn camera_pad(ui: &mut egui::Ui, label: &str) -> egui::Vec2 {
    let button = egui::Button::new(label).sense(egui::Sense::drag());
    let response = ui.add(button).on_hover_cursor(egui::CursorIcon::Grab);
    if response.dragged() {
        response.drag_delta()
    } else {
        egui::Vec2::ZERO
    }
}

fn speed_slider(ui: &mut egui::Ui, label: &str, speed: &mut f32) {
    let mut percent = *speed * 100.0;
    ui.spacing_mut().slider_width = 70.0;
    ui.label(label);
    let slider = egui::Slider::new(&mut percent, SPEED_RANGE)
        .logarithmic(true)
        .fixed_decimals(0)
        .suffix("%");
    if ui.add(slider).changed() {
        *speed = percent / 100.0;
    }
}

fn controls(ui: &mut egui::Ui, state: &mut AppState) {
    let target = orbit_target(state.service.session(), &state.selection);
    ui.horizontal_wrapped(|ui| {
        ui.label("Camera Mode:");
        let mut mode = state.viewport.camera.mode();
        egui::ComboBox::from_id_salt("camera_mode")
            .width(70.0)
            .height(240.0)
            .selected_text(mode.label())
            .show_ui(ui, |ui| {
                for option in CameraMode::all() {
                    ui.selectable_value(&mut mode, option, option.label());
                }
            });
        if mode != state.viewport.camera.mode() {
            state.viewport.camera.set_mode(mode, target);
        }
        speed_slider(ui, "Cam spd:", &mut state.viewport.camera.speed);
        ui.label("Move Camera:");
        let pan = camera_pad(ui, "Pan");
        if pan != egui::Vec2::ZERO {
            state.viewport.camera.drag_pan(pan.x, pan.y, target);
        }
        let depth = camera_pad(ui, "In/Out").y;
        if depth != 0.0 {
            state.viewport.camera.advance(depth * IN_OUT_SPEED, target);
        }
        ui.checkbox(&mut state.viewport.grid, "Grid");
        ui.add_enabled(
            state.viewport.grid,
            egui::DragValue::new(&mut state.viewport.grid_size).range(2..=100),
        );
        if let Some(area) = state.service.current_area_id() {
            let scene = state.viewport.scene(&state.service);
            let triangles = scene
                .areas
                .get(&area)
                .and_then(|a| scene.models.get(a.visual?))
                .map_or(0, |m| m.triangle_count());
            ui.weak(triangle_text(triangles));
        }
    });
    let editable = state
        .primary_object()
        .is_some_and(|(_, object)| !object.is_read_only());
    ui.horizontal_wrapped(|ui| {
        ui.label("Gizmo:");
        for mode in GizmoMode::ALL {
            ui.selectable_value(&mut state.viewport.gizmo, mode, mode.label());
        }
        ui.separator();
        ui.label("Object:");
        move_pad(ui, state, editable);
        speed_slider(ui, "Move speed:", &mut state.viewport.object_speed);
        if ui
            .add_enabled(editable, egui::Button::new("Drop to ground"))
            .clicked()
        {
            state.drop_to_ground();
        }
        ui.checkbox(&mut state.viewport.keep_on_ground, "Keep on ground");
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut state.viewport.walls.enabled, "Invisible walls");
        ui.checkbox(&mut state.viewport.floors.enabled, "Floor effects")
            .on_hover_text("What each floor does to Mario, and how steep it is");
        let walls = &mut state.viewport.walls;
        if walls.enabled || state.viewport.floors.enabled {
            ui.checkbox(&mut walls.objects, "Object collision")
                .on_hover_text(
                    "Solid objects where the level places them, in the act chosen in the object search",
                );
        }
        wall_controls(ui, walls);
    });
}

fn wall_controls(ui: &mut egui::Ui, walls: &mut WallOverlay) {
    if !walls.enabled {
        return;
    }
    ui.separator();
    let count = |kind, mild| walls.mesh().map_or(0, |m| m.count(kind, mild));
    let counts = WALL_KINDS.map(|kind| (kind, count(kind, false) + count(kind, true)));
    let mild = count(WallKind::LeakyWall, true);
    let engine_known = walls.mesh().is_none_or(|m| m.engine_known);
    for (kind, count) in counts {
        let mut shown = !walls.hidden.contains(&kind);
        swatch(ui, wall_color(kind));
        if ui
            .checkbox(&mut shown, format!("{} ({count})", wall_label(kind)))
            .changed()
        {
            walls.hidden.retain(|k| *k != kind);
            walls.hidden.extend((!shown).then_some(kind));
        }
    }
    ui.checkbox(&mut walls.mild, format!("Include mild ones ({mild})"))
        .on_hover_text("Leaky edges that cover less than a third of their wall");
    if walls.is_searching() {
        ui.weak("Searching...");
    } else if !engine_known {
        ui.weak("Unknown collision code, walls are those of the retail game");
    }
}

pub fn triangle_text(count: usize) -> String {
    format!("Area Triangle Count: {count}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_motion_follows_the_camera_like_the_original() {
        let [x, z] = camera_plane(0.0, 0.0, 10.0, 30.0);
        assert_eq!((x, z), (0.0, -300.0));
        let [x, z] = camera_plane(0.0, 10.0, 0.0, 30.0);
        assert_eq!((x, z), (-300.0, 0.0));
        let quarter = std::f32::consts::FRAC_PI_2;
        let [x, z] = camera_plane(quarter, 0.0, 10.0, 30.0);
        assert_eq!((x, z), (300.0, 0.0));
    }
}
