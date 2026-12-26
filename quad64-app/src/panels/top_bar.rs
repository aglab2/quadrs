use crate::menu::{edit_menu, file_menu};
use crate::state::AppState;
use eframe::egui;

pub const UNSAVED_LABEL: &str = "Unsaved changes";

pub fn show(ui: &mut egui::Ui, state: &mut AppState) -> egui::Rect {
    egui::Panel::top("top_bar")
        .resizable(false)
        .show(ui, |ui| {
            let action = egui::MenuBar::new()
                .ui(ui, |ui| {
                    let session = state.service.session();
                    let can_undo = session.is_some_and(|s| s.can_undo());
                    let can_redo = session.is_some_and(|s| s.can_redo());
                    let action = file_menu(ui, state.service.is_loaded())
                        .or(edit_menu(ui, can_undo, can_redo));
                    ui.separator();
                    status(ui, state);
                    action
                })
                .inner;
            if let Some(action) = action {
                state.apply(action);
            }
        })
        .response
        .rect
}

fn status(ui: &mut egui::Ui, state: &AppState) {
    if state.service.is_dirty() {
        ui.colored_label(ui.visuals().warn_fg_color, UNSAVED_LABEL);
    }
    ui.add(egui::Label::new(&state.status).truncate());
}
