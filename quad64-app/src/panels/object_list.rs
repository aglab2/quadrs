use crate::layout::SidebarTab;
use crate::panels::placeholder;
use crate::state::AppState;
use eframe::egui;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let text = match state.layout.sidebar_tab {
        SidebarTab::Objects => "No objects",
        SidebarTab::Warps => "No warps",
    };
    placeholder(ui, text);
}
