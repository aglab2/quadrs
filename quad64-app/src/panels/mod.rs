pub mod central;
pub mod level_select;
pub mod object_list;
pub mod properties;
pub mod script_dumps;
pub mod sidebar;
pub mod textures;
pub mod top_bar;
pub mod viewport;

use crate::state::AppState;
use crate::{dialogs, picker};
use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelRects {
    pub top_bar: egui::Rect,
    pub sidebar: egui::Rect,
    pub central: egui::Rect,
}

pub fn compose(ui: &mut egui::Ui, state: &mut AppState) -> PanelRects {
    let theme = state.settings.theme.egui();
    if ui.ctx().theme() != theme {
        ui.ctx().set_theme(theme);
    }
    let top_bar = top_bar::show(ui, state);
    let sidebar = sidebar::show(ui, state);
    let central = central::show(ui, state);
    picker::show(ui.ctx(), state);
    dialogs::show(ui.ctx(), state);
    let dragging = ui.input(|i| i.pointer.any_down() && !i.pointer.any_pressed());
    if !dragging && let Some(session) = state.service.session_mut() {
        session.finish_edit();
    }
    PanelRects {
        top_bar,
        sidebar,
        central,
    }
}

pub fn placeholder(ui: &mut egui::Ui, text: &str) {
    ui.centered_and_justified(|ui| {
        ui.weak(text);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{
        CENTRAL_MIN_WIDTH, CentralView, MIN_WINDOW_SIZE, SIDEBAR_DEFAULT_WIDTH, SidebarTab,
        WINDOW_SIZE,
    };

    fn input(size: [f32; 2]) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
            ..Default::default()
        }
    }

    fn frame(ctx: &egui::Context, state: &mut AppState, size: [f32; 2]) -> PanelRects {
        let mut rects = None;
        ctx.run_ui(input(size), |ui| rects = Some(compose(ui, state)))
            .drop_without_applying_deltas();
        rects.unwrap()
    }

    fn assert_tiled(r: &PanelRects, size: [f32; 2]) {
        let eps = 1.0;
        assert!(r.top_bar.min.x.abs() < eps && r.top_bar.min.y.abs() < eps);
        assert!((r.top_bar.max.x - size[0]).abs() < eps);
        assert!(r.top_bar.height() > 20.0 && r.top_bar.height() < 80.0);
        assert!(r.sidebar.min.x.abs() < eps);
        assert!((r.sidebar.min.y - r.top_bar.max.y).abs() < eps);
        assert!((r.sidebar.max.y - size[1]).abs() < eps);
        assert!(r.central.min.x >= r.sidebar.max.x - eps);
        assert!((r.central.min.y - r.top_bar.max.y).abs() < eps);
        assert!(r.central.max.x <= size[0] + eps);
        assert!(r.central.max.y <= size[1] + eps);
        assert!(r.central.width() >= CENTRAL_MIN_WIDTH - 2.0 * eps);
        assert!(r.central.height() > 100.0);
    }

    #[test]
    fn default_window_layout() {
        let ctx = egui::Context::default();
        let mut state = AppState::new();
        frame(&ctx, &mut state, WINDOW_SIZE);
        let r = frame(&ctx, &mut state, WINDOW_SIZE);
        assert_tiled(&r, WINDOW_SIZE);
        assert!((r.sidebar.width() - SIDEBAR_DEFAULT_WIDTH).abs() < 16.0);
        assert!(r.central.width() > r.sidebar.width() * 2.5);
    }

    #[test]
    fn layout_scales_on_resize() {
        let ctx = egui::Context::default();
        let mut state = AppState::new();
        for size in [
            WINDOW_SIZE,
            MIN_WINDOW_SIZE,
            [1920.0, 1080.0],
            [900.0, 600.0],
            WINDOW_SIZE,
        ] {
            frame(&ctx, &mut state, size);
            let r = frame(&ctx, &mut state, size);
            assert_tiled(&r, size);
        }
    }

    #[test]
    fn every_view_renders_without_rom() {
        let ctx = egui::Context::default();
        let mut state = AppState::new();
        for central in CentralView::ALL {
            for tab in SidebarTab::ALL {
                state.layout.central = central;
                state.layout.sidebar_tab = tab;
                let r = frame(&ctx, &mut state, WINDOW_SIZE);
                assert_tiled(&r, WINDOW_SIZE);
                assert_eq!(state.layout.central, central);
                assert_eq!(state.layout.sidebar_tab, tab);
            }
        }
    }
}
