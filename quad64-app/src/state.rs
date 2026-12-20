use crate::layout::LayoutState;
use crate::menu::MenuAction;
use crate::service::RomService;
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
                self.status = format!(
                    "Loaded {} ({:?}, {:?})",
                    meta.internal_name.trim_end(),
                    meta.region,
                    meta.format
                );
                true
            }
            Err(e) => {
                self.status = format!("Failed to open {}: {e}", path.display());
                false
            }
        }
    }

    pub fn apply(&mut self, action: MenuAction) {
        match action {
            MenuAction::CloseRom => {
                self.service.close();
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
}
