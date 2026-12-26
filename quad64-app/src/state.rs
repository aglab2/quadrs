use crate::browser::Browser;
use crate::coin_counter::CoinCounter;
use crate::dialogs::level_label;
use crate::file_dialog::{FileDialog, FileRequest};
use crate::layout::{LayoutState, SidebarTab};
use crate::menu::MenuAction;
use crate::picker::Picker;
use crate::script_dumps::ScriptDumpState;
use crate::selection::{ItemRef, Selection};
use crate::service::RomService;
use crate::settings::{SETTINGS_FILE, Settings};
use crate::textures::TextureEditor;
use crate::viewer::{CameraMode, ViewportState};
use quad64_sm64::{ExportOptions, RomFormat, RomKind, STARTUP_LEVEL, object_combos_file_name};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct AppState {
    pub service: RomService,
    pub status: String,
    pub layout: LayoutState,
    pub quit_requested: bool,
    pub file_dialog: FileDialog,
    pub rom_info_open: bool,
    pub controls_open: bool,
    pub error: Option<String>,
    pub selection: Selection,
    pub browser: Browser,
    pub reveal_selection: bool,
    pub picker: Option<Picker>,
    pub rename: Option<String>,
    pub unsaved: Option<MenuAction>,
    pub after_save: Option<MenuAction>,
    pub save_as_open: bool,
    pub export: Option<ExportOptions>,
    pub coins: CoinCounter,
    pub settings: Settings,
    pub settings_draft: Option<Settings>,
    pub config_dir: Option<PathBuf>,
    pub viewport: ViewportState,
    pub textures: TextureEditor,
    pub script_dumps: ScriptDumpState,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            status: "No ROM loaded".into(),
            ..Self::default()
        }
    }

    pub fn with_config_dir(dir: Option<PathBuf>) -> Self {
        let mut state = Self::new();
        state.config_dir = dir;
        if let Some(path) = state.settings_path() {
            match Settings::load(&path) {
                Ok(settings) => state.settings = settings,
                Err(e) => state.fail(format!("Failed to read {}: {e}", path.display())),
            }
        }
        state
    }

    fn settings_path(&self) -> Option<PathBuf> {
        self.config_dir.as_ref().map(|d| d.join(SETTINGS_FILE))
    }

    pub fn update_settings(&mut self, settings: Settings) {
        if self.settings == settings {
            return;
        }
        self.settings = settings;
        if let Some(path) = self.settings_path()
            && let Err(e) = self.settings.save(&path)
        {
            self.fail(format!("Failed to save {}: {e}", path.display()));
        }
    }

    pub fn rom_path(&self) -> Option<PathBuf> {
        self.service.session()?.path().map(Path::to_path_buf)
    }

    pub fn window_title(&self) -> String {
        let app = crate::app::APP_TITLE;
        if !self.service.is_loaded() {
            return app.into();
        }
        let name = self
            .rom_path()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "Untitled ROM".into());
        let mark = if self.service.is_dirty() { "*" } else { "" };
        format!("{mark}{name} - {app}")
    }

    fn remember_rom(&mut self) {
        let last_rom = self
            .rom_path()
            .map(|p| std::path::absolute(&p).unwrap_or(p));
        self.update_settings(Settings {
            last_rom,
            ..self.settings.clone()
        });
    }

    fn combos_path(&self) -> Option<PathBuf> {
        let meta = self.service.metadata()?;
        let dir = self.config_dir.as_ref()?;
        if meta.kind == RomKind::Decomp {
            let rom = self.rom_path()?;
            let name = rom.file_stem()?.to_string_lossy();
            return Some(dir.join(format!("ObjectCombos_decomp_{name}.json")));
        }
        Some(dir.join(object_combos_file_name(meta.region)))
    }

    fn load_user_combos(&mut self) {
        let Some(path) = self.combos_path().filter(|p| p.exists()) else {
            return;
        };
        if let Some(session) = self.service.session_mut()
            && let Err(e) = session.load_object_combos(&path)
        {
            self.fail(format!("Failed to read {}: {e}", path.display()));
        }
    }

    pub fn open_rom<P: AsRef<Path>>(&mut self, path: P) -> bool {
        let path = path.as_ref();
        match self.service.open(path) {
            Ok(meta) => {
                self.reset_editing();
                self.error = None;
                let loaded = format!(
                    "Loaded {} ({}, {})",
                    meta.internal_name.trim_end(),
                    meta.region.label(),
                    meta.format.endian_label()
                );
                self.load_user_combos();
                self.remember_rom();
                let session = self.service.session();
                let startup_error = session.and_then(|s| s.startup_error()).map(String::from);
                if let Some(e) = startup_error {
                    self.fail(format!("No levels in {}: {e}", path.display()));
                } else if self.load_level(STARTUP_LEVEL) {
                    self.status = loaded;
                }
                true
            }
            Err(e) => {
                self.fail(format!("Failed to open {}: {e}", path.display()));
                false
            }
        }
    }

    pub fn fail(&mut self, message: String) {
        self.status = message.clone();
        self.error = Some(message);
    }

    pub(crate) fn reset_editing(&mut self) {
        self.selection.clear();
        self.picker = None;
        self.rename = None;
        self.viewport.drag = None;
        self.viewport.pad = None;
        self.viewport.walls.clear();
    }

    fn load_level(&mut self, level_id: u16) -> bool {
        let label = level_label(self.service.levels(), level_id);
        match self.service.load_level(level_id) {
            Ok(()) => {
                self.reset_editing();
                self.viewport.camera.set_mode(CameraMode::Fly, None);
                self.status = format!("Loaded {label}");
                true
            }
            Err(e) => {
                self.fail(format!("Failed to load {label}: {e}"));
                false
            }
        }
    }

    fn load_area(&mut self, area_id: u8) {
        if self.service.current_area_id() == Some(area_id) {
            return;
        }
        match self.service.load_area(area_id) {
            Ok(()) => {
                self.reset_editing();
                self.status = format!("Switched to area {area_id}");
            }
            Err(e) => self.fail(format!("Failed to load area {area_id}: {e}")),
        }
    }

    pub fn selected_act(&self) -> Option<u8> {
        self.browser.act.filter(|_| self.service.has_acts())
    }

    pub fn pick(&mut self, item: ItemRef, extend: bool) {
        let area = match item {
            ItemRef::Object(id) => id.area_id,
            ItemRef::Warp(id) => id.area_id,
        };
        self.load_area(area);
        if self.service.current_area_id() == Some(area) {
            self.selection.click(item, extend);
        }
    }

    pub fn select_item(&mut self, item: ItemRef, extend: bool) {
        self.selection.click(item, extend);
        self.layout.sidebar_tab = match item {
            ItemRef::Object(_) => SidebarTab::Objects,
            ItemRef::Warp(_) => SidebarTab::Warps,
        };
        self.reveal_selection = true;
    }

    pub fn save_rom(&mut self) -> bool {
        let Some(session) = self.service.session_mut() else {
            return false;
        };
        let result = session.save();
        self.saved(result.map_err(|e| e.to_string()))
    }

    pub fn save_rom_as<P: AsRef<Path>>(&mut self, path: P, format: RomFormat) -> bool {
        let Some(session) = self.service.session_mut() else {
            return false;
        };
        let result = session.save_as(path.as_ref(), format);
        self.saved(result.map_err(|e| format!("{}: {e}", path.as_ref().display())))
    }

    fn saved(&mut self, result: Result<(), String>) -> bool {
        let next = self.after_save.take();
        match result {
            Ok(()) => {
                self.remember_rom();
                let path = self.rom_path().unwrap_or_default();
                self.status = format!("Saved {}", path.display());
                if let Some(action) = next {
                    self.perform(action);
                }
                true
            }
            Err(e) => {
                self.fail(format!("Failed to save the ROM: {e}"));
                false
            }
        }
    }

    pub fn resolve_unsaved(&mut self, save: bool) {
        let Some(action) = self.unsaved.take() else {
            return;
        };
        if save {
            self.after_save = Some(action);
            self.perform(MenuAction::SaveRom);
        } else {
            self.perform(action);
        }
    }

    pub fn set_emulator(&mut self, path: PathBuf) {
        if let Some(draft) = &mut self.settings_draft {
            draft.emulator = Some(path);
            return;
        }
        self.update_settings(Settings {
            emulator: Some(path),
            ..self.settings.clone()
        });
        self.apply(MenuAction::LaunchRom);
    }

    fn launch_rom(&mut self) {
        let Some(emulator) = self.settings.emulator.clone() else {
            self.request_file(FileRequest::Emulator);
            return;
        };
        let Some(rom) = self.rom_path() else {
            self.fail("Save the ROM to a file before launching it".into());
            return;
        };
        match std::process::Command::new(&emulator).arg(&rom).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
                self.status = format!("Launched {}", emulator.display());
            }
            Err(e) => self.fail(format!("Failed to launch {}: {e}", emulator.display())),
        }
    }

    fn request_file(&mut self, request: FileRequest) {
        if matches!(self.file_dialog, FileDialog::Closed) {
            self.file_dialog = FileDialog::Requested(request);
        }
    }

    pub fn start_save_as(&mut self, format: crate::file_dialog::SaveFormat) {
        self.save_as_open = false;
        self.request_file(FileRequest::SaveRom(format));
    }

    pub fn start_export(&mut self, options: ExportOptions) {
        self.export = None;
        self.request_file(FileRequest::ExportJson(options));
    }

    pub fn export_json<P: AsRef<Path>>(&mut self, path: P, options: ExportOptions) -> bool {
        let Some(session) = self.service.session() else {
            return false;
        };
        let path = path.as_ref();
        match session.export_json_to(path, &options) {
            Ok(()) => {
                self.status = format!("Exported {}", path.display());
                true
            }
            Err(e) => {
                self.fail(format!("Failed to export {}: {e}", path.display()));
                false
            }
        }
    }

    pub fn export_name(&self, options: &ExportOptions) -> String {
        let path = self.rom_path();
        let rom = path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| "rom".into(), |s| s.to_string_lossy().into_owned());
        match self.service.current_level_id() {
            Some(level) if !options.whole_rom => format!("{rom}_{level:02X}.json"),
            _ => format!("{rom}.json"),
        }
    }

    pub fn rename_combo(&mut self, name: &str) -> bool {
        let Some((_, object)) = self.primary_object() else {
            return false;
        };
        let path = self.combos_path();
        let data = *object.data();
        let Some(session) = self.service.session_mut() else {
            return false;
        };
        let result = session
            .rename_object_combo(&data, name)
            .and_then(|()| match &path {
                Some(path) => session.save_object_combos(path),
                None => Ok(()),
            });
        if let Err(e) = result {
            self.fail(format!("Failed to rename the object combo: {e}"));
            return false;
        }
        self.status = format!("Renamed object combo to {name}");
        true
    }

    fn guarded(&self, action: MenuAction) -> bool {
        match action {
            MenuAction::OpenRom | MenuAction::CloseRom | MenuAction::Quit => true,
            MenuAction::LaunchRom => self.settings.emulator.is_some(),
            _ => false,
        }
    }

    pub fn apply(&mut self, action: MenuAction) {
        if !self.guarded(action) || !self.service.is_dirty() {
            self.perform(action);
        } else if action == MenuAction::LaunchRom && self.settings.auto_save_on_launch {
            self.after_save = Some(action);
            self.perform(MenuAction::SaveRom);
        } else {
            self.unsaved = Some(action);
        }
    }

    fn perform(&mut self, action: MenuAction) {
        match action {
            MenuAction::OpenRom => self.request_file(FileRequest::OpenRom),
            MenuAction::SaveRom => {
                if self.service.is_loaded() && self.rom_path().is_none() {
                    self.save_as_open = true;
                } else {
                    self.save_rom();
                }
            }
            MenuAction::SaveRomAs => self.save_as_open = self.service.is_loaded(),
            MenuAction::Undo => self.undo(),
            MenuAction::Redo => self.redo(),
            MenuAction::LaunchRom => {
                if self.service.is_loaded() {
                    self.launch_rom();
                }
            }
            MenuAction::LoadLevel(level_id) => {
                self.load_level(level_id);
            }
            MenuAction::LoadArea(area_id) => self.load_area(area_id),
            MenuAction::ShowExport => {
                self.export = self.service.is_loaded().then(ExportOptions::default);
            }
            MenuAction::ShowCoins => self.coins.open = self.service.is_loaded(),
            MenuAction::ShowControls => self.controls_open = true,
            MenuAction::ShowRomInfo => self.rom_info_open = self.service.is_loaded(),
            MenuAction::CloseRom => {
                self.service.close();
                self.reset_editing();
                self.rom_info_open = false;
                self.export = None;
                self.coins = CoinCounter::default();
                self.status = "No ROM loaded".into();
            }
            MenuAction::RenameCombo => {
                self.rename = self.primary_object().and_then(|(_, object)| {
                    let session = self.service.session()?;
                    session.object_name(object.data()).ok()
                });
            }
            MenuAction::ShowSettings => self.settings_draft = Some(self.settings.clone()),
            MenuAction::Quit => self.quit_requested = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_without_rom() {
        let state = AppState::new();
        assert!(!state.service.is_loaded());
        assert!(!state.service.is_dirty());
        assert!(state.service.metadata().is_none());
        assert!(state.service.area_summary().is_err());
        assert_eq!(state.status, "No ROM loaded");
        assert_eq!(state.layout, LayoutState::default());
        assert!(!state.quit_requested);
    }

    #[test]
    fn failed_open_keeps_state_empty() {
        let mut state = AppState::new();
        assert!(!state.open_rom("/nonexistent/quad64.z64"));
        assert!(!state.service.is_loaded());
        assert!(state.status.starts_with("Failed to open"));
    }

    #[test]
    fn invalid_bytes_are_rejected() {
        let mut state = AppState::new();
        assert!(state.service.open_bytes(vec![0; 16]).is_err());
        assert!(!state.service.is_loaded());
    }

    #[test]
    fn menu_actions_update_state() {
        let mut state = AppState::new();
        state.apply(MenuAction::CloseRom);
        assert!(!state.service.is_loaded());
        assert_eq!(state.status, "No ROM loaded");
        state.apply(MenuAction::Quit);
        assert!(state.quit_requested);
    }

    #[test]
    fn level_actions_need_a_rom() {
        let mut state = AppState::new();
        state.apply(MenuAction::ShowRomInfo);
        assert!(!state.rom_info_open);
        state.apply(MenuAction::OpenRom);
        assert!(matches!(
            state.file_dialog,
            FileDialog::Requested(FileRequest::OpenRom)
        ));
        state.apply(MenuAction::LoadLevel(0x09));
        assert!(state.error.is_some());
    }
}
