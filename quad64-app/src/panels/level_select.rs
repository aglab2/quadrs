use crate::state::AppState;
use eframe::egui;

pub fn show(ui: &mut egui::Ui, _state: &mut AppState) {
    ui.weak("Level / area selection");
}
