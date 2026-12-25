use crate::browser::{Browser, GroupBy, SortBy};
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
                tabs(ui, state);
                ui.separator();
                object_list::show(ui, state);
            });
        })
        .response
        .rect
}

fn tabs(ui: &mut egui::Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        for tab in SidebarTab::ALL {
            ui.selectable_value(&mut state.layout.sidebar_tab, tab, tab.label());
        }
        if state.layout.sidebar_tab == SidebarTab::Objects {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if search_button(ui, state.browser.open).clicked() {
                    state.browser.open = !state.browser.open;
                }
            });
        }
    });
    if state.layout.sidebar_tab == SidebarTab::Objects && state.browser.open {
        browser(ui, &mut state.browser);
    }
}

fn search_button(ui: &mut egui::Ui, open: bool) -> egui::Response {
    const HINT: &str = "Search, group and sort objects";
    let icon = egui::IdSalt::new("search_icon");
    let button = egui::Button::selectable(open, egui::Atom::custom(icon, egui::Vec2::splat(12.0)))
        .atom_ui(ui);
    let response = button.response.clone();
    if let Some(rect) = button.rect(icon) {
        let stroke = egui::Stroke::new(
            1.5,
            ui.style().interact_selectable(&response, open).text_color(),
        );
        let center = rect.min + egui::vec2(5.0, 5.0);
        ui.painter().circle_stroke(center, 4.0, stroke);
        ui.painter()
            .line_segment([center + egui::Vec2::splat(3.0), rect.max], stroke);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, HINT));
    response.on_hover_text(HINT)
}

fn browser(ui: &mut egui::Ui, browser: &mut Browser) {
    ui.add_space(2.0);
    ui.add(
        egui::TextEdit::singleline(&mut browser.filter)
            .hint_text("Filter objects in all areas")
            .desired_width(f32::INFINITY),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("Group");
        egui::ComboBox::from_id_salt("group_by")
            .width(0.0)
            .selected_text(browser.group_by.label())
            .show_ui(ui, |ui| {
                for option in GroupBy::ALL {
                    ui.selectable_value(&mut browser.group_by, option, option.label());
                }
            });
        ui.label("Sort");
        egui::ComboBox::from_id_salt("sort_by")
            .width(0.0)
            .selected_text(browser.sort_by.label())
            .show_ui(ui, |ui| {
                for option in SortBy::ALL {
                    ui.selectable_value(&mut browser.sort_by, option, option.label());
                }
            });
    });
}
