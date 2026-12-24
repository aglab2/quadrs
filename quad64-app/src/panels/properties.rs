use crate::editor::{Field, PARAM_FLAGS, ROTATION_FLAGS};
use crate::numbers::{Number, NumberFormat, edit};
use crate::panels::placeholder;
use crate::picker::PickerKind;
use crate::selection::ItemRef;
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{
    LevelObject, LevelWarp, ObjectFlags, ObjectKind, ObjectRef, UNDEFINED_BEHAVIOR, WarpRef,
};

pub fn address_text(address: Option<u32>) -> String {
    address.map_or_else(|| "N/A".into(), |a| format!("0x{a:X}"))
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let focus = state.focus.take();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match state.selection.primary() {
            None => placeholder(ui, "No object selected"),
            Some(item) => {
                if state.selection.len() > 1 {
                    ui.weak(format!("{} items selected", state.selection.len()));
                }
                match item {
                    ItemRef::Object(id) => object(ui, state, id, focus),
                    ItemRef::Warp(id) => warp(ui, state, id, focus),
                }
            }
        });
}

struct Rows<'a> {
    ui: &'a mut egui::Ui,
    format: NumberFormat,
    enabled: bool,
}

impl Rows<'_> {
    fn section(&mut self, title: &str) {
        self.ui.strong(title);
        self.ui.end_row();
    }

    fn text(&mut self, label: &str, value: &str) {
        self.text_with_hint(label, value, None);
    }

    fn text_with_hint(&mut self, label: &str, value: &str, hint: Option<&str>) {
        self.ui.label(label);
        let text = self
            .ui
            .add(egui::Label::new(value).truncate())
            .on_hover_text(value);
        if let Some(hint) = hint {
            text.on_hover_text(hint);
        }
        self.ui.end_row();
    }

    fn number<T: Number>(&mut self, label: &str, value: &mut T, focus: bool) -> egui::Response {
        self.number_as(label, value, self.enabled, focus, self.format)
    }

    fn number_as<T: Number>(
        &mut self,
        label: &str,
        value: &mut T,
        enabled: bool,
        focus: bool,
        format: NumberFormat,
    ) -> egui::Response {
        let name = self.ui.label(label);
        let field = self
            .ui
            .add_enabled_ui(enabled, |ui| edit(ui, value, format))
            .inner
            .labelled_by(name.id);
        if focus {
            field.request_focus();
            field.scroll_to_me(None);
        }
        self.ui.end_row();
        name
    }

    fn check(&mut self, label: &str, value: &mut bool) {
        self.ui.label(label);
        self.ui
            .add_enabled(self.enabled, egui::Checkbox::without_text(value));
        self.ui.end_row();
    }
}

fn grid(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .striped(true)
        .show(ui, add);
}

fn object(ui: &mut egui::Ui, state: &mut AppState, id: ObjectRef, focus: Option<Field>) {
    let Some(session) = state.service.session() else {
        return;
    };
    let (Ok(level), Ok(current)) = (session.level(), session.object(id)) else {
        return;
    };
    let before = *current.data();
    let combo = level
        .find_combo(session.object_combos(), before.model_id, before.behavior)
        .cloned();
    let Ok(name) = session.object_name(&before) else {
        return;
    };
    let (behavior_name, evidence) = match session.behavior_names().get(before.behavior) {
        Some(entry) => (entry.name.clone(), entry.evidence.clone()),
        None => (UNDEFINED_BEHAVIOR.into(), None),
    };
    let hidden = current.hidden_flags();
    let shown = |flag| !hidden.contains(flag);
    let editable = !current.is_read_only();
    let regular = id.kind == ObjectKind::Regular;
    let mut after = before;

    ui.add_enabled_ui(editable, |ui| {
        ui.horizontal_wrapped(|ui| {
            let label = if regular {
                "Object Combo..."
            } else {
                "Preset..."
            };
            if ui.button(label).clicked() {
                state.open_picker(PickerKind::Preset);
            }
            if regular && ui.button("Behavior...").clicked() {
                state.open_picker(PickerKind::Behavior);
            }
        });
    });
    if !editable {
        ui.weak("Read-only: stored in compressed data");
    }

    let wide_model = matches!(current, LevelObject::Regular(o) if o.has_wide_model());

    grid(ui, "object_properties", |ui| {
        let mut rows = Rows {
            ui,
            format: state.settings.number_format,
            enabled: editable,
        };
        rows.section("Info");
        rows.text("Combo Name", &name);
        rows.text("Address", &address_text(current.address()));
        match current {
            LevelObject::Regular(_) => {}
            LevelObject::Macro(o) => rows.text("Preset ID", &o.preset_id.to_string()),
            LevelObject::Special(o) => rows.text("Preset ID", &o.preset_id.to_string()),
        }
        rows.section("Model");
        let (enabled, focused) = (editable && regular, focus == Some(Field::ModelId));
        let format = state.settings.number_format;
        match u8::try_from(after.model_id) {
            Ok(mut id) if !wide_model => {
                rows.number_as("Model ID", &mut id, enabled, focused, format);
                after.model_id = id.into();
            }
            _ => {
                rows.number_as("Model ID", &mut after.model_id, enabled, focused, format);
            }
        }
        rows.section("Position");
        for (i, label) in ["X", "Y", "Z"].into_iter().enumerate() {
            rows.number(label, &mut after.position[i], false);
        }
        if ROTATION_FLAGS.into_iter().any(shown) {
            rows.section("Rotation");
        }
        for (i, label) in ["RX", "RY", "RZ"].into_iter().enumerate() {
            if shown(ROTATION_FLAGS[i]) {
                rows.number(label, &mut after.rotation[i], false);
            }
        }
        rows.section("Behavior");
        rows.number_as(
            "Behavior",
            &mut after.behavior,
            editable && regular,
            false,
            NumberFormat::UnsignedHex,
        );
        rows.text_with_hint("Beh. Name", &behavior_name, evidence.as_deref());
        for (i, flag) in PARAM_FLAGS.into_iter().enumerate() {
            if !shown(flag) {
                continue;
            }
            let named = |list: &[Option<String>; 4]| list[i].clone().filter(|s| !s.is_empty());
            let label = combo
                .as_ref()
                .and_then(|c| named(&c.bp_names))
                .unwrap_or_else(|| format!("B.Param {}", i + 1));
            let title = rows.number(
                &label,
                &mut after.behavior_params[i],
                focus == Some(Field::BehaviorParam(i)),
            );
            if let Some(text) = combo.as_ref().and_then(|c| named(&c.bp_descriptions)) {
                title.on_hover_text(text);
            }
        }
        if shown(ObjectFlags::ALL_ACTS) {
            rows.section("Acts");
            rows.check("All Acts", &mut after.all_acts);
            if shown(ObjectFlags::ACTS_1_TO_6) {
                for (i, act) in after.acts.iter_mut().enumerate() {
                    rows.check(&format!("Act {}", i + 1), act);
                }
            }
        }
    });
    if after != before {
        state.commit_object(&before, &after);
    }
}

fn warp(ui: &mut egui::Ui, state: &mut AppState, id: WarpRef, focus: Option<Field>) {
    let Some(Ok(before)) = state.service.session().map(|s| s.warp(id)) else {
        return;
    };
    let editable = !before.is_read_only();
    let levels = state.service.levels();
    let mut after = before;
    let focus = focus == Some(Field::Warp);
    if !editable {
        ui.weak("Read-only: stored in compressed data");
    }
    grid(ui, "warp_properties", |ui| {
        let mut rows = Rows {
            ui,
            format: state.settings.number_format,
            enabled: editable,
        };
        rows.section("Info");
        rows.text("Address", &address_text(before.address()));
        let mut connects = |from: &mut u8, level: &mut u8, area: &mut u8, to: &mut u8| {
            rows.section("Connects From");
            rows.number("From ID", from, focus);
            rows.section("Connects To");
            rows.ui.label("To Level");
            rows.ui.add_enabled_ui(editable, |ui| {
                egui::ComboBox::from_id_salt("to_level")
                    .selected_text(crate::dialogs::level_label(&levels, u16::from(*level)))
                    .width(ui.available_width())
                    .truncate()
                    .show_ui(ui, |ui| {
                        for info in levels.iter().filter(|l| l.level_id <= 0xFF) {
                            ui.selectable_value(level, info.level_id as u8, info.label());
                        }
                    });
            });
            rows.ui.end_row();
            rows.number("To Area", area, false);
            rows.number("To ID", to, false);
        };
        match &mut after {
            LevelWarp::Normal(w) => connects(
                &mut w.from_id,
                &mut w.to_level,
                &mut w.to_area,
                &mut w.to_warp_id,
            ),
            LevelWarp::Painting(w) => connects(
                &mut w.from_id,
                &mut w.to_level,
                &mut w.to_area,
                &mut w.to_warp_id,
            ),
            LevelWarp::Instant(w) => {
                rows.section("Instant Warp");
                rows.number("Trigger ID", &mut w.trigger_id, focus);
                rows.number("To Area", &mut w.to_area, false);
                for (i, label) in ["Teleport X", "Teleport Y", "Teleport Z"]
                    .into_iter()
                    .enumerate()
                {
                    match i16::try_from(w.teleport[i]) {
                        Ok(mut v) if !w.wide => {
                            rows.number(label, &mut v, false);
                            w.teleport[i] = v.into();
                        }
                        _ => {
                            rows.number(label, &mut w.teleport[i], false);
                        }
                    }
                }
            }
        }
    });
    if after != before {
        state.commit_warp(&before, &after);
    }
}
