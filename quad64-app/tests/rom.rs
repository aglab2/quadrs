use eframe::egui;
use quad64_app::panels::top_bar::summary_text;
use quad64_app::{AppState, AreaSummary, MenuAction, compose};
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
    assert!(state.error.take().unwrap().contains("no areas found"));
    state.apply(MenuAction::LoadArea(7));
    assert!(state.error.take().unwrap().contains("area 7"));
    assert!(!state.open_rom("/nonexistent/quad64.z64"));
    assert_eq!(state.service.area_summary().unwrap(), before);

    state.apply(MenuAction::CloseRom);
    assert!(!state.service.is_loaded());
}

struct Harness {
    ctx: egui::Context,
    state: AppState,
}

fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
    match shape {
        egui::Shape::Text(t) => {
            out.push((
                t.galley.text().to_string(),
                t.visual_bounding_rect().center(),
            ));
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

impl Harness {
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            compose(ui, &mut self.state);
        });
        let mut out = Vec::new();
        for s in std::mem::take(&mut output.shapes) {
            texts(&s.shape, &mut out);
        }
        output.drop_without_applying_deltas();
        out
    }

    fn visible(&mut self) -> Vec<(String, egui::Pos2)> {
        self.frame(Vec::new());
        self.frame(Vec::new())
    }

    fn shows(&mut self, text: &str) -> bool {
        self.visible().iter().any(|(t, _)| t == text)
    }

    fn click(&mut self, text: &str) {
        let visible = self.visible();
        let pos = visible
            .iter()
            .rfind(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("{text:?} not visible in {visible:?}"))
            .1;
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }
}

#[test]
fn level_and_area_are_selected_through_the_ui() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness {
        ctx: egui::Context::default(),
        state: AppState::new(),
    };
    assert!(h.shows("No ROM loaded"));
    assert!(h.state.open_rom(&rom));
    assert!(h.shows("SUPER MARIO 64 | North America | Big Endian"));

    let want = expected_summaries();
    let summary = |level, area| {
        let s = want
            .iter()
            .find(|s| (s.level_id, s.area_id) == (level, area))
            .unwrap();
        summary_text(s)
    };
    assert!(h.shows(&summary(0x10, 1)));

    h.click("[OW1] Castle Grounds (0x10)");
    h.click("[C01] Bob-omb Battlefield (0x09)");
    assert!(h.shows(&summary(0x09, 1)));

    h.click("View");
    h.click("Select Level");
    assert!(h.shows("Select a Level"));
    h.click("[C03] Jolly Roger Bay (0x0C)");
    assert_eq!(h.state.service.current_level_id(), Some(0x09));
    h.click("Cancel");
    assert_eq!(h.state.level_dialog, None);
    assert_eq!(h.state.service.current_level_id(), Some(0x09));

    h.click("View");
    h.click("Select Level");
    h.click("[C03] Jolly Roger Bay (0x0C)");
    h.click("Load");
    assert!(h.shows(&summary(0x0C, 1)));
    h.click("Area 2");
    assert!(h.shows(&summary(0x0C, 2)));

    h.click("View");
    h.click("ROM Info");
    let visible = h.visible();
    let info = golden("rominfo");
    let rows: Vec<Vec<&str>> = info
        .lines()
        .filter_map(|l| l.strip_prefix("info:z64:"))
        .map(|l| l.split('\t').collect())
        .collect();
    assert_eq!(rows.len(), 5);
    for row in rows {
        assert!(visible.iter().any(|(t, _)| t == row[0]), "{row:?}");
        if row[0] != "File Name" {
            assert!(visible.iter().any(|(t, _)| t == row[1]), "{row:?}");
        }
    }

    h.state.apply(MenuAction::LoadLevel(0x30));
    h.click("OK");
    assert_eq!(h.state.error, None);
    assert!(h.shows(&summary(0x0C, 2)));
}
