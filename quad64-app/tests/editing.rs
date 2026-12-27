mod common;

use common::{Harness, fixture, temp_dir};
use eframe::egui;
use quad64_app::layout::SIDEBAR_DEFAULT_WIDTH;
use quad64_app::panels::top_bar::UNSAVED_LABEL;
use quad64_app::{
    FileDialog, FileRequest, ItemRef, MenuAction, NumberFormat, SAVE_FORMATS, SidebarTab,
    ThemeChoice,
};
use quad64_sm64::{
    LevelObject, LevelWarp, ObjectKind, ObjectRef, RomFormat, RomSession, WarpKind, WarpRef,
};

const BOB: u16 = 0x09;

fn regular(index: usize) -> ObjectRef {
    ObjectRef {
        area_id: 1,
        kind: ObjectKind::Regular,
        index,
    }
}

fn loaded() -> Option<Harness> {
    let rom = fixture()?;
    let mut h = Harness::new();
    assert!(h.state.open_rom(rom));
    h.state.apply(MenuAction::LoadLevel(BOB));
    Some(h)
}

fn object(h: &Harness, id: ObjectRef) -> LevelObject {
    h.state.object(id).unwrap()
}

fn rom_bytes(h: &Harness) -> Vec<u8> {
    h.state.service.session().unwrap().data().to_vec()
}

#[test]
fn parameters_show_what_they_mean() {
    let Some(mut h) = loaded() else { return };
    h.state.select_item(ItemRef::Object(regular(1)), false);
    let place = |h: &mut Harness, behavior, model_id, params| {
        let mut changed = object(h, regular(1));
        changed.data_mut().behavior = behavior;
        changed.data_mut().model_id = model_id;
        changed.data_mut().behavior_params = params;
        let session = h.state.service.session_mut().unwrap();
        session.edit_object(regular(1), changed).unwrap();
    };
    place(&mut h, 0x1300_08EC, 0, [0; 4]);
    for text in [
        "Interpretation",
        "Shape",
        "Horizontal line",
        "Collected",
        "None collected",
        "B.Param 2",
        "B.Param 4",
    ] {
        assert!(h.shows(text), "{text}");
    }
    assert!(h.position("Interpretation").y > h.position("All Acts").y);
    let params = |h: &Harness| object(h, regular(1)).data().behavior_params;
    h.enter("B.Param 2", "19");
    assert!(h.shows("Vertical ring"));
    assert_eq!(params(&h), [0, 19, 0, 0]);
    h.click("Vertical ring");
    h.click("Arrow");
    assert_eq!(params(&h), [0, 20, 0, 0]);
    let toggle_flying = |h: &mut Harness| {
        let at = egui::pos2(h.right_of("Collected").x, h.position("Flying").y);
        h.click_at(at);
    };
    toggle_flying(&mut h);
    assert_eq!(params(&h), [0, 4, 0, 0]);
    h.enter("Collected", "3");
    assert_eq!(params(&h), [0, 4, 3, 0]);
    assert!(h.shows("Coins 1, 2 collected"));

    let mut other = object(&h, regular(2));
    other.data_mut().behavior = 0x1300_08EC;
    other.data_mut().behavior_params = [0, 0x11, 0, 0];
    let third = object(&h, regular(3));
    let session = h.state.service.session_mut().unwrap();
    session.edit_object(regular(2), other).unwrap();
    for index in [1, 2, 3] {
        h.state
            .select_item(ItemRef::Object(regular(index)), index != 1);
    }
    let both = |h: &Harness| [1, 2].map(|i| object(h, regular(i)).data().behavior_params);
    h.click("Arrow");
    h.click("Horizontal ring");
    assert_eq!(both(&h), [[0, 0x02, 3, 0], [0, 0x12, 0, 0]]);
    toggle_flying(&mut h);
    assert_eq!(both(&h), [[0, 0x12, 3, 0], [0, 0x12, 0, 0]]);
    assert_eq!(object(&h, regular(3)), third);
    h.state.select_item(ItemRef::Object(regular(1)), false);

    place(&mut h, 0x1300_2250, 0x89, [0, 5, 0, 0]);
    assert!(h.shows("Content") && h.shows("3 coins"));

    h.state.apply(MenuAction::LoadLevel(0x06));
    let door = ObjectRef {
        area_id: 1,
        kind: ObjectKind::Special,
        index: 8,
    };
    h.state.select_item(ItemRef::Object(door), false);
    assert!(h.shows("Needs 3 stars"));
    assert!(!h.shows("B.Param 1"));
}

#[test]
fn objects_are_listed_by_name_and_edited_in_the_property_panel() {
    let Some(mut h) = loaded() else { return };
    let original = rom_bytes(&h);
    assert!(h.shows("Nothing selected"));
    assert!(!h.shows(UNSAVED_LABEL));
    h.click("Tilting Bridge");
    assert_eq!(h.state.selection.items(), [ItemRef::Object(regular(1))]);
    let before = object(&h, regular(1));
    let address = before.address().unwrap() as usize;
    assert!(h.shows(&format!("0x{address:X}")));
    for label in ["Info", "Model ID", "RX", "B.Param 4", "All Acts"] {
        assert!(h.shows(label), "{label}");
    }

    h.enter("X", "-1234");
    h.enter("RY", "$2D");
    let after = object(&h, regular(1));
    assert_eq!(after.data().position[0], -1234);
    assert_eq!(after.data().rotation[1], 45);
    assert_eq!(after.data().position[1..], before.data().position[1..]);
    assert!(h.shows(UNSAVED_LABEL));
    assert!(h.state.window_title().starts_with('*'));

    let edited = rom_bytes(&h);
    let changed: Vec<usize> = (0..edited.len())
        .filter(|i| edited[*i] != original[*i])
        .collect();
    assert!(
        changed
            .iter()
            .all(|i| [4, 5, 12, 13].contains(&(i - address)))
    );
    assert_eq!(edited[address + 4..address + 6], (-1234i16).to_be_bytes());
    assert_eq!(edited[address + 12..address + 14], 45i16.to_be_bytes());

    h.enter("X", "99999");
    assert_eq!(object(&h, regular(1)).data().position[0], -1234);
    assert_eq!(h.state.error, None);
}

#[test]
fn json_is_exported_from_the_file_menu() {
    let Some(mut h) = loaded() else { return };
    h.click("Tilting Bridge");
    h.enter("X", "-1234");
    h.click("File");
    h.click("Export JSON...");
    assert!(h.shows("1 Bob-omb Battlefield (0x09)"));
    h.click("Warps");
    h.click("Export");
    assert_eq!(h.state.export, None);
    let FileDialog::Requested(FileRequest::ExportJson(options)) = h.state.file_dialog else {
        panic!()
    };
    assert!(options.objects && options.warps && !options.collision && !options.whole_rom);
    h.state.file_dialog = FileDialog::Closed;
    assert!(h.state.export_name(&options).ends_with("_09.json"));

    let dir = temp_dir("export");
    let path = dir.join("bob.json");
    assert!(h.state.export_json(&path, options));
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("\"09:01:regular\"").count(), 30);
    assert_eq!(text.matches(" -1234, ").count(), 1);
    assert!(text.contains("\"warps\": ["));
    assert!(h.state.service.is_dirty());

    let nowhere = dir.join("missing/bob.json");
    assert!(!h.state.export_json(&nowhere, options));
    assert!(h.state.error.is_some());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn combo_and_behavior_pickers_replace_the_object() {
    let Some(mut h) = loaded() else { return };
    h.click("Tilting Bridge");
    h.click("Object Combo...");
    assert!(h.shows("Select an object combo"));
    let filter = h.position("Filter");
    h.click_at(filter + egui::vec2(100.0, 0.0));
    h.type_text("yellow coin");
    h.click("Yellow Coin");
    h.click("Select");
    assert!(h.state.picker.is_none());
    let LevelObject::Regular(o) = object(&h, regular(1)) else {
        panic!()
    };
    let session = h.state.service.session().unwrap();
    assert_eq!(session.object_name(&o.data).unwrap(), "Yellow Coin");
    assert_eq!((o.data.behavior_params, o.data.act_mask()), ([0; 4], 0x1F));
    assert!(h.shows("All Acts"));
    assert!(!h.shows("Act 1"));

    h.click("Behavior...");
    assert!(h.shows("Select a behavior"));
    h.click("Cancel");
    assert_eq!(object(&h, regular(1)), LevelObject::Regular(o));
}

#[test]
fn acts_are_toggled_on_one_line() {
    let Some(mut h) = loaded() else { return };
    let mut hidden = object(&h, regular(1));
    hidden.data_mut().set_act_mask(0);
    let session = h.state.service.session_mut().unwrap();
    session.edit_object(regular(1), hidden).unwrap();
    h.state.select_item(ItemRef::Object(regular(1)), false);
    let mask = |h: &Harness| object(h, regular(1)).data().act_mask();

    let label = h.position("Acts 1-6");
    let mut found: Vec<(u8, f32)> = Vec::new();
    for step in 0..60 {
        let at = label + egui::vec2(step as f32 * 4.0, 0.0);
        if at.x > SIDEBAR_DEFAULT_WIDTH {
            break;
        }
        h.click_at(at);
        let toggled = mask(&h);
        if toggled != 0 {
            h.click_at(at);
            assert_eq!(mask(&h), 0);
            if found.last().is_none_or(|(bit, _)| *bit != toggled) {
                found.push((toggled, at.x));
            }
        }
    }
    let bits: Vec<u8> = found.iter().map(|(bit, _)| *bit).collect();
    assert_eq!(bits, [0x01, 0x02, 0x04, 0x08, 0x10, 0x20]);

    let all = egui::pos2(found[0].1, h.position("All Acts").y);
    h.click_at(all);
    assert_eq!(mask(&h), 0x1F);
    assert!(h.shows("Acts 1-6"));
    h.click_at(egui::pos2(found[2].1, label.y));
    assert_eq!(mask(&h), 0x1F);
    h.click_at(all);
    h.click_at(egui::pos2(found[2].1, label.y));
    assert_eq!(mask(&h), 0x1B);
}

#[test]
fn macro_and_special_objects_are_listed_but_read_only_in_the_vanilla_rom() {
    let Some(mut h) = loaded() else { return };
    let original = rom_bytes(&h);
    for kind in [ObjectKind::Macro, ObjectKind::Special] {
        let id = ObjectRef {
            area_id: 1,
            kind,
            index: 0,
        };
        h.state.select_item(ItemRef::Object(id), false);
        assert!(h.shows("Preset ID"));
        assert!(h.shows("N/A"));
        assert!(!h.shows("RX"));
        h.enter("X", "77");
        h.click("Preset...");
        assert!(h.state.picker.is_none());
    }
    assert_eq!(rom_bytes(&h), original);
    assert!(!h.state.service.is_dirty());
}

#[test]
fn ctrl_click_edits_the_shared_field_of_every_selected_object() {
    let Some(mut h) = loaded() else { return };
    h.click("Tilting Bridge");
    h.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    h.click("Star Cage Bars (Exploding)");
    h.modifiers = egui::Modifiers::NONE;
    assert!(h.shows("2 items selected"));
    let before = [0, 1].map(|i| *object(&h, regular(i)).data());
    h.enter("Y", "4321");
    for (i, old) in before.iter().enumerate() {
        let now = *object(&h, regular(i)).data();
        assert_eq!(now.position, [old.position[0], 4321, old.position[2]]);
    }
}

#[test]
fn warps_are_listed_and_edited() {
    let Some(mut h) = loaded() else { return };
    h.click("Warps");
    assert_eq!(h.state.layout.sidebar_tab, SidebarTab::Warps);
    let id = WarpRef {
        area_id: 1,
        kind: WarpKind::Normal,
        index: 0,
    };
    let warp = |h: &Harness| h.state.service.session().unwrap().warp(id).unwrap();
    let before = warp(&h);
    let name = |h: &Harness, warp: LevelWarp| h.state.service.session().unwrap().warp_name(&warp);
    let shown = name(&h, before);
    h.click(&shown);
    h.enter("To Area", "3");
    h.enter("To ID", "0x1F");
    let (LevelWarp::Normal(old), LevelWarp::Normal(new)) = (before, warp(&h)) else {
        panic!()
    };
    assert_eq!((new.to_area, new.to_warp_id), (3, 0x1F));
    assert_eq!((new.from_id, new.to_level), (old.from_id, old.to_level));
    let at = new.rom_address.unwrap() as usize;
    let raw = rom_bytes(&h);
    assert_eq!(raw[at + 2..at + 6], [new.from_id, new.to_level, 3, 0x1F]);
    let shown = name(&h, warp(&h));
    assert!(h.shows(&shown));

    for (level, kind) in [(0x06, WarpKind::Painting), (0x08, WarpKind::Instant)] {
        h.state.apply(MenuAction::LoadLevel(level));
        assert!(h.state.selection.is_empty());
        let session = h.state.service.session().unwrap();
        let found = session
            .level()
            .unwrap()
            .area_ids()
            .into_iter()
            .find_map(|a| {
                let entry = session.list_warps(a).unwrap();
                entry.into_iter().find(|w| w.id.kind == kind)
            });
        let entry = found.unwrap();
        h.state.apply(MenuAction::LoadArea(entry.id.area_id));
        h.state.select_item(ItemRef::Warp(entry.id), false);
        for _ in 0..60 {
            h.frame(Vec::new());
        }
        let shown = name(&h, entry.warp);
        assert!(h.shows(&shown));
        h.enter("To Area", "5");
        let session = h.state.service.session().unwrap();
        match session.warp(entry.id).unwrap() {
            LevelWarp::Painting(w) => assert_eq!(w.to_area, 5),
            LevelWarp::Instant(w) => assert_eq!(w.to_area, 5),
            LevelWarp::Normal(_) => panic!(),
        }
    }
}

#[test]
fn save_and_save_as_clear_the_dirty_indicator_and_round_trip() {
    let Some(rom) = fixture() else { return };
    let dir = temp_dir("save");
    let path = dir.join("hack.z64");
    std::fs::copy(&rom, &path).unwrap();
    let mut h = Harness::new();
    assert!(h.state.open_rom(&path));
    h.state.apply(MenuAction::LoadLevel(BOB));
    h.click("Tilting Bridge");
    h.enter("Z", "111");
    assert!(h.shows(UNSAVED_LABEL));
    h.click("File");
    h.click("Save ROM");
    assert!(!h.shows(UNSAVED_LABEL));
    assert_eq!(h.state.error, None);
    let expected = rom_bytes(&h);
    assert_eq!(std::fs::read(&path).unwrap(), expected);

    h.enter("Z", "222");
    h.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    h.key(egui::Key::S);
    h.modifiers = egui::Modifiers::NONE;
    assert!(!h.state.service.is_dirty());

    for save in SAVE_FORMATS {
        h.enter("Z", "333");
        h.state.apply(MenuAction::SaveRomAs);
        h.click(save.label);
        assert!(matches!(
            h.state.file_dialog,
            FileDialog::Requested(FileRequest::SaveRom(s)) if s == save
        ));
        h.state.file_dialog = FileDialog::Closed;
        let target = dir.join(format!("as-{:?}", save.format));
        quad64_app::file_dialog::finish(&mut h.state, FileRequest::SaveRom(save), target.clone());
        let target = target.with_extension(save.extension);
        assert!(!h.shows(UNSAVED_LABEL));
        let reopened = RomSession::open(&target).unwrap();
        assert_eq!(reopened.metadata().format, save.format);
        assert_eq!(reopened.data(), rom_bytes(&h));
        assert_eq!(h.state.rom_path(), Some(target.clone()));
        assert!(
            h.state
                .window_title()
                .starts_with(&*target.file_name().unwrap().to_string_lossy())
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unsaved_changes_are_guarded() {
    let Some(rom) = fixture() else { return };
    let dir = temp_dir("guard");
    let path = dir.join("hack.z64");
    std::fs::copy(&rom, &path).unwrap();
    let mut h = Harness::new();
    assert!(h.state.open_rom(&path));
    h.state.apply(MenuAction::LoadLevel(BOB));
    h.click("Tilting Bridge");
    h.enter("Z", "111");

    h.click("File");
    h.click("Load ROM");
    assert!(h.shows("Save ROM?"));
    assert!(matches!(h.state.file_dialog, FileDialog::Closed));
    h.click("Cancel");
    assert_eq!(h.state.unsaved, None);
    assert!(h.state.service.is_dirty());

    h.close_requested = true;
    h.frame(Vec::new());
    h.close_requested = false;
    assert_eq!(h.state.unsaved, Some(MenuAction::Quit));
    assert!(!h.state.quit_requested);
    h.click("Cancel");

    h.state.apply(MenuAction::OpenRom);
    h.click("Yes");
    assert!(!h.state.service.is_dirty());
    assert_eq!(std::fs::read(&path).unwrap(), rom_bytes(&h));
    assert!(matches!(
        h.state.file_dialog,
        FileDialog::Requested(FileRequest::OpenRom)
    ));
    h.state.file_dialog = FileDialog::Closed;

    h.enter("Z", "112");
    h.state.apply(MenuAction::OpenRom);
    assert!(h.state.service.is_loaded());
    std::fs::remove_dir_all(&dir).unwrap();
    h.click("Yes");
    assert!(
        h.state
            .error
            .as_ref()
            .unwrap()
            .starts_with("Failed to save")
    );
    assert!(h.shows("Error"));
    assert!(h.state.service.is_loaded() && h.state.service.is_dirty());
    h.click("OK");
    assert!(
        !h.state
            .save_rom_as(dir.join("missing/x.z64"), RomFormat::Z64)
    );
    assert!(h.state.service.is_dirty());
    h.click("OK");

    h.state.apply(MenuAction::Quit);
    h.click("No");
    assert!(h.state.quit_requested);
}

#[test]
fn enter_saves_the_settings() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::new();
    assert!(h.state.open_rom(&rom));
    h.state.apply(MenuAction::LoadLevel(BOB));
    h.click("Tilting Bridge");
    let open = |h: &mut Harness| {
        h.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
        h.key(egui::Key::T);
        h.modifiers = egui::Modifiers::NONE;
        assert!(h.state.settings_draft.is_some());
    };

    open(&mut h);
    h.click("Enable wireframe");
    h.key(egui::Key::Enter);
    assert!(h.state.settings_draft.is_none());
    assert!(h.state.settings.wireframe);

    open(&mut h);
    let value = format!("{:.0}", h.state.settings.field_of_view);
    h.click(&value);
    h.frame(Vec::new());
    h.type_text("77");
    h.key(egui::Key::Enter);
    assert!(h.state.settings_draft.is_none());
    assert_eq!(h.state.settings.field_of_view, 77.0);

    open(&mut h);
    h.click("Enable wireframe");
    h.modifiers = egui::Modifiers::SHIFT;
    h.key(egui::Key::Tab);
    h.modifiers = egui::Modifiers::NONE;
    h.key(egui::Key::Enter);
    assert!(h.state.settings_draft.is_none());
    assert!(h.state.settings.wireframe);
}

#[test]
fn settings_and_combo_names_survive_a_restart() {
    let Some(rom) = fixture() else { return };
    let dir = temp_dir("settings");
    let start = || {
        let mut h = Harness::new();
        h.state = quad64_app::AppState::with_config_dir(Some(dir.clone()));
        h
    };
    let mut h = start();
    h.visible();
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
    h.click("File");
    h.click("Settings");
    h.click("Light");
    h.click("Save");
    h.visible();
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    h.state.apply(MenuAction::ShowSettings);
    h.click("Enable wireframe");
    h.click("Cancel");
    assert!(!h.state.settings.wireframe);
    h.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    h.key(egui::Key::T);
    h.modifiers = egui::Modifiers::NONE;
    h.click("Enable wireframe");
    h.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    h.key(egui::Key::T);
    h.modifiers = egui::Modifiers::NONE;
    assert!(h.state.settings_draft.as_ref().unwrap().wireframe);
    h.state.settings_draft.as_mut().unwrap().number_format = NumberFormat::SignedHex;
    h.click("Save");
    assert!(h.state.open_rom(&rom));
    h.state.apply(MenuAction::LoadLevel(BOB));
    h.click("Tilting Bridge");
    h.click("Rename...");
    h.state.rename = Some("My Bridge".into());
    h.click("Rename");
    assert!(h.shows("My Bridge"));
    assert!(!h.state.service.is_dirty());

    let mut h = start();
    h.visible();
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    assert_eq!(h.state.settings.theme, ThemeChoice::Light);
    assert!(h.state.settings.wireframe);
    assert_eq!(h.state.settings.number_format, NumberFormat::SignedHex);
    let last = h.state.settings.last_rom.clone().unwrap();
    assert!(last.is_absolute());
    assert!(h.state.open_rom(last));
    h.state.apply(MenuAction::LoadLevel(BOB));
    assert!(h.shows("My Bridge"));
    std::fs::remove_dir_all(dir).unwrap();
}

fn undo(h: &mut Harness) {
    h.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    h.key(egui::Key::Z);
    h.modifiers = egui::Modifiers::NONE;
}

fn redo(h: &mut Harness) {
    h.modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    h.key(egui::Key::Z);
    h.modifiers = egui::Modifiers::NONE;
}

#[test]
fn edits_are_undone_and_redone_one_by_one() {
    let Some(mut h) = loaded() else { return };
    let mut roms = vec![rom_bytes(&h)];
    h.click("Tilting Bridge");
    h.enter("X", "-1234");
    roms.push(rom_bytes(&h));
    let pad = h.position("Move X/Z");
    h.drag(pad, egui::vec2(30.0, 20.0));
    roms.push(rom_bytes(&h));
    h.click("Drop to ground");
    roms.push(rom_bytes(&h));
    assert!(roms.windows(2).all(|w| w[0] != w[1]));

    let camera = h.state.viewport.camera.clone();
    for rom in roms.iter().rev().skip(1) {
        undo(&mut h);
        assert!(rom_bytes(&h) == *rom);
    }
    undo(&mut h);
    assert!(rom_bytes(&h) == roms[0]);
    assert_eq!(h.state.selection.items(), [ItemRef::Object(regular(1))]);
    assert_eq!(h.state.viewport.camera.position(), camera.position());
    for rom in &roms[1..] {
        redo(&mut h);
        assert!(rom_bytes(&h) == *rom);
    }

    undo(&mut h);
    assert!(rom_bytes(&h) == roms[2]);
    h.enter("X", "55");
    assert!(!h.state.service.session().unwrap().can_redo());
}

#[test]
fn undo_waits_for_the_end_of_a_drag_and_returns_to_the_edited_level() {
    let Some(mut h) = loaded() else { return };
    let original = rom_bytes(&h);
    h.click("Tilting Bridge");
    let pad = h.position("Move X/Z");
    h.frame(vec![egui::Event::PointerMoved(pad)]);
    h.button(pad, true);
    for x in [10.0, 40.0] {
        let at = pad + egui::vec2(x, 0.0);
        h.frame(vec![egui::Event::PointerMoved(at)]);
    }
    let moved = rom_bytes(&h);
    assert!(moved != original);
    undo(&mut h);
    assert!(rom_bytes(&h) == moved);
    h.button(pad + egui::vec2(40.0, 0.0), false);

    h.state.apply(MenuAction::LoadLevel(0x06));
    undo(&mut h);
    assert_eq!(h.state.service.current_level_id(), Some(BOB));
    assert!(rom_bytes(&h) == original);
    assert!(h.state.selection.is_empty());
}

#[test]
fn undo_after_saving_marks_the_rom_as_changed() {
    let Some(rom) = fixture() else { return };
    let dir = temp_dir("undo-save");
    let path = dir.join("hack.z64");
    std::fs::copy(&rom, &path).unwrap();
    let mut h = Harness::new();
    assert!(h.state.open_rom(&path));
    h.state.apply(MenuAction::LoadLevel(BOB));
    h.click("Tilting Bridge");
    h.enter("Z", "111");
    assert!(h.state.save_rom());
    undo(&mut h);
    assert!(h.state.service.is_dirty());
    assert!(h.state.save_rom());
    assert!(std::fs::read(&path).unwrap() == std::fs::read(&rom).unwrap());
    assert!(h.state.open_rom(&path));
    assert!(!h.state.service.session().unwrap().can_redo());
    std::fs::remove_dir_all(dir).unwrap();
}
