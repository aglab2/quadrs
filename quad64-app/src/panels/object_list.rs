use crate::browser::{Group, Row, step};
use crate::layout::SidebarTab;
use crate::panels::placeholder;
use crate::selection::ItemRef;
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{ObjectEntry, WarpKind};

fn object_groups(state: &AppState) -> Option<Vec<Group>> {
    let session = state.service.session()?;
    let is_shown = |e: &ObjectEntry| !state.settings.hides(e, &state.selection);
    state
        .browser
        .groups(session, state.selected_act(), is_shown)
        .ok()
}

fn warp_groups(state: &AppState) -> Option<Vec<Group>> {
    let session = state.service.session()?;
    let entries = session.list_warps(session.current_area_id().ok()?).ok()?;
    let group = |title: &str, kind| Group {
        title: title.into(),
        rows: entries
            .iter()
            .filter(|e| e.id.kind == kind)
            .map(|e| Row {
                item: ItemRef::Warp(e.id),
                name: session.warp_name(&e.warp),
                area: None,
                absent: false,
            })
            .collect(),
    };
    Some(vec![
        group("Warps", WarpKind::Normal),
        group("Painting Warps", WarpKind::Painting),
        group("Instant Warps", WarpKind::Instant),
    ])
}

fn focus_id() -> egui::Id {
    egui::Id::unique("object_list")
}

pub fn has_focus(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(focus_id()))
}

fn keep_arrows(ui: &egui::Ui) {
    ui.interact(
        ui.available_rect_before_wrap(),
        focus_id(),
        egui::Sense::focusable_noninteractive(),
    );
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            focus_id(),
            egui::EventFilter {
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let browsing = state.layout.sidebar_tab == SidebarTab::Objects && state.browser.open;
    let (groups, empty) = match state.layout.sidebar_tab {
        SidebarTab::Objects if browsing && !state.browser.filter.is_empty() => {
            (object_groups(state), "No matches")
        }
        SidebarTab::Objects => (object_groups(state), "No objects"),
        SidebarTab::Warps => (warp_groups(state), "No warps"),
    };
    let Some(groups) = groups.filter(|g| g.iter().any(|g| !g.rows.is_empty())) else {
        placeholder(ui, empty);
        return;
    };
    let on_objects = state.layout.sidebar_tab == SidebarTab::Objects;
    if on_objects {
        keep_arrows(ui);
    }
    let steps = on_objects && (has_focus(ui.ctx()) || state.viewport.steps_objects());
    let extend = ui.input(|i| i.modifiers.command);
    let reveal = std::mem::take(&mut state.reveal_selection);
    let mut stepped = Vec::new();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            for group in groups {
                let revealed =
                    reveal && group.rows.iter().any(|r| state.selection.contains(r.item));
                let items: Vec<ItemRef> = group.rows.iter().map(|r| r.item).collect();
                let shown =
                    egui::CollapsingHeader::new(format!("{} ({})", group.title, group.rows.len()))
                        .id_salt(&group.title)
                        .default_open(true)
                        .open(revealed.then_some(true))
                        .show(ui, |ui| {
                            show_rows(ui, state, group.rows, extend, reveal);
                        });
                if shown.body_returned.is_some() {
                    stepped.extend(items);
                }
            }
        });
    if steps {
        let (up, down) = ui.input(|i| {
            let presses = |key| i.num_presses(key);
            (presses(egui::Key::ArrowUp), presses(egui::Key::ArrowDown))
        });
        if up != down
            && let Some(item) = step(&stepped, state.selection.primary(), down > up)
        {
            state.pick(item, false);
            state.reveal_selection = true;
            ui.ctx().request_repaint();
        }
    }
}

fn show_rows(ui: &mut egui::Ui, state: &mut AppState, rows: Vec<Row>, extend: bool, reveal: bool) {
    let spacing = ui.spacing();
    let text = ui.text_style_height(&egui::TextStyle::Button);
    let height = (text + 2.0 * spacing.button_padding.y).max(spacing.interact_size.y);
    let step = height + spacing.item_spacing.y;
    let total = (rows.len() as f32 * step - spacing.item_spacing.y).max(0.0);
    let (_, area) = ui.allocate_space(egui::vec2(ui.available_width(), total));
    let clip = ui.clip_rect();
    for (index, row) in rows.into_iter().enumerate() {
        let top = area.top() + index as f32 * step;
        let rect = egui::Rect::from_x_y_ranges(area.x_range(), top..=top + height);
        if reveal && state.selection.contains(row.item) {
            ui.scroll_to_rect(rect, Some(egui::Align::Center));
        }
        if clip.y_range().intersects(rect.y_range()) {
            let builder = egui::UiBuilder::new().id_salt(row.item).max_rect(rect);
            show_row(&mut ui.new_child(builder), state, row, height, extend);
        } else {
            ui.skip_ahead_auto_ids(1);
        }
    }
}

fn show_row(ui: &mut egui::Ui, state: &mut AppState, row: Row, height: f32, extend: bool) {
    let selected = state.selection.contains(row.item);
    let mut name = egui::RichText::new(row.name);
    if row.absent {
        name = name.weak();
    }
    let mut button = egui::Button::selectable(selected, name)
        .truncate()
        .min_size(egui::vec2(0.0, height));
    if let Some(area) = row.area {
        let width = ui.available_width();
        button = button
            .min_size(egui::vec2(width, height))
            .right_text(egui::RichText::new(format!("Area {area}")).weak());
    }
    if ui.add(button).clicked() {
        state.pick(row.item, extend);
        if matches!(row.item, ItemRef::Object(_)) {
            ui.memory_mut(|m| m.request_focus(focus_id()));
        }
    }
}
