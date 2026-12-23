use crate::dialogs::level_label;
use crate::file_dialog::OpenDialog;
use crate::layout::LayoutState;
use crate::menu::MenuAction;
use crate::service::RomService;
use quad64_sm64::STARTUP_LEVEL;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererInfo {
    pub backend: String,
    pub adapter: String,
}

#[derive(Default)]
pub struct AppState {
    pub service: RomService,
    pub status: String,
    pub renderer: Option<RendererInfo>,
    pub layout: LayoutState,
    pub quit_requested: bool,
    pub open_dialog: OpenDialog,
    pub level_dialog: Option<u16>,
    pub rom_info_open: bool,
    pub error: Option<String>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            status: "No ROM loaded".into(),
            ..Self::default()
        }
    }

    pub fn open_rom<P: AsRef<Path>>(&mut self, path: P) -> bool {
        let path = path.as_ref();
        match self.service.open(path) {
            Ok(meta) => {
                self.level_dialog = None;
                self.error = None;
                let loaded = format!(
                    "Loaded {} ({}, {})",
                    meta.internal_name.trim_end(),
                    meta.region.label(),
                    meta.format.endian_label()
                );
                if self.load_level(STARTUP_LEVEL) {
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

    fn fail(&mut self, message: String) {
        self.status = message.clone();
        self.error = Some(message);
    }

    fn load_level(&mut self, level_id: u16) -> bool {
        let label = level_label(&self.service.levels(), level_id);
        match self.service.load_level(level_id) {
            Ok(()) => {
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
            Ok(()) => self.status = format!("Switched to area {area_id}"),
            Err(e) => self.fail(format!("Failed to load area {area_id}: {e}")),
        }
    }

    pub fn apply(&mut self, action: MenuAction) {
        match action {
            MenuAction::OpenRom => {
                if matches!(self.open_dialog, OpenDialog::Closed) {
                    self.open_dialog = OpenDialog::Requested;
                }
            }
            MenuAction::SelectLevel => {
                self.level_dialog = self
                    .service
                    .is_loaded()
                    .then(|| self.service.current_level_id().unwrap_or(STARTUP_LEVEL));
            }
            MenuAction::LoadLevel(level_id) => {
                self.load_level(level_id);
            }
            MenuAction::LoadArea(area_id) => self.load_area(area_id),
            MenuAction::ShowRomInfo => self.rom_info_open = self.service.is_loaded(),
            MenuAction::CloseRom => {
                self.service.close();
                self.level_dialog = None;
                self.rom_info_open = false;
                self.status = "No ROM loaded".into();
            }
            MenuAction::ShowView(view) => self.layout.central = view,
            MenuAction::Quit => self.quit_requested = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::CentralView;

    #[test]
    fn starts_without_rom() {
        let state = AppState::new();
        assert!(!state.service.is_loaded());
        assert!(!state.service.is_dirty());
        assert!(state.service.metadata().is_none());
        assert!(state.service.area_summary().is_err());
        assert_eq!(state.status, "No ROM loaded");
        assert!(state.renderer.is_none());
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
        state.apply(MenuAction::ShowView(CentralView::Textures));
        assert_eq!(state.layout.central, CentralView::Textures);
        state.apply(MenuAction::ShowView(CentralView::ScriptDumps));
        assert_eq!(state.layout.central, CentralView::ScriptDumps);
        state.apply(MenuAction::Quit);
        assert!(state.quit_requested);
    }

    #[test]
    fn level_actions_need_a_rom() {
        let mut state = AppState::new();
        state.apply(MenuAction::SelectLevel);
        assert_eq!(state.level_dialog, None);
        state.apply(MenuAction::ShowRomInfo);
        assert!(!state.rom_info_open);
        state.apply(MenuAction::OpenRom);
        assert!(matches!(state.open_dialog, OpenDialog::Requested));
        state.apply(MenuAction::LoadLevel(0x09));
        assert!(state.error.is_some());
    }
}
