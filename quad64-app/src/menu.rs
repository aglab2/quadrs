use crate::layout::CentralView;
use eframe::egui;

const AREA_MENU_COUNT: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    OpenRom,
    SelectLevel,
    LoadLevel(u16),
    LoadArea(u8),
    ShowRomInfo,
    CloseRom,
    ShowView(CentralView),
    Quit,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuContext {
    pub rom_loaded: bool,
    pub area_ids: Vec<u8>,
    pub current_area: Option<u8>,
}

pub fn menu_bar(ui: &mut egui::Ui, context: &MenuContext) -> Option<MenuAction> {
    let mut action = None;
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            if ui.button("Load ROM").clicked() {
                action = Some(MenuAction::OpenRom);
            }
            ui.add_enabled(false, egui::Button::new("Save ROM"));
            ui.add_enabled(false, egui::Button::new("Save ROM as..."));
            ui.add_enabled(false, egui::Button::new("Launch ROM"));
            ui.separator();
            if ui
                .add_enabled(context.rom_loaded, egui::Button::new("Close ROM"))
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
            if ui
                .add_enabled(context.rom_loaded, egui::Button::new("Select Level"))
                .clicked()
            {
                action = Some(MenuAction::SelectLevel);
            }
            ui.menu_button("Select Area", |ui| {
                for id in 0..AREA_MENU_COUNT {
                    let button = egui::Button::selectable(
                        context.current_area == Some(id),
                        format!("Area {id}"),
                    );
                    if ui
                        .add_enabled(context.area_ids.contains(&id), button)
                        .clicked()
                    {
                        action = Some(MenuAction::LoadArea(id));
                    }
                }
            });
            if ui.button("3D View").clicked() {
                action = Some(MenuAction::ShowView(CentralView::Viewport));
            }
            if ui.button("Textures").clicked() {
                action = Some(MenuAction::ShowView(CentralView::Textures));
            }
            if ui.button("Script Dumps").clicked() {
                action = Some(MenuAction::ShowView(CentralView::ScriptDumps));
            }
            if ui
                .add_enabled(context.rom_loaded, egui::Button::new("ROM Info"))
                .clicked()
            {
                action = Some(MenuAction::ShowRomInfo);
            }
        });
    });
    action
}
