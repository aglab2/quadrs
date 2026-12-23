use crate::dialogs::level_label;
use crate::menu::MenuAction;
use crate::state::AppState;
use eframe::egui;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let Some(meta) = state.service.metadata() else {
        ui.weak("No ROM loaded");
        return;
    };
    ui.add(
        egui::Label::new(format!(
            "{} | {} | {}",
            meta.internal_name.trim_end(),
            meta.region.label(),
            meta.format.endian_label()
        ))
        .truncate(),
    );
    let levels = state.service.levels();
    let current = state.service.current_level_id();
    let mut action = None;
    egui::ComboBox::from_id_salt("level")
        .width(ui.available_width())
        .truncate()
        .selected_text(
            current.map_or_else(|| "Select a level".into(), |id| level_label(&levels, id)),
        )
        .show_ui(ui, |ui| {
            for level in &levels {
                let selected = current == Some(level.level_id);
                if ui.selectable_label(selected, level.label()).clicked() && !selected {
                    action = Some(MenuAction::LoadLevel(level.level_id));
                }
            }
        });
    let area = state.service.current_area_id();
    ui.horizontal_wrapped(|ui| {
        for id in state.service.area_ids() {
            let selected = area == Some(id);
            if ui
                .selectable_label(selected, format!("Area {id}"))
                .clicked()
                && !selected
            {
                action = Some(MenuAction::LoadArea(id));
            }
        }
    });
    if let Some(action) = action {
        state.apply(action);
    }
}
