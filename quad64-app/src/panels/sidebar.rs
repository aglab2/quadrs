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
    let act = state.selected_act();
    ui.horizontal(|ui| {
        for tab in SidebarTab::ALL {
            ui.selectable_value(&mut state.layout.sidebar_tab, tab, tab.label());
        }
        if state.layout.sidebar_tab == SidebarTab::Objects {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if search_button(ui, state.browser.open, act).clicked() {
                    state.browser.open = !state.browser.open;
                }
            });
        }
    });
    if state.layout.sidebar_tab == SidebarTab::Objects && state.browser.open {
        browser(ui, &mut state.browser, state.service.has_acts());
    }
}

fn search_button(ui: &mut egui::Ui, open: bool, act: Option<u8>) -> egui::Response {
    const HINT: &str = "Search, group and sort objects";
    let icon = egui::IdSalt::new("search_icon");
    let mut button = egui::Button::selectable(
        open || act.is_some(),
        egui::Atom::custom(icon, egui::Vec2::splat(12.0)),
    );
    if let Some(act) = act {
        button = button.right_text(act_label(Some(act)));
    }
    let button = button.atom_ui(ui);
    let response = button.response.clone();
    if let Some(rect) = button.rect(icon) {
        let stroke = egui::Stroke::new(
            1.5,
            ui.style()
                .interact_selectable(&response, open || act.is_some())
                .text_color(),
        );
        let center = rect.min + egui::vec2(5.0, 5.0);
        ui.painter().circle_stroke(center, 4.0, stroke);
        ui.painter()
            .line_segment([center + egui::Vec2::splat(3.0), rect.max], stroke);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, HINT));
    response.on_hover_text(HINT)
}

fn browser(ui: &mut egui::Ui, browser: &mut Browser, has_acts: bool) {
    ui.add_space(2.0);
    let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, layout, |ui| {
        let shown = browser.act.filter(|_| has_acts);
        ui.add_enabled_ui(has_acts, |ui| {
            egui::ComboBox::from_id_salt("selected_act")
                .width(0.0)
                .selected_text(act_label(shown))
                .show_ui(ui, |ui| {
                    for act in std::iter::once(None).chain((1..=6).map(Some)) {
                        ui.selectable_value(&mut browser.act, act, act_label(act));
                    }
                });
        })
        .response
        .on_hover_text("Objects that do not appear in this act are gray")
        .on_disabled_hover_text("Only the main courses have acts");
        ui.add(
            egui::TextEdit::singleline(&mut browser.filter)
                .hint_text("Filter all areas")
                .desired_width(f32::INFINITY),
        );
    });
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

fn act_label(act: Option<u8>) -> String {
    act.map_or_else(|| "Any act".into(), |act| format!("Act {act}"))
}
