use crate::panels::placeholder;
use crate::state::AppState;
use eframe::egui;

pub fn show(ui: &mut egui::Ui, _state: &mut AppState) {
    placeholder(ui, "No object selected");
}
