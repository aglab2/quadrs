use crate::menu::menu_bar;
use crate::state::AppState;
use eframe::egui;

pub const UNSAVED_LABEL: &str = "Unsaved changes";

pub fn show(ui: &mut egui::Ui, state: &mut AppState) -> egui::Rect {
    egui::Panel::top("top_bar")
        .resizable(false)
        .show(ui, |ui| {
            if let Some(action) = menu_bar(ui, state.service.is_loaded()) {
                state.apply(action);
            }
            ui.separator();
            status_strip(ui, state);
        })
        .response
        .rect
}

fn status_strip(ui: &mut egui::Ui, state: &AppState) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(r) = state
                .renderer
                .as_ref()
                .filter(|_| !state.service.is_loaded())
            {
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
