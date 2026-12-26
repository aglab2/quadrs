use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    OpenRom,
    SaveRom,
    SaveRomAs,
    Undo,
    Redo,
    LaunchRom,
    LoadLevel(u16),
    LoadArea(u8),
    ShowExport,
    ShowCoins,
    ShowRomInfo,
    CloseRom,
    RenameCombo,
    ShowSettings,
    ShowControls,
    Quit,
}

pub fn edit_menu(ui: &mut egui::Ui, can_undo: bool, can_redo: bool) -> Option<MenuAction> {
    let mut action = None;
    ui.menu_button("Edit", |ui| {
        for (enabled, label, keys, value) in [
            (can_undo, "Undo", "Ctrl+Z", MenuAction::Undo),
            (can_redo, "Redo", "Ctrl+Shift+Z", MenuAction::Redo),
        ] {
            let button = egui::Button::new(label).shortcut_text(keys);
            if ui.add_enabled(enabled, button).clicked() {
                action = Some(value);
            }
        }
    });
    action
}

pub fn file_menu(ui: &mut egui::Ui, rom_loaded: bool) -> Option<MenuAction> {
    let mut action = None;
    ui.menu_button("File", |ui| {
        let mut item = |ui: &mut egui::Ui, enabled, label: &str, keys: &str, value| {
            let button = egui::Button::new(label).shortcut_text(keys);
            if ui.add_enabled(enabled, button).clicked() {
                action = Some(value);
            }
        };
        item(ui, true, "Load ROM", "Ctrl+O", MenuAction::OpenRom);
        item(ui, rom_loaded, "Save ROM", "Ctrl+S", MenuAction::SaveRom);
        item(ui, rom_loaded, "Save ROM as...", "", MenuAction::SaveRomAs);
        item(ui, rom_loaded, "Launch ROM", "", MenuAction::LaunchRom);
        ui.separator();
        item(ui, rom_loaded, "Export JSON...", "", MenuAction::ShowExport);
        item(ui, rom_loaded, "Coin Counter", "", MenuAction::ShowCoins);
        item(ui, rom_loaded, "ROM Info", "", MenuAction::ShowRomInfo);
        item(ui, true, "Settings", "", MenuAction::ShowSettings);
        item(ui, true, "Controls", "", MenuAction::ShowControls);
        ui.separator();
        item(ui, rom_loaded, "Close ROM", "", MenuAction::CloseRom);
        item(ui, true, "Exit", "", MenuAction::Quit);
    });
    action
}
