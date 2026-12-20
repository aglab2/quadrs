use crate::layout::CentralView;
use crate::panels::{script_dumps, textures, viewport};
use crate::state::AppState;
use eframe::egui;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) -> egui::Rect {
    egui::CentralPanel::default_margins()
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for view in CentralView::ALL {
                    ui.selectable_value(&mut state.layout.central, view, view.label());
                }
            });
            ui.separator();
            match state.layout.central {
                CentralView::Viewport => viewport::show(ui, state),
                CentralView::Textures => textures::show(ui, state),
                CentralView::ScriptDumps => script_dumps::show(ui, state),
            }
        })
        .response
        .rect
}
