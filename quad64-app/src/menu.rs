use crate::editor::{EditContext, Field};
use crate::layout::CentralView;
use crate::settings::ThemeChoice;
use eframe::egui;

const AREA_MENU_COUNT: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    OpenRom,
    SaveRom,
    SaveRomAs,
    LaunchRom,
    SelectLevel,
    LoadLevel(u16),
    LoadArea(u8),
    ShowRomInfo,
    CloseRom,
    ShowView(CentralView),
    ReplacePreset,
    ReplaceBehavior,
    Focus(Field),
    RenameCombo,
    SetTheme(ThemeChoice),
    ShowSettings,
    Quit,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuContext {
    pub rom_loaded: bool,
    pub area_ids: Vec<u8>,
    pub current_area: Option<u8>,
    pub edit: EditContext,
    pub theme: ThemeChoice,
}

pub fn menu_bar(ui: &mut egui::Ui, context: &MenuContext) -> Option<MenuAction> {
    let mut action = None;
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            if ui.button("Load ROM").clicked() {
                action = Some(MenuAction::OpenRom);
            }
            let mut item = |ui: &mut egui::Ui, label: &str, keys: &str, value| {
                let button = egui::Button::new(label).shortcut_text(keys);
                if ui.add_enabled(context.rom_loaded, button).clicked() {
                    action = Some(value);
                }
            };
            item(ui, "Save ROM", "Ctrl+S", MenuAction::SaveRom);
            item(ui, "Save ROM as...", "", MenuAction::SaveRomAs);
            item(ui, "Launch ROM", "", MenuAction::LaunchRom);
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
            let edit = context.edit;
            let mut item = |ui: &mut egui::Ui, enabled, label: &str, value| {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    action = Some(value);
                }
            };
            item(
                ui,
                edit.preset,
                "Object Combo/Preset",
                MenuAction::ReplacePreset,
            );
            item(
                ui,
                edit.regular,
                "Model ID",
                MenuAction::Focus(Field::ModelId),
            );
            item(ui, edit.regular, "Behavior", MenuAction::ReplaceBehavior);
            ui.menu_button("Beh. Parameters", |ui| {
                for (i, enabled) in edit.params.into_iter().enumerate() {
                    item(
                        ui,
                        enabled,
                        &format!("B. Param {}", i + 1),
                        MenuAction::Focus(Field::BehaviorParam(i)),
                    );
                }
            });
            item(ui, edit.warp, "Warp", MenuAction::Focus(Field::Warp));
            ui.separator();
            item(
                ui,
                edit.rename,
                "Object Combo Name",
                MenuAction::RenameCombo,
            );
            item(ui, true, "Settings", MenuAction::ShowSettings);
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
            ui.menu_button("Theme", |ui| {
                for theme in ThemeChoice::ALL {
                    if ui.radio(context.theme == theme, theme.label()).clicked() {
                        action = Some(MenuAction::SetTheme(theme));
                        ui.close();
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
