use crate::layout::CentralView;
use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    CloseRom,
    ShowView(CentralView),
    Quit,
}

pub fn menu_bar(ui: &mut egui::Ui, rom_loaded: bool) -> Option<MenuAction> {
    let mut action = None;
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            ui.add_enabled(false, egui::Button::new("Load ROM"));
            ui.add_enabled(false, egui::Button::new("Save ROM"));
            ui.add_enabled(false, egui::Button::new("Save ROM as..."));
            ui.add_enabled(false, egui::Button::new("Launch ROM"));
            ui.separator();
            if ui
                .add_enabled(rom_loaded, egui::Button::new("Close ROM"))
                .clicked()
            {
                action = Some(MenuAction::CloseRom);
            }
            if ui.button("Exit").clicked() {
                action = Some(MenuAction::Quit);
            }
        });
        ui.menu_button("Edit", |ui| {
            ui.add_enabled(false, egui::Button::new("Object Combo/Preset"));
            ui.add_enabled(false, egui::Button::new("Model ID"));
            ui.add_enabled(false, egui::Button::new("Behavior"));
            ui.add_enabled(false, egui::Button::new("Beh. Parameters"));
            ui.add_enabled(false, egui::Button::new("Warp"));
        });
        ui.menu_button("View", |ui| {
            ui.add_enabled(false, egui::Button::new("Select Level"));
            ui.add_enabled(false, egui::Button::new("Select Area"));
            if ui.button("3D View").clicked() {
                action = Some(MenuAction::ShowView(CentralView::Viewport));
            }
            if ui.button("Textures").clicked() {
                action = Some(MenuAction::ShowView(CentralView::Textures));
            }
            if ui.button("Script Dumps").clicked() {
                action = Some(MenuAction::ShowView(CentralView::ScriptDumps));
            }
            ui.add_enabled(false, egui::Button::new("ROM Info"));
        });
    });
    action
}
