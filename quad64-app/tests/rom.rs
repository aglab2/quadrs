use quad64_app::{AppState, AreaSummary, MenuAction};
use quad64_sm64::{RomFormat, RomRegion};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn fixture() -> Option<PathBuf> {
    let path = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../baserom.us.z64"))
        });
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
        None
    }
}

fn golden(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../quad64-sm64/golden/{name}.tsv",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn expected_summaries() -> Vec<AreaSummary> {
    let mut warps: BTreeMap<(u16, u8), usize> = BTreeMap::new();
    for line in golden("warps").lines() {
        let key = line.split('\t').next().unwrap();
        let parts: Vec<&str> = key.split(':').collect();
        if let [level, area, item] = parts[..]
            && item.len() == 3
            && matches!(&item[..1], "W" | "P" | "I")
        {
            let k = (
                u16::from_str_radix(level, 16).unwrap(),
                u8::from_str_radix(area, 16).unwrap(),
            );
            *warps.entry(k).or_default() += 1;
        }
    }
    golden("objects")
        .lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            let (level, index) = cols[0].split_once(':')?;
            if level == "MP" || index.contains(':') || cols.len() != 6 {
                return None;
            }
            let level_id = u16::from_str_radix(level, 16).unwrap();
            let area_id = u8::from_str_radix(cols[1], 16).unwrap();
            Some(AreaSummary {
                level_id,
                area_id,
                regular_objects: cols[3].parse().unwrap(),
                macro_objects: cols[4].parse().unwrap(),
                special_objects: cols[5].parse().unwrap(),
                warps: warps.get(&(level_id, area_id)).copied().unwrap_or(0),
            })
        })
        .collect()
}

#[test]
fn app_state_area_summaries_match_csharp_goldens() {
    let Some(rom) = fixture() else { return };
    let mut state = AppState::new();
    assert!(state.open_rom(&rom));
    let meta = state.service.metadata().unwrap();
    assert_eq!(meta.format, RomFormat::Z64);
    assert_eq!(meta.region, RomRegion::NorthAmerica);
    assert!(state.status.contains("SUPER MARIO 64"));

    let want = expected_summaries();
    assert!(want.len() > 30);
    for expected in &want {
        let session = state.service.session_mut().unwrap();
        session.load_level(expected.level_id).unwrap();
        session.load_area(expected.area_id).unwrap();
        assert_eq!(state.service.area_summary().unwrap(), *expected);
    }
    assert!(!state.service.is_dirty());

    state.apply(MenuAction::CloseRom);
    assert!(!state.service.is_loaded());
}
