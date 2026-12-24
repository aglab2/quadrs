mod common;

use common::{Harness, decomp_fixture, fork_roms};
use quad64_app::MenuAction;
use quad64_app::viewer::Scene;
use quad64_sm64::{LEVEL_IDS, UNDEFINED_BEHAVIOR};
use std::path::Path;

const END_SCREEN: u16 = 0x19;

fn open_every_level(rom: &Path) {
    let mut h = Harness::new();
    assert!(h.state.open_rom(rom), "{}", rom.display());
    assert_eq!(h.state.error, None);
    let shown = h.visible();
    assert!(
        shown
            .iter()
            .any(|(text, _)| text.ends_with(" | North America | Big Endian")),
        "{}",
        rom.display()
    );
    let mut opened = 0;
    for (_, level) in LEVEL_IDS {
        h.state.apply(MenuAction::LoadLevel(level));
        if level == 0x30 || h.state.error.is_some() {
            let error = h.state.error.take();
            assert!(
                error.as_ref().is_some_and(|e| e.contains("No areas found")),
                "level {level:02X}: {error:?}"
            );
            continue;
        }
        opened += 1;
        let session = h.state.service.session().unwrap();
        let loaded = session.level().unwrap();
        let scene = Scene::from_level(loaded);
        for area in loaded.area_ids() {
            let visual = scene.areas[&area].visual.unwrap();
            let draws_nothing = loaded.area_model(area).unwrap().display_lists.is_empty();
            assert!(
                level == END_SCREEN || draws_nothing || scene.models[visual].triangle_count() > 0,
                "{} {level:02X}:{area:02X}",
                rom.display()
            );
        }
        for area in loaded.area_ids() {
            h.state.apply(MenuAction::LoadArea(area));
            h.visible();
            assert_eq!(h.state.error, None);
        }
    }
    assert!(opened >= 30, "{opened}");
    assert!(!h.state.service.is_dirty());
}

#[test]
fn every_level_of_a_decomp_rom_opens_in_the_ui() {
    if let Some(rom) = decomp_fixture() {
        open_every_level(&rom);
    }
}

#[test]
fn every_level_of_the_forks_opens_in_the_ui() {
    for rom in fork_roms() {
        open_every_level(&rom);
    }
}

#[test]
fn renamed_objects_of_a_decomp_rom_do_not_change_the_retail_names() {
    let Some(rom) = decomp_fixture() else { return };
    let dir = std::env::temp_dir().join(format!("quad64-decomp-{}", std::process::id()));
    let mut h = Harness::new();
    h.state.config_dir = Some(dir.clone());
    assert!(h.state.open_rom(&rom));
    h.state.apply(MenuAction::LoadLevel(0x09));
    let id = h.state.service.session().unwrap().list_objects(1).unwrap()[0].id;
    h.state.select_item(quad64_app::ItemRef::Object(id), false);
    assert!(h.state.rename_combo("My Object"));
    assert!(h.shows("My Object"));
    let files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.starts_with("ObjectCombos"))
        .collect();
    std::fs::remove_dir_all(&dir).unwrap();
    let name = rom.file_stem().unwrap().to_str().unwrap();
    assert_eq!(files, [format!("ObjectCombos_decomp_{name}.json")]);
}

#[test]
fn objects_are_listed_by_their_behavior_names() {
    let Some(rom) = decomp_fixture() else { return };
    let mut h = Harness::new();
    assert!(h.state.open_rom(&rom));
    h.state.apply(MenuAction::LoadLevel(0x09));
    let session = h.state.service.session().unwrap();
    let entry = session.list_objects(1).unwrap().remove(0);
    let name = session
        .behavior_names()
        .get(entry.object.data().behavior)
        .unwrap();
    assert!(name.is_guess());
    let label = name.name.clone();
    let dumped = session.dump_objects().unwrap();
    assert!(dumped.iter().any(|o| o.name == label));
    assert!(h.shows(&label));
    h.state
        .select_item(quad64_app::ItemRef::Object(entry.id), false);
    assert!(!h.shows(UNDEFINED_BEHAVIOR));
}
