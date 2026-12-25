use crate::selection::ItemRef;
use crate::service::RomService;
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{ACT_COUNT, CoinReport, ObjectRef};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CoinCounter {
    pub open: bool,
    pub area: Option<u8>,
    pub act: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoinGroup {
    pub name: String,
    pub value: Option<u32>,
    pub objects: Vec<(ObjectRef, Option<u32>)>,
}

pub fn act_columns(service: &RomService) -> Vec<u8> {
    if service.has_acts() {
        (1..=ACT_COUNT).collect()
    } else {
        vec![service.game_act(None)]
    }
}

pub fn coin_groups(
    service: &RomService,
    report: &CoinReport,
    area: Option<u8>,
    act: u8,
) -> Vec<CoinGroup> {
    let Some(session) = service.session() else {
        return Vec::new();
    };
    let mut groups: BTreeMap<(bool, String), CoinGroup> = BTreeMap::new();
    for source in report.sources(area, act).filter(|s| s.value != Some(0)) {
        let name = session
            .object(source.object)
            .and_then(|o| session.object_name(o.data()))
            .unwrap_or_default();
        let group = groups
            .entry((source.value.is_none(), name.clone()))
            .or_insert_with(|| CoinGroup {
                name,
                value: source.value.map(|_| 0),
                objects: Vec::new(),
            });
        group.value = group.value.zip(source.value).map(|(a, b)| a + b);
        group.objects.push((source.object, source.value));
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.value));
    groups
}

pub fn show(ctx: &egui::Context, state: &mut AppState) {
    if !state.coins.open {
        return;
    }
    let report = state.service.session().and_then(|s| s.coin_report().ok());
    let Some(report) = report else {
        state.coins.open = false;
        return;
    };
    let acts = act_columns(&state.service);
    let act = state
        .coins
        .act
        .filter(|a| acts.contains(a))
        .unwrap_or_else(|| state.service.game_act(state.browser.act));
    let area = state.coins.area.filter(|a| report.areas.contains(a));
    let mut open = true;
    let mut chosen = (area, act);
    let mut picked = None;
    egui::Window::new("Coin Counter")
        .open(&mut open)
        .collapsible(false)
        .default_pos([300.0, 80.0])
        .default_width(340.0)
        .show(ctx, |ui| {
            totals(ui, &report, &acts, state.service.has_acts(), &mut chosen);
            ui.weak(
                "The most coins the objects can give in the retail game, \
                 whether or not Mario can reach them",
            );
            ui.separator();
            let groups = coin_groups(&state.service, &report, area, act);
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if groups.is_empty() {
                        ui.weak("No coins");
                    }
                    let (counted, others): (Vec<_>, Vec<_>) =
                        groups.iter().partition(|g| g.value.is_some());
                    let divided = !counted.is_empty();
                    for group in counted {
                        picked = show_group(ui, state, group).or(picked);
                    }
                    if !others.is_empty() {
                        if divided {
                            ui.separator();
                        }
                        ui.strong("Not counted").on_hover_text(
                            "Behaviors the retail game does not have, which may give coins",
                        );
                    }
                    for group in others {
                        picked = show_group(ui, state, group).or(picked);
                    }
                });
        });
    if chosen != (area, act) {
        (state.coins.area, state.coins.act) = (chosen.0, Some(chosen.1));
    }
    state.coins.open = open;
    if let Some((object, extend)) = picked {
        state.pick(ItemRef::Object(object), extend);
        state.reveal_selection = true;
    }
}

fn totals(
    ui: &mut egui::Ui,
    report: &CoinReport,
    acts: &[u8],
    has_acts: bool,
    chosen: &mut (Option<u8>, u8),
) {
    let shown = *chosen;
    egui::Grid::new("coin_totals").striped(true).show(ui, |ui| {
        ui.label("");
        for act in acts {
            ui.strong(if has_acts {
                format!("Act {act}")
            } else {
                "Coins".into()
            });
        }
        ui.end_row();
        let several = report.areas.len() > 1;
        let areas = report.areas.iter().filter(|_| several).copied().map(Some);
        for area in areas.chain([None]) {
            match area {
                Some(area) => ui.label(format!("Area {area}")),
                None => ui.strong("Total"),
            };
            for &act in acts {
                let total = report.total(area, act);
                let text = match total.not_counted {
                    0 => total.value.to_string(),
                    n => format!("{} + {n}?", total.value),
                };
                let cell = ui.selectable_label(shown == (area, act), text);
                let cell = if total.not_counted > 0 {
                    cell.on_hover_text(format!("{} objects are not counted", total.not_counted))
                } else {
                    cell
                };
                if cell.clicked() {
                    *chosen = (area, act);
                }
            }
            ui.end_row();
        }
    });
}

fn show_group(ui: &mut egui::Ui, state: &AppState, group: &CoinGroup) -> Option<(ObjectRef, bool)> {
    let mut picked = None;
    let count = group.objects.len();
    let title = match group.value {
        Some(value) => format!("{value}  {} ({count})", group.name),
        None => format!("{} ({count})", group.name),
    };
    egui::CollapsingHeader::new(title)
        .id_salt((&group.name, group.value.is_some()))
        .show(ui, |ui| {
            for &(object, value) in &group.objects {
                let selected = state.selection.contains(ItemRef::Object(object));
                let mut row = egui::Button::selectable(selected, object.to_string())
                    .min_size(egui::vec2(ui.available_width(), 0.0));
                if let Some(value) = value {
                    row = row.right_text(value.to_string());
                }
                if ui.add(row).clicked() {
                    picked = Some((object, ui.input(|i| i.modifiers.command)));
                }
            }
        });
    picked
}
