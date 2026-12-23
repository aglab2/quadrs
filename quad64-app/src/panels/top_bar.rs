use crate::menu::{MenuContext, menu_bar};
use crate::service::AreaSummary;
use crate::state::AppState;
use eframe::egui;

pub const UNSAVED_LABEL: &str = "Unsaved changes";

pub fn show(ui: &mut egui::Ui, state: &mut AppState) -> egui::Rect {
    egui::Panel::top("top_bar")
        .resizable(false)
        .show(ui, |ui| {
            let context = MenuContext {
                rom_loaded: state.service.is_loaded(),
                area_ids: state.service.area_ids(),
                current_area: state.service.current_area_id(),
                edit: state.edit_context(),
                theme: state.settings.theme,
            };
            if let Some(action) = menu_bar(ui, &context) {
                state.apply(action);
            }
            ui.separator();
            status_strip(ui, state);
        })
        .response
        .rect
}

pub fn summary_text(s: &AreaSummary) -> String {
    format!(
        "Level 0x{:02X} Area {} | Objects: {} | Macro: {} | Special: {} | Warps: {}",
        s.level_id, s.area_id, s.regular_objects, s.macro_objects, s.special_objects, s.warps
    )
}

fn status_strip(ui: &mut egui::Ui, state: &AppState) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Ok(summary) = state.service.area_summary() {
                ui.label(summary_text(&summary));
            } else if let Some(r) = &state.renderer {
                ui.weak(format!("wgpu {} | {}", r.backend, r.adapter));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if state.service.is_dirty() {
                    ui.colored_label(ui.visuals().warn_fg_color, UNSAVED_LABEL);
                }
                ui.add(egui::Label::new(&state.status).truncate());
            });
        });
    });
}
