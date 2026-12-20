pub const WINDOW_SIZE: [f32; 2] = [1280.0, 800.0];
pub const MIN_WINDOW_SIZE: [f32; 2] = [820.0, 522.0];

pub const SIDEBAR_DEFAULT_WIDTH: f32 = 280.0;
pub const SIDEBAR_MIN_WIDTH: f32 = 180.0;
pub const CENTRAL_MIN_WIDTH: f32 = 600.0;

pub const PROPERTIES_DEFAULT_FRACTION: f32 = 0.58;
pub const PROPERTIES_MIN_HEIGHT: f32 = 80.0;
pub const SIDEBAR_LIST_MIN_HEIGHT: f32 = 120.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CentralView {
    #[default]
    Viewport,
    Textures,
    ScriptDumps,
}

impl CentralView {
    pub const ALL: [CentralView; 3] = [Self::Viewport, Self::Textures, Self::ScriptDumps];

    pub fn label(self) -> &'static str {
        match self {
            Self::Viewport => "3D View",
            Self::Textures => "Textures",
            Self::ScriptDumps => "Script Dumps",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarTab {
    #[default]
    Objects,
    Warps,
}

impl SidebarTab {
    pub const ALL: [SidebarTab; 2] = [Self::Objects, Self::Warps];

    pub fn label(self) -> &'static str {
        match self {
            Self::Objects => "Objects",
            Self::Warps => "Warps",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutState {
    pub central: CentralView,
    pub sidebar_tab: SidebarTab,
}

pub fn sidebar_width_range(total_width: f32) -> (f32, f32) {
    let max = (total_width - CENTRAL_MIN_WIDTH).max(SIDEBAR_MIN_WIDTH);
    (SIDEBAR_MIN_WIDTH, max)
}

pub fn sidebar_default_width(total_width: f32) -> f32 {
    let (min, max) = sidebar_width_range(total_width);
    SIDEBAR_DEFAULT_WIDTH.clamp(min, max)
}

pub fn properties_height_range(sidebar_height: f32) -> (f32, f32) {
    let max = (sidebar_height - SIDEBAR_LIST_MIN_HEIGHT).max(PROPERTIES_MIN_HEIGHT);
    (PROPERTIES_MIN_HEIGHT, max)
}

pub fn properties_default_height(sidebar_height: f32) -> f32 {
    let (min, max) = properties_height_range(sidebar_height);
    (sidebar_height * PROPERTIES_DEFAULT_FRACTION).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_leaves_room_for_central() {
        let (min, max) = sidebar_width_range(WINDOW_SIZE[0]);
        assert_eq!(min, SIDEBAR_MIN_WIDTH);
        assert_eq!(max, WINDOW_SIZE[0] - CENTRAL_MIN_WIDTH);
        assert_eq!(sidebar_default_width(WINDOW_SIZE[0]), SIDEBAR_DEFAULT_WIDTH);
        let (_, max) = sidebar_width_range(MIN_WINDOW_SIZE[0]);
        assert!(max + CENTRAL_MIN_WIDTH <= MIN_WINDOW_SIZE[0]);
        assert!(sidebar_default_width(MIN_WINDOW_SIZE[0]) <= max);
    }

    #[test]
    fn sidebar_range_never_inverts() {
        for w in [0.0, 100.0, 600.0, 780.0, 1280.0] {
            let (min, max) = sidebar_width_range(w);
            assert!(min <= max);
            let d = sidebar_default_width(w);
            assert!((min..=max).contains(&d));
        }
    }

    #[test]
    fn properties_split_matches_orig_proportions() {
        let h = 700.0;
        let d = properties_default_height(h);
        assert!(d > h / 2.0 && d < h - SIDEBAR_LIST_MIN_HEIGHT);
        for h in [0.0, 100.0, 300.0, 1000.0] {
            let (min, max) = properties_height_range(h);
            assert!(min <= max);
            assert!((min..=max).contains(&properties_default_height(h)));
        }
    }

    #[test]
    fn default_layout_state() {
        let s = LayoutState::default();
        assert_eq!(s.central, CentralView::Viewport);
        assert_eq!(s.sidebar_tab, SidebarTab::Objects);
        assert_eq!(CentralView::ALL.len(), 3);
        assert_eq!(SidebarTab::ALL.map(SidebarTab::label), ["Objects", "Warps"]);
    }
}
