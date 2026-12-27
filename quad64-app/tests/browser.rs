mod common;
#[allow(dead_code)]
#[path = "../../quad64-sm64/tests/support/golden.rs"]
mod golden;

use common::{Harness, fixture};
use eframe::egui::{self, Key};
use golden::{id, records, text};
use quad64_app::viewer::CameraMode;
use quad64_app::{GroupBy, ItemRef, MenuAction, SidebarTab, SortBy};
use quad64_sm64::ObjectKind;
use std::collections::BTreeMap;

const THI: u16 = 0x0D;

type ObjectKey = (u8, &'static str, usize);

struct Expected {
    area: u8,
    kind: &'static str,
    index: usize,
    name: &'static str,
    acts: Option<u8>,
}

fn expected(level: u16) -> Vec<Expected> {
    let prefix = format!("{level:02X}:");
    records("objects")
        .iter()
        .filter(|r| id(r).starts_with(&prefix))
        .map(|r| {
            let parts: Vec<&str> = id(r).split(':').collect();
            Expected {
                area: u8::from_str_radix(parts[1], 16).unwrap(),
                kind: parts[2],
                index: parts[3].parse().unwrap(),
                name: text(r, "name"),
                acts: r["acts"]
                    .as_str()
                    .map(|a| u8::from_str_radix(a, 16).unwrap()),
            }
        })
        .collect()
}

fn key(item: ItemRef) -> ObjectKey {
    let ItemRef::Object(id) = item else { panic!() };
    let kind = match id.kind {
        ObjectKind::Regular => "regular",
        ObjectKind::Macro => "macro",
        ObjectKind::Special => "special",
    };
    (id.area_id, kind, id.index)
}

fn click_search(h: &mut Harness) {
    let warps = h.position("Warps");
    h.click_at(egui::pos2(252.0, warps.y));
}

fn loaded(level: u16) -> Option<Harness> {
    let rom = fixture()?;
    let mut h = Harness::new();
    assert!(h.state.open_rom(rom));
    h.state.apply(MenuAction::LoadLevel(level));
    Some(h)
}

fn selected(h: &Harness) -> ObjectKey {
    assert_eq!(h.state.selection.len(), 1);
    key(h.state.selection.primary().unwrap())
}

fn listed(h: &Harness) -> Vec<(String, Vec<ObjectKey>)> {
    let session = h.state.service.session().unwrap();
    h.state
        .browser
        .groups(session, None, |_| true)
        .unwrap()
        .into_iter()
        .map(|g| (g.title, g.rows.iter().map(|r| key(r.item)).collect()))
        .collect()
}

#[test]
fn the_filter_finds_objects_in_every_area() {
    let Some(mut h) = loaded(THI) else { return };
    let filter_hint = "Filter all areas";
    assert!(!h.shows(filter_hint));
    click_search(&mut h);
    assert!(h.shows(filter_hint));
    h.click(filter_hint);
    h.type_text("GOOMBA");
    let want: Vec<_> = expected(THI)
        .into_iter()
        .filter(|e| e.name.contains("Goomba"))
        .map(|e| (e.area, e.kind, e.index))
        .collect();
    let mut found: Vec<_> = listed(&h).into_iter().flat_map(|(_, rows)| rows).collect();
    found.sort();
    let mut sorted = want.clone();
    sorted.sort();
    assert!(want.iter().any(|w| w.0 != want[0].0));
    assert_eq!(found, sorted);
    assert_eq!(h.state.service.current_area_id(), Some(1));

    let visible = h.visible();
    let other = visible.iter().rfind(|(t, _)| t == "Area 2").unwrap().1;
    h.click_at(other);
    assert_eq!(h.state.service.current_area_id(), Some(2));
    assert_eq!(selected(&h).0, 2);
    let picked = selected(&h);

    click_search(&mut h);
    assert!(!h.shows(filter_hint));
    assert_eq!(selected(&h), picked);
    let plain: usize = listed(&h).iter().map(|(_, rows)| rows.len()).sum();
    assert_eq!(plain, expected(THI).iter().filter(|e| e.area == 2).count());

    click_search(&mut h);
    h.state.browser.filter = "no such object".into();
    assert!(h.shows("No matches"));
    h.state.layout.sidebar_tab = SidebarTab::Warps;
    assert!(!h.shows(filter_hint));
}

#[test]
fn objects_are_grouped_by_acts_and_sorted_by_name() {
    let Some(mut h) = loaded(0x09) else { return };
    h.state.browser.open = true;
    h.state.browser.group_by = GroupBy::Acts;
    h.state.browser.sort_by = SortBy::Name;
    let mut want: BTreeMap<String, Vec<(String, ObjectKey)>> = BTreeMap::new();
    for e in expected(0x09) {
        let title = match e.acts {
            None | Some(0x1F | 0x3F) => "All acts".to_string(),
            Some(0) => "Never appears".to_string(),
            Some(mask) => {
                let acts: Vec<_> = (1..=6).filter(|a| mask >> (a - 1) & 1 == 1).collect();
                let names: Vec<_> = acts.iter().map(u8::to_string).collect();
                let word = if acts.len() == 1 { "Act" } else { "Acts" };
                format!("{word} {}", names.join(", "))
            }
        };
        let row = (e.name.to_lowercase(), (e.area, e.kind, e.index));
        want.entry(title).or_default().push(row);
    }
    let groups = listed(&h);
    assert_eq!(groups[0].0, "All acts");
    assert!(groups.len() > 2);
    assert_eq!(groups.len(), want.len());
    for (title, rows) in groups {
        let mut expected = want.remove(&title).unwrap();
        expected.sort_by(|a, b| a.0.cmp(&b.0));
        let expected: Vec<_> = expected.into_iter().map(|(_, key)| key).collect();
        assert_eq!(rows, expected, "{title}");
    }
    let before = h.state.service.session().unwrap().data().to_vec();
    h.visible();
    assert!(!h.state.service.is_dirty());
    assert_eq!(h.state.service.session().unwrap().data(), before);
}

#[test]
fn arrows_step_through_the_list_only_while_it_has_focus() {
    let Some(mut h) = loaded(THI) else { return };
    click_search(&mut h);
    h.state.browser.filter = "goomba".into();
    let order: Vec<_> = listed(&h).into_iter().flat_map(|(_, rows)| rows).collect();
    h.key(Key::ArrowDown);
    assert!(h.state.selection.is_empty());

    let row = h
        .visible()
        .iter()
        .find(|(t, _)| t.contains("Goomba") && !t.contains('('))
        .unwrap()
        .1;
    h.click_at(row);
    h.visible();
    assert_eq!(selected(&h), order[0]);
    h.state.viewport.camera.set_mode(CameraMode::Orbit, None);
    let mut camera = h.state.viewport.camera.position();
    for want in &order[1..] {
        h.key(Key::ArrowDown);
        h.visible();
        assert_eq!(selected(&h), *want);
        assert_eq!(h.state.service.current_area_id(), Some(want.0));
        assert_ne!(h.state.viewport.camera.position(), camera);
        camera = h.state.viewport.camera.position();
    }
    h.key(Key::ArrowDown);
    assert_eq!(selected(&h), *order.last().unwrap());
    h.key(Key::ArrowUp);
    assert_eq!(selected(&h), order[order.len() - 2]);

    for _ in 0..order.len() {
        h.key(Key::ArrowUp);
    }
    assert_eq!(selected(&h), order[0]);
    let titles: Vec<String> = listed(&h)
        .iter()
        .map(|(title, rows)| format!("{title} ({})", rows.len()))
        .collect();
    assert!(titles.len() > 1, "{titles:?}");
    h.click(&titles[0]);
    for _ in 0..30 {
        h.frame(Vec::new());
    }
    let first = listed(&h)[0].1.len();
    let row = h.position(&titles[1]) + egui::vec2(0.0, 23.0);
    h.click_at(row);
    h.visible();
    h.key(Key::ArrowUp);
    assert_eq!(selected(&h), order[first]);
}

#[test]
fn the_view_still_flies_with_the_keyboard() {
    let Some(mut h) = loaded(0x09) else { return };
    click_search(&mut h);
    h.click("Tilting Bridge");
    let picked = selected(&h);
    h.visible();
    let center = h.state.viewport.rect.center();
    h.frame(vec![egui::Event::PointerMoved(center)]);
    let start = h.state.viewport.camera.position();
    h.hold(Key::W, 5);
    let moved = h.state.viewport.camera.position();
    assert_ne!(moved, start);
    h.hold(Key::ArrowDown, 3);
    assert_ne!(selected(&h), picked);
    assert_eq!(h.state.viewport.camera.position(), moved);

    let picked = selected(&h);
    h.drag(center, egui::vec2(20.0, 0.0));
    let start = h.state.viewport.camera.position();
    h.hold(Key::ArrowDown, 5);
    assert_ne!(h.state.viewport.camera.position(), start);
    assert_eq!(selected(&h), picked);
}

#[test]
fn the_selected_act_grays_out_objects_and_drives_the_wall_search() {
    let Some(mut h) = loaded(0x09) else { return };
    let absent = |h: &Harness| -> usize {
        let session = h.state.service.session().unwrap();
        let act = h.state.selected_act();
        let groups = h.state.browser.groups(session, act, |_| true).unwrap();
        groups
            .iter()
            .flat_map(|g| &g.rows)
            .filter(|r| r.absent)
            .count()
    };
    click_search(&mut h);
    assert!(h.shows("Any act"));
    assert_eq!(absent(&h), 0);
    let total: usize = listed(&h).iter().map(|(_, rows)| rows.len()).sum();
    for act in 1..=6u8 {
        let current = h.state.browser.act;
        h.click(&current.map_or("Any act".into(), |a| format!("Act {a}")));
        h.click(&format!("Act {act}"));
        assert_eq!(h.state.selected_act(), Some(act));
        let counts = &golden::record("objects_in_acts", "09:01")["acts"];
        let want = counts[usize::from(act) - 1].as_u64().unwrap() as usize;
        assert_eq!(total - absent(&h), want, "act {act}");
        assert_eq!(h.state.service.game_act(h.state.browser.act), act);
    }

    click_search(&mut h);
    assert!(h.shows("Act 6"));
    assert_eq!(h.state.selected_act(), Some(6));

    let king = |h: &Harness| {
        let session = h.state.service.session().unwrap();
        let objects = session.list_objects(1).unwrap();
        let named = |o: &quad64_sm64::ObjectEntry| {
            session.object_name(o.object.data()).unwrap() == "King Bob-omb"
        };
        objects.into_iter().find(named).unwrap()
    };
    let before = absent(&h);
    let mut entry = king(&h);
    entry.object.data_mut().set_act_mask(0x20);
    let session = h.state.service.session_mut().unwrap();
    session.edit_object(entry.id, entry.object).unwrap();
    assert_eq!(absent(&h), before - 1);

    h.state.apply(MenuAction::LoadLevel(0x10));
    assert_eq!(h.state.selected_act(), None);
    assert!(!h.shows("Act 6"));
    assert_eq!(absent(&h), 0);
    assert_eq!(h.state.service.game_act(h.state.browser.act), 0);
    h.state.apply(MenuAction::LoadLevel(0x1E));
    assert_eq!(h.state.service.game_act(h.state.browser.act), 1);
}

#[test]
fn objects_are_grouped_by_category() {
    let Some(mut h) = loaded(0x09) else { return };
    click_search(&mut h);
    h.click("Kind");
    h.click("Category");
    assert!(h.visible().iter().any(|(t, _)| t.starts_with("Coins (")));
    let mut want: BTreeMap<&str, usize> = BTreeMap::new();
    for object in records("objects") {
        if id(object).starts_with("09:") {
            let known = golden::record("object_categories", text(object, "behavior"));
            *want.entry(text(known, "category")).or_default() += 1;
        }
    }
    let groups = listed(&h);
    assert_eq!(groups[0].0, "Coins");
    let got: BTreeMap<&str, usize> = groups.iter().map(|(t, r)| (t.as_str(), r.len())).collect();
    assert_eq!(got, want);
}

#[test]
fn the_arrows_step_through_the_plain_list_while_the_camera_orbits() {
    let Some(mut h) = loaded(0x09) else { return };
    let order: Vec<ObjectKey> = listed(&h).into_iter().flat_map(|(_, rows)| rows).collect();
    let title = h
        .visible()
        .into_iter()
        .find(|(t, _)| t.starts_with("3D Objects ("))
        .unwrap()
        .1;
    let row = title + egui::vec2(0.0, 23.0);
    h.click_at(row);
    let mut at = order.iter().position(|k| *k == selected(&h)).unwrap();
    h.key(Key::ArrowDown);
    at += 1;
    assert_eq!(selected(&h), order[at]);

    h.state.viewport.camera.set_mode(CameraMode::Orbit, None);
    h.visible();
    let from = h.state.viewport.rect.left_top() + egui::vec2(30.0, 30.0);
    h.frame(vec![egui::Event::PointerMoved(from)]);
    h.button(from, true);
    let offset = |h: &Harness| {
        let camera = &h.state.viewport.camera;
        camera.position() - camera.look_at()
    };
    for i in 1..=6u8 {
        let before = offset(&h);
        let step = egui::vec2(12.0 * f32::from(i), 0.0);
        h.frame(vec![egui::Event::PointerMoved(from + step)]);
        h.frame(Vec::new());
        let turned = offset(&h);
        assert!(before.distance(turned) > 1.0, "{before} {turned}");
        h.key(Key::ArrowDown);
        h.visible();
        at += 1;
        assert_eq!(selected(&h), order[at]);
        assert!(offset(&h).distance(turned) < 0.5);
    }
    h.button(from + egui::vec2(72.0, 0.0), false);
    let turned = offset(&h);
    h.key(Key::ArrowUp);
    h.visible();
    assert_eq!(selected(&h), order[at - 1]);
    assert!(offset(&h).distance(turned) < 0.5);

    h.state.viewport.drag = Some(quad64_app::viewer::view::Drag::Look);
    h.state.viewport.camera.set_mode(CameraMode::Fly, None);
    h.visible();
    let (picked, position) = (selected(&h), h.state.viewport.camera.position());
    h.hold(Key::ArrowDown, 3);
    assert_eq!(selected(&h), picked);
    assert_ne!(h.state.viewport.camera.position(), position);
}

#[test]
fn the_arrows_do_not_change_the_selection_while_a_gizmo_is_dragged() {
    use quad64_app::viewer::gizmo::GizmoMode;
    use quad64_app::viewer::view::Drag;
    let Some(mut h) = loaded(0x09) else { return };
    let item = listed(&h)[0].1[1];
    let id = quad64_sm64::ObjectRef {
        area_id: item.0,
        kind: ObjectKind::Regular,
        index: item.2,
    };
    h.state.select_item(ItemRef::Object(id), false);
    h.state.viewport.camera.set_mode(CameraMode::Orbit, None);
    let gizmo = Drag::Gizmo {
        axis: 0,
        mode: GizmoMode::Move,
        press: Default::default(),
        last: Default::default(),
        total: 0.0,
        start: Vec::new(),
    };
    for (drag, steps) in [(Some(gizmo), false), (None, true)] {
        h.state.viewport.takes_keys = true;
        h.state.viewport.drag = drag;
        assert_eq!(h.state.viewport.steps_objects(), steps);
        assert!(!h.state.viewport.steps_objects());
    }
}

#[test]
fn rows_out_of_sight_are_revealed_and_clicked() {
    let Some(mut h) = loaded(THI) else { return };
    h.size.y = 800.0;
    let session = h.state.service.session().unwrap();
    let groups = h.state.browser.groups(session, None, |_| true).unwrap();
    let items: Vec<ItemRef> = groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.item)
        .collect();
    let title = format!("{} ({})", groups[0].title, groups[0].rows.len());
    let last = groups.iter().flat_map(|g| &g.rows).next_back().unwrap();
    let (last, name) = (last.item, last.name.clone());
    let row = |h: &mut Harness| {
        let list = egui::Rect::from_min_max(egui::pos2(0.0, 110.0), egui::pos2(280.0, 350.0));
        let mut texts = h.visible().into_iter();
        texts
            .rfind(|(t, at)| *t == name && list.contains(*at))
            .map(|(_, at)| at)
    };

    let first = h.position(&title) + egui::vec2(0.0, 24.0);
    h.click_at(first);
    assert_eq!(h.state.selection.primary(), Some(items[0]));
    assert_eq!(row(&mut h), None);
    for _ in 1..items.len() {
        h.key(Key::ArrowDown);
    }
    for _ in 0..60 {
        h.frame(Vec::new());
    }
    assert_eq!(h.state.selection.primary(), Some(last));
    assert!(!h.shows(&title));
    let at = row(&mut h).unwrap();
    h.key(Key::ArrowUp);
    assert_ne!(h.state.selection.primary(), Some(last));
    h.click_at(at);
    assert_eq!(h.state.selection.primary(), Some(last));
}

#[test]
fn objects_that_never_appear_are_hidden_from_the_list() {
    let Some(mut h) = loaded(0x09) else { return };
    let session = h.state.service.session_mut().unwrap();
    let mut objects = session.list_objects(1).unwrap();
    objects.retain(|e| e.id.kind == ObjectKind::Regular);
    let count = objects.len();
    let mut entry = objects.swap_remove(0);
    entry.object.data_mut().set_act_mask(0);
    let name = session.object_name(entry.object.data()).unwrap();
    session.edit_object(entry.id, entry.object).unwrap();
    let title = |count: usize| format!("3D Objects ({count})");
    assert!(h.shows(&title(count)));

    h.state.settings.hide_objects_without_acts = true;
    assert!(h.shows(&title(count - 1)));
    h.state.select_item(ItemRef::Object(entry.id), false);
    assert!(h.shows(&title(count)));
    h.state.selection.clear();
    assert!(h.shows(&title(count - 1)));

    h.state.browser.open = true;
    h.state.browser.group_by = GroupBy::Acts;
    h.state.browser.filter = name;
    assert!(!h.shows("Never appears (1)"));
    h.state.settings.hide_objects_without_acts = false;
    assert!(h.shows("Never appears (1)"));
}
