use crate::editor::behavior_choices;
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{ObjectKind, PresetChoice};

const LIST_HEIGHT: f32 = 360.0;
const LIST_WIDTH: f32 = 420.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    Preset,
    Behavior,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    Combo {
        model_id: u16,
        model_address: u32,
        behavior: u32,
    },
    Preset(PresetChoice),
    Behavior(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    title: &'static str,
    choices: Vec<(String, Choice)>,
    filter: String,
    selected: usize,
}

impl AppState {
    pub fn open_picker(&mut self, kind: PickerKind) {
        let Some((id, _)) = self.primary_object() else {
            return;
        };
        let Some(session) = self.service.session() else {
            return;
        };
        let presets = |state: &Self| {
            state
                .preset_choices()
                .into_iter()
                .map(|p| (p.label.clone(), Choice::Preset(p)))
                .collect()
        };
        let (title, choices): (_, Vec<_>) = match (kind, id.kind) {
            (PickerKind::Behavior, _) => (
                "Select a behavior",
                behavior_choices(session.behavior_names())
                    .into_iter()
                    .map(|(label, b)| (label, Choice::Behavior(b)))
                    .collect(),
            ),
            (PickerKind::Preset, ObjectKind::Regular) => {
                let Ok(level) = session.level() else { return };
                let combos = level.available_combos(session.object_combos());
                let choice = |c: &quad64_sm64::ObjectCombo| Choice::Combo {
                    model_id: c.model_id,
                    model_address: c.model_address,
                    behavior: c.behavior,
                };
                (
                    "Select an object combo",
                    combos
                        .into_iter()
                        .map(|c| (c.name.clone(), choice(c)))
                        .collect(),
                )
            }
            (PickerKind::Preset, ObjectKind::Macro) => ("Select a macro preset", presets(self)),
            (PickerKind::Preset, ObjectKind::Special) => ("Select a special preset", presets(self)),
        };
        self.picker = Some(Picker {
            title,
            choices,
            filter: String::new(),
            selected: 0,
        });
    }

    fn choose(&mut self, choice: &Choice) {
        match choice {
            Choice::Combo {
                model_id,
                model_address,
                behavior,
            } => self.replace_combo(*model_id, *model_address, *behavior),
            Choice::Preset(p) => self.replace_preset(p),
            Choice::Behavior(b) => self.replace_behavior(*b),
        };
    }
}

pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut picker) = state.picker.take() else {
        return;
    };
    let mut accept = false;
    let mut cancel = false;
    let mut selected = picker.selected;
    let modal = egui::Modal::new(egui::Id::unique("picker")).show(ctx, |ui| {
        ui.set_width(LIST_WIDTH);
        ui.heading(picker.title);
        ui.horizontal(|ui| {
            let label = ui.label("Filter");
            ui.add(egui::TextEdit::singleline(&mut picker.filter).desired_width(f32::INFINITY))
                .labelled_by(label.id);
        });
        let needle = picker.filter.to_uppercase();
        let shown: Vec<usize> = (0..picker.choices.len())
            .filter(|i| picker.choices[*i].0.to_uppercase().contains(&needle))
            .collect();
        if !shown.contains(&selected) {
            selected = shown.first().copied().unwrap_or(usize::MAX);
        }
        let row_height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .max_height(LIST_HEIGHT)
            .show_rows(ui, row_height, shown.len(), |ui, range| {
                for i in &shown[range] {
                    let row = ui
                        .push_id(i, |ui| {
                            ui.add_sized(
                                [ui.available_width(), row_height],
                                egui::Button::selectable(*i == selected, &picker.choices[*i].0)
                                    .truncate(),
                            )
                        })
                        .inner;
                    if row.clicked() {
                        selected = *i;
                    }
                    accept |= row.double_clicked();
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            accept |= ui
                .add_enabled(!shown.is_empty(), egui::Button::new("Select"))
                .clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    picker.selected = selected;
    if accept {
        if let Some((_, choice)) = picker.choices.get(selected) {
            state.choose(choice);
        }
    } else if !cancel && !modal.should_close() {
        state.picker = Some(picker);
    }
}
