use crate::layout::{
    SidebarTab, properties_default_height, properties_height_range, sidebar_default_width,
    sidebar_width_range,
};
use crate::panels::{level_select, object_list, properties};
use crate::state::AppState;
use eframe::egui;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) -> egui::Rect {
    let total = ui.available_width();
    let (min, max) = sidebar_width_range(total);
    egui::Panel::left("sidebar")
        .resizable(true)
        .default_size(sidebar_default_width(total))
        .size_range(min..=max)
        .show(ui, |ui| {
            let height = ui.available_height();
            let (pmin, pmax) = properties_height_range(height);
            egui::Panel::bottom("sidebar_properties")
                .resizable(true)
                .default_size(properties_default_height(height))
                .size_range(pmin..=pmax)
                .show(ui, |ui| properties::show(ui, state));
            egui::CentralPanel::default_margins().show(ui, |ui| {
                level_select::show(ui, state);
                ui.separator();
                tabs(ui, &mut state.layout.sidebar_tab);
                ui.separator();
                object_list::show(ui, state);
            });
        })
        .response
        .rect
}

fn tabs(ui: &mut egui::Ui, current: &mut SidebarTab) {
    ui.horizontal(|ui| {
        for tab in SidebarTab::ALL {
            ui.selectable_value(current, tab, tab.label());
        }
    });
}
