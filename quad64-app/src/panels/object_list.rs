use crate::layout::SidebarTab;
use crate::panels::placeholder;
use crate::selection::ItemRef;
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{ObjectKind, WarpKind};

struct Group {
    title: &'static str,
    items: Vec<(ItemRef, String)>,
}

fn object_groups(state: &AppState) -> Option<Vec<Group>> {
    let session = state.service.session()?;
    let level = session.level().ok()?;
    let entries = session.list_objects(level.current_area_id()).ok()?;
    let group = |title, kind| Group {
        title,
        items: entries
            .iter()
            .filter(|e| e.id.kind == kind)
            .filter_map(|e| {
                let name = session.object_name(e.object.data()).ok()?;
                Some((ItemRef::Object(e.id), name))
            })
            .collect(),
    };
    Some(vec![
        group("3D Objects", ObjectKind::Regular),
        group("Macro 3D Objects", ObjectKind::Macro),
        group("Special 3D Objects", ObjectKind::Special),
    ])
}

fn warp_groups(state: &AppState) -> Option<Vec<Group>> {
    let session = state.service.session()?;
    let entries = session.list_warps(session.current_area_id().ok()?).ok()?;
    let group = |title, kind| Group {
        title,
        items: entries
            .iter()
            .filter(|e| e.id.kind == kind)
            .map(|e| (ItemRef::Warp(e.id), session.warp_name(&e.warp)))
            .collect(),
    };
    Some(vec![
        group("Warps", WarpKind::Normal),
        group("Painting Warps", WarpKind::Painting),
        group("Instant Warps", WarpKind::Instant),
    ])
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let (groups, empty) = match state.layout.sidebar_tab {
        SidebarTab::Objects => (object_groups(state), "No objects"),
        SidebarTab::Warps => (warp_groups(state), "No warps"),
    };
    let Some(groups) = groups.filter(|g| g.iter().any(|g| !g.items.is_empty())) else {
        placeholder(ui, empty);
        return;
    };
    let extend = ui.input(|i| i.modifiers.command);
    let reveal = std::mem::take(&mut state.reveal_selection);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            for group in groups {
                egui::CollapsingHeader::new(format!("{} ({})", group.title, group.items.len()))
                    .id_salt(group.title)
                    .default_open(true)
                    .open(
                        (reveal
                            && group
                                .items
                                .iter()
                                .any(|(i, _)| state.selection.contains(*i)))
                        .then_some(true),
                    )
                    .show(ui, |ui| {
                        for (item, name) in group.items {
                            let selected = state.selection.contains(item);
                            let row = ui
                                .push_id(item, |ui| {
                                    ui.add(egui::Button::selectable(selected, name).truncate())
                                })
                                .inner;
                            if row.clicked() {
                                state.selection.click(item, extend);
                            }
                            if reveal && selected {
                                row.scroll_to_me(Some(egui::Align::Center));
                            }
                        }
                    });
            }
        });
}
