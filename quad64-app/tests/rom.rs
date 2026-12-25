mod common;
#[allow(dead_code)]
#[path = "../../quad64-sm64/tests/support/golden.rs"]
mod golden;

use common::{Harness, fixture};
use golden::{id, records, text};
use quad64_app::{AppState, AreaSummary, MenuAction};
use quad64_sm64::{RomFormat, RomRegion};
use serde_json::Value;
use std::collections::BTreeMap;

fn expected_summaries() -> Vec<AreaSummary> {
    let key = |record: &Value| {
        let mut parts = id(record).split(':');
        let mut hex = || u16::from_str_radix(parts.next().unwrap(), 16).unwrap();
        (hex(), hex() as u8)
    };
    let mut warps: BTreeMap<(u16, u8), usize> = BTreeMap::new();
    for warp in records("warps") {
        *warps.entry(key(warp)).or_default() += 1;
    }
    records("areas")
        .iter()
        .map(|area| {
            let (level_id, area_id) = key(area);
            let count = |field: &str| area[field].as_u64().unwrap() as usize;
            AreaSummary {
                level_id,
                area_id,
                regular_objects: count("regular"),
                macro_objects: count("macro"),
                special_objects: count("special"),
                warps: warps.get(&(level_id, area_id)).copied().unwrap_or(0),
            }
        })
        .collect()
}

#[test]
fn app_state_area_summaries_match_goldens() {
    let Some(rom) = fixture() else { return };
    let mut state = AppState::new();
    assert!(state.open_rom(&rom));
    let meta = state.service.metadata().unwrap();
    assert_eq!(meta.format, RomFormat::Z64);
    assert_eq!(meta.region, RomRegion::NorthAmerica);
    assert!(state.status.contains("SUPER MARIO 64"));

    let want = expected_summaries();
    assert!(want.len() > 30);
    assert_eq!(state.service.current_level_id(), Some(0x10));
    for expected in &want {
        if state.service.current_level_id() != Some(expected.level_id) {
            state.apply(MenuAction::LoadLevel(expected.level_id));
        }
        state.apply(MenuAction::LoadArea(expected.area_id));
        assert_eq!(state.error, None);
        assert_eq!(state.service.area_summary().unwrap(), *expected);
    }
    assert!(!state.service.is_dirty());

    let before = state.service.area_summary().unwrap();
    state.apply(MenuAction::LoadLevel(0x30));
    assert!(state.error.take().unwrap().contains("No areas found"));
    state.apply(MenuAction::LoadArea(7));
    assert!(state.error.take().unwrap().contains("area 7"));
    assert!(!state.open_rom("/nonexistent/quad64.z64"));
    assert_eq!(state.service.area_summary().unwrap(), before);

    state.apply(MenuAction::CloseRom);
    assert!(!state.service.is_loaded());
}

#[test]
fn level_and_area_are_selected_through_the_ui() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::new();
    assert!(h.shows("No ROM loaded"));
    assert!(h.state.open_rom(&rom));
    assert!(h.shows("Loaded SUPER MARIO 64 (North America, Big Endian)"));

    let want = expected_summaries();
    let check = |h: &mut Harness, level, area| {
        h.visible();
        let s = want
            .iter()
            .find(|s| (s.level_id, s.area_id) == (level, area))
            .unwrap();
        assert_eq!(h.state.service.area_summary().unwrap(), *s);
    };
    check(&mut h, 0x10, 1);

    h.click("No course (0x10)");
    h.click("1 Bob-omb Battlefield (0x09)");
    check(&mut h, 0x09, 1);

    h.click("1 Bob-omb Battlefield (0x09)");
    h.click("3 Jolly Roger Bay (0x0C)");
    check(&mut h, 0x0C, 1);
    h.click("Area 2");
    check(&mut h, 0x0C, 2);

    h.click("File");
    h.click("ROM Info");
    let visible = h.visible();
    let rows: Vec<_> = records("rom_info")
        .iter()
        .filter_map(|r| Some((id(r).strip_prefix("z64:")?, text(r, "text"))))
        .collect();
    assert_eq!(rows.len(), 4);
    assert!(visible.iter().any(|(t, _)| t == "File Name"));
    for (name, value) in rows {
        assert!(visible.iter().any(|(t, _)| t == name), "{name}");
        assert!(visible.iter().any(|(t, _)| t == value), "{value}");
    }

    h.state.apply(MenuAction::LoadLevel(0x30));
    h.click("OK");
    assert_eq!(h.state.error, None);
    check(&mut h, 0x0C, 2);
}

#[test]
fn unreadable_startup_scripts_are_reported() {
    let Some(rom) = fixture() else { return };
    let mut data = std::fs::read(&rom).unwrap();
    let script = 0x2A_622C;
    let start = u32::from_be_bytes(data[script..script + 4].try_into().unwrap()) as usize;
    data[start..start + 0x10].fill(0);
    let path = std::env::temp_dir().join(format!("quad64-startup-{}.z64", std::process::id()));
    std::fs::write(&path, data).unwrap();
    let mut state = AppState::new();
    let is_open = state.open_rom(&path);
    std::fs::remove_file(&path).unwrap();
    assert!(is_open);
    assert!(state.service.levels().is_empty());
    let error = state.error.unwrap();
    assert!(error.starts_with("No levels in "), "{error}");
}
