use crate::editor::{PARAM_FLAGS, ROTATION_FLAGS};
use crate::menu::MenuAction;
use crate::numbers::{Number, NumberFormat, edit};
use crate::panels::placeholder;
use crate::picker::PickerKind;
use crate::selection::ItemRef;
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{
    LevelObject, LevelWarp, ObjectCombo, ObjectFlags, ObjectKind, ObjectRef, ParameterControl,
    ParameterField, ParameterMeaning, UNDEFINED_BEHAVIOR, UNKNOWN_VALUE, WarpRef,
};

pub fn address_text(address: Option<u32>) -> String {
    address.map_or_else(|| "N/A".into(), |a| format!("0x{a:X}"))
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match state.selection.primary() {
            None => placeholder(ui, "Nothing selected"),
            Some(item) => {
                if state.selection.len() > 1 {
                    ui.weak(format!("{} items selected", state.selection.len()));
                }
                match item {
                    ItemRef::Object(id) => object(ui, state, id),
                    ItemRef::Warp(id) => warp(ui, state, id),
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

    fn number<T: Number>(&mut self, label: &str, value: &mut T) -> egui::Response {
        self.number_as(label, value, self.enabled, self.format)
    }

    fn number_as<T: Number>(
        &mut self,
        label: &str,
        value: &mut T,
        enabled: bool,
        format: NumberFormat,
    ) -> egui::Response {
        let name = self.ui.label(label);
        self.ui
            .add_enabled_ui(enabled, |ui| edit(ui, value, format))
            .inner
            .labelled_by(name.id);
        self.ui.end_row();
        name
    }

    fn note(&mut self, text: &str) {
        self.ui.label("");
        let note = egui::RichText::new(text).weak();
        self.ui.add(egui::Label::new(note).truncate());
        self.ui.end_row();
    }

    fn check(&mut self, label: &str, value: &mut bool) {
        self.ui.label(label);
        self.ui
            .add_enabled(self.enabled, egui::Checkbox::without_text(value));
        self.ui.end_row();
    }

    fn acts(&mut self, acts: &mut [bool; 6], enabled: bool) {
        self.ui.label("Acts 1-6");
        self.ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (i, act) in acts.iter_mut().enumerate() {
                let hint = format!("Act {}", i + 1);
                ui.add_enabled(enabled, egui::Checkbox::without_text(act))
                    .on_hover_text(&hint)
                    .on_disabled_hover_text(&hint);
            }
        });
        self.ui.end_row();
    }

    fn parameter(
        &mut self,
        name: &str,
        hint: Option<&str>,
        field: &ParameterField,
        mut value: u16,
    ) -> u16 {
        let text = field.text.as_deref();
        match &field.control {
            ParameterControl::Flag => {
                let mut is_set = value != 0;
                self.check(&capitalized(text.unwrap_or(name)), &mut is_set);
                value = is_set.into();
            }
            ParameterControl::Choice(choices) => {
                let title = self.ui.label(name);
                if let Some(hint) = hint {
                    title.on_hover_text(hint);
                }
                let selected = capitalized(text.unwrap_or(UNKNOWN_VALUE));
                self.ui.add_enabled_ui(self.enabled, |ui| {
                    egui::ComboBox::from_id_salt(("parameter", name))
                        .selected_text(&selected)
                        .width(ui.available_width())
                        .truncate()
                        .show_ui(ui, |ui| {
                            for (choice, label) in choices {
                                let is_selected = text == Some(*label);
                                let label = capitalized(label);
                                if ui.selectable_label(is_selected, label).clicked() && !is_selected
                                {
                                    value = *choice;
                                }
                            }
                        });
                });
                self.ui.end_row();
            }
            ParameterControl::Number => {
                let title = match u8::try_from(field.limit()) {
                    Ok(limit) => {
                        let mut byte = value as u8;
                        let title = self.number(name, &mut byte);
                        value = byte.min(limit).into();
                        title
                    }
                    Err(_) => self.number(name, &mut value),
                };
                if let Some(hint) = hint {
                    title.on_hover_text(hint);
                }
                if let Some(text) = text {
                    self.note(text);
                }
            }
        }
        value
    }
}

fn grid(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .striped(true)
        .show(ui, add);
}

enum Interpretation<'a> {
    Text(&'a str, &'a str),
    Field {
        name: &'a str,
        hint: Option<&'a str>,
        field: ParameterField,
    },
}

fn interpretations<'a>(
    meanings: &'a [Option<ParameterMeaning>; 4],
    combo: Option<&'a ObjectCombo>,
    hidden: ObjectFlags,
) -> Vec<Interpretation<'a>> {
    let mut rows = Vec::new();
    for (i, meaning) in meanings.iter().enumerate() {
        if hidden.contains(PARAM_FLAGS[i]) {
            rows.extend(
                meaning
                    .as_ref()
                    .map(|m| Interpretation::Text(m.name, &m.text)),
            );
            continue;
        }
        let named = |list: &'a [Option<String>; 4]| list[i].as_deref().filter(|s| !s.is_empty());
        let combo_name = combo.and_then(|c| named(&c.bp_names));
        let hint = combo.and_then(|c| named(&c.bp_descriptions));
        match meaning {
            Some(meaning) => rows.extend(meaning.fields.iter().map(|field| {
                let own_name = combo_name.filter(|_| field.name == meaning.name);
                Interpretation::Field {
                    name: own_name.unwrap_or(field.name),
                    hint,
                    field: field.clone(),
                }
            })),
            None => rows.extend(combo_name.map(|name| Interpretation::Field {
                name,
                hint,
                field: ParameterField::plain(i + 1),
            })),
        }
    }
    rows
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn object(ui: &mut egui::Ui, state: &mut AppState, id: ObjectRef) {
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
    let name_hint = session
        .is_name_guessed(&before)
        .then_some("Guessed from the behavior");
    let meanings = session.parameter_meanings(&current, id.area_id);
    let mut effective_acts = [1, 2, 3, 4, 5, 6].map(|act| session.is_in_act(&current, act));
    let hidden = current.hidden_flags();
    let shown = |flag| !hidden.contains(flag);
    let editable = !current.is_read_only();
    let regular = id.kind == ObjectKind::Regular;
    let mut after = before;
    let mut changed = Vec::new();

    ui.horizontal_wrapped(|ui| {
        let label = if regular {
            "Object Combo..."
        } else {
            "Preset..."
        };
        if ui.add_enabled(editable, egui::Button::new(label)).clicked() {
            state.open_picker(PickerKind::Preset);
        }
        if regular
            && ui
                .add_enabled(editable, egui::Button::new("Behavior..."))
                .clicked()
        {
            state.open_picker(PickerKind::Behavior);
        }
        if ui.button("Rename...").clicked() {
            state.apply(MenuAction::RenameCombo);
        }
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
        rows.text_with_hint("Combo Name", &name, name_hint);
        rows.text("Address", &address_text(current.address()));
        match current {
            LevelObject::Regular(_) => {}
            LevelObject::Macro(o) => rows.text("Preset ID", &o.preset_id.to_string()),
            LevelObject::Special(o) => rows.text("Preset ID", &o.preset_id.to_string()),
        }
        rows.section("Model");
        let enabled = editable && regular;
        let format = state.settings.number_format;
        match u8::try_from(after.model_id) {
            Ok(mut id) if !wide_model => {
                rows.number_as("Model ID", &mut id, enabled, format);
                after.model_id = id.into();
            }
            _ => {
                rows.number_as("Model ID", &mut after.model_id, enabled, format);
            }
        }
        rows.section("Position");
        for (i, label) in ["X", "Y", "Z"].into_iter().enumerate() {
            rows.number(label, &mut after.position[i]);
        }
        if ROTATION_FLAGS.into_iter().any(shown) {
            rows.section("Rotation");
        }
        for (i, label) in ["RX", "RY", "RZ"].into_iter().enumerate() {
            if shown(ROTATION_FLAGS[i]) {
                rows.number(label, &mut after.rotation[i]);
            }
        }
        rows.section("Behavior");
        rows.number_as(
            "Behavior",
            &mut after.behavior,
            editable && regular,
            NumberFormat::UnsignedHex,
        );
        rows.text_with_hint("Beh. Name", &behavior_name, evidence.as_deref());
        for (i, flag) in PARAM_FLAGS.into_iter().enumerate() {
            if shown(flag) {
                let label = format!("B.Param {}", i + 1);
                rows.number(&label, &mut after.behavior_params[i]);
            }
        }
        if shown(ObjectFlags::ALL_ACTS) {
            rows.section("Acts");
            rows.check("All Acts", &mut after.all_acts);
            if shown(ObjectFlags::ACTS_1_TO_6) {
                rows.acts(&mut after.acts, editable);
            } else {
                rows.acts(&mut effective_acts, false);
            }
        }
        let interpreted = interpretations(&meanings, combo.as_ref(), hidden);
        if !interpreted.is_empty() {
            rows.section("Interpretation");
        }
        for row in interpreted {
            match row {
                Interpretation::Text(name, text) => rows.text(name, text),
                Interpretation::Field { name, hint, field } => {
                    let old = field.value(before.behavior_params);
                    let value = rows.parameter(name, hint, &field, old);
                    if value != old {
                        changed.push((field, value));
                    }
                }
            }
        }
    });
    if after != before {
        state.commit_object(&before, &after);
    }
    for (field, value) in changed {
        state.commit_parameter(before.behavior, &field, value);
    }
}

fn warp(ui: &mut egui::Ui, state: &mut AppState, id: WarpRef) {
    let Some(Ok(before)) = state.service.session().map(|s| s.warp(id)) else {
        return;
    };
    let editable = !before.is_read_only();
    let levels = state.service.levels();
    let mut after = before;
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
            rows.number("From ID", from);
            rows.section("Connects To");
            rows.ui.label("To Level");
            rows.ui.add_enabled_ui(editable, |ui| {
                egui::ComboBox::from_id_salt("to_level")
                    .selected_text(crate::dialogs::level_label(levels, u16::from(*level)))
                    .width(ui.available_width())
                    .truncate()
                    .show_ui(ui, |ui| {
                        for info in levels.iter().filter(|l| l.level_id <= 0xFF) {
                            ui.selectable_value(level, info.level_id as u8, info.label());
                        }
                    });
            });
            rows.ui.end_row();
            rows.number("To Area", area);
            rows.number("To ID", to);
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
                rows.number("Trigger ID", &mut w.trigger_id);
                rows.number("To Area", &mut w.to_area);
                for (i, label) in ["Teleport X", "Teleport Y", "Teleport Z"]
                    .into_iter()
                    .enumerate()
                {
                    match i16::try_from(w.teleport[i]) {
                        Ok(mut v) if !w.wide => {
                            rows.number(label, &mut v);
                            w.teleport[i] = v.into();
                        }
                        _ => {
                            rows.number(label, &mut w.teleport[i]);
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
