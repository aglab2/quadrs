use eframe::egui;
use quad64_app::script_dumps::{DUMP_KINDS, NO_SCRIPT, UNREADABLE_LIST_TEXT};
use quad64_app::{AppState, CentralView, DumpSection, MenuAction, compose};
use quad64_sm64::{DumpObjectSort, RomSession, ScriptKind};
use sha1::{Digest, Sha1};
use std::path::PathBuf;

#[path = "../../quad64-sm64/tests/support/levels.rs"]
mod levels;

use levels::RETAIL_LEVELS;

#[allow(dead_code)]
#[path = "../../quad64-sm64/tests/support/golden.rs"]
mod golden;

use golden::{find, record, text};

const BOB: u16 = 0x09;
const END_CAKE: u16 = 0x19;

fn fixture() -> Option<PathBuf> {
    let path = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../ROMs/baserom.us.z64"
            ))
        });
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
        None
    }
}

fn golden_sha(id: &str) -> &str {
    text(record("dump_texts", id), "sha1")
}

fn golden_lists(id: &str) -> Option<Vec<&str>> {
    let lists = find("dump_texts", id)?["display_lists"].as_array()?;
    Some(lists.iter().filter_map(|l| l.as_str()).collect())
}

fn sha(text: &str) -> String {
    Sha1::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Harness {
    ctx: egui::Context,
    state: AppState,
    copied: Option<String>,
}

fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
    match shape {
        egui::Shape::Text(t) => out.push((
            t.galley.text().to_string(),
            t.visual_bounding_rect().center(),
        )),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

impl Harness {
    fn new() -> Self {
        let mut state = AppState::new();
        state.layout.central = CentralView::ScriptDumps;
        Self {
            ctx: egui::Context::default(),
            state,
            copied: None,
        }
    }

    fn open(rom: &PathBuf, level: u16) -> Self {
        let mut h = Self::new();
        assert!(h.state.open_rom(rom));
        h.state.apply(MenuAction::LoadLevel(level));
        assert_eq!(h.state.error, None);
        h
    }

    fn sized_frame(
        &mut self,
        size: egui::Vec2,
        events: Vec<egui::Event>,
    ) -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            compose(ui, &mut self.state);
        });
        for command in &output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.copied = Some(text.clone());
            }
        }
        let mut out = Vec::new();
        for s in std::mem::take(&mut output.shapes) {
            texts(&s.shape, &mut out);
        }
        output.drop_without_applying_deltas();
        out
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        self.sized_frame(egui::vec2(1280.0, 800.0), events)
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
        self.click_at(pos);
    }

    fn click_at(&mut self, pos: egui::Pos2) {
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

    fn copy(&mut self) -> String {
        self.click("Copy");
        self.copied.take().expect("Copy puts text on the clipboard")
    }

    fn assert_text_visible(&mut self) {
        let lines: Vec<String> = {
            self.visible();
            let text = self.state.script_dumps.text();
            (0..text.line_count().min(5))
                .map(|i| text.line(i).to_string())
                .collect()
        };
        assert!(!lines.is_empty());
        for line in lines {
            assert!(self.shows(&line), "{line:?}");
        }
    }
}

#[test]
fn dump_view_works_without_rom() {
    let mut h = Harness::new();
    for label in ["No level loaded", "Level", "Objects", "Show ROM address"] {
        assert!(h.shows(label), "{label}");
    }
    for label in [
        "Behavior",
        "Fast3D",
        "GeoLayout",
        "LevelScript",
        "Copy",
        "Word wrap",
    ] {
        h.click(label);
    }
    assert_eq!(h.copied, None);
    assert_eq!(h.state.script_dumps.render_count(), 0);
}

#[test]
fn option_labels_and_defaults_match_original() {
    let mut h = Harness::new();
    let o = h.state.script_dumps.options;
    let defaults = [
        ("Show ROM address", true, o.rom_address),
        ("Show segment address", true, o.seg_address),
        ("Show generated comments", true, o.comments),
        ("Format bytes", true, o.format),
        ("Indent bytes", true, o.indent),
        ("Word wrap", false, h.state.script_dumps.word_wrap),
    ];
    for (label, want, value) in defaults {
        assert!(h.shows(label), "{label}");
        assert_eq!(value, want, "{label}");
    }
}

#[test]
fn every_tab_of_every_level_matches_original() {
    let Some(rom) = fixture() else { return };
    let mut state = AppState::new();
    assert!(state.open_rom(&rom));
    for level in RETAIL_LEVELS {
        state.apply(MenuAction::LoadLevel(level));
        let AppState {
            service,
            script_dumps: d,
            ..
        } = &mut state;
        d.select_kind(ScriptKind::LevelScript);
        assert!(d.sync(service));
        let row = record("dump_texts", &format!("{level:02X}:level_script"));
        assert_eq!(row["lines"], d.text().line_count());
        assert_eq!(row["sha1"], sha(d.text().as_str()));

        for area in service.area_ids() {
            d.select_area(area);
            d.select_kind(ScriptKind::GeoLayout);
            d.sync(service);
            let key = format!("{level:02X}:area:{area:02X}");
            assert_eq!(sha(d.text().as_str()), golden_sha(&format!("{key}:geo")));

            d.select_kind(ScriptKind::Fast3D);
            d.sync(service);
            let key = format!("{key}:fast3d");
            let Some(lists) = golden_lists(&key) else {
                assert_eq!(level, END_CAKE);
                assert_eq!(d.text().as_str(), NO_SCRIPT);
                continue;
            };
            assert_eq!(d.display_lists(), lists);
            let mut joined = String::new();
            for i in 0..d.display_lists().len() {
                d.display_list = i;
                d.sync(service);
                joined += d.text().as_str();
            }
            assert_eq!(sha(&joined), golden_sha(&key));
        }

        d.select_section(DumpSection::Objects);
        for (kind, key) in [
            (ScriptKind::GeoLayout, "geo"),
            (ScriptKind::Fast3D, "fast3d"),
            (ScriptKind::Behavior, "behavior"),
        ] {
            d.select_kind(kind);
            d.sync(service);
            let mut joined = String::new();
            for i in 0..d.objects().len() {
                d.select_object(i);
                d.sync(service);
                joined += &format!("{}\n{}\n", d.objects()[i].name, d.text().as_str());
            }
            let key = format!("{level:02X}:window:{key}");
            assert_eq!(record("dump_objects", &key)["sha1"], sha(&joined), "{key}");
        }
    }
}

#[test]
fn tabs_lists_and_options_are_driven_through_the_ui() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::open(&rom, 0x0C);
    h.assert_text_visible();
    let default_text = h.copy();
    assert_eq!(sha(&default_text), golden_sha("0C:level_script"));

    h.click("GeoLayout");
    h.assert_text_visible();
    assert_eq!(sha(&h.copy()), golden_sha("0C:area:01:geo"));
    h.click("Area 2");
    assert_eq!(sha(&h.copy()), golden_sha("0C:area:02:geo"));

    h.click("Fast3D");
    h.assert_text_visible();
    let lists = golden_lists("0C:area:02:fast3d").unwrap();
    assert!(lists.len() > 1);
    let first = h.copy();
    h.click(lists[1]);
    let second = h.copy();
    assert_ne!(first, second);
    assert!(second.contains(&format!("/ {}] ", lists[1])));

    h.click("Show ROM address");
    h.click("Show generated comments");
    h.click("Format bytes");
    h.click("Indent bytes");
    let bare = h.copy();
    assert!(bare.starts_with(&format!("[{}] ", lists[1])));
    assert!(!bare.contains("//"));
    h.click("Show segment address");
    assert!(!h.copy().contains('['));

    h.click("Word wrap");
    let wrapped = h.copy();
    assert!(
        h.visible()
            .iter()
            .any(|(t, _)| t == wrapped.trim_end_matches('\n'))
    );
    h.click("Word wrap");
    for label in [
        "Show ROM address",
        "Show segment address",
        "Show generated comments",
        "Format bytes",
        "Indent bytes",
    ] {
        h.click(label);
    }
    h.click("LevelScript");
    assert_eq!(h.copy(), default_text);
}

#[test]
fn objects_are_listed_sorted_and_selected() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::open(&rom, BOB);
    h.click("Behavior");
    assert_eq!(h.state.script_dumps.section, DumpSection::Objects);
    h.assert_text_visible();
    let names: Vec<String> = h
        .state
        .script_dumps
        .objects()
        .iter()
        .map(|o| o.name.clone())
        .collect();
    h.click(&names[4]);
    assert_eq!(h.state.script_dumps.object_index(), 4);
    let selected = h.state.script_dumps.objects()[4].clone();
    let text = h.copy();
    assert!(text.contains(&format!("/ {:08X}] ", selected.behavior)));

    h.click(DumpObjectSort::Name.label());
    h.click(DumpObjectSort::BehaviorSegment.label());
    let d = &h.state.script_dumps;
    assert_eq!(d.sort(), DumpObjectSort::BehaviorSegment);
    assert!(d.objects().is_sorted_by_key(|o| o.behavior));
    assert_eq!(d.objects()[d.object_index()], selected);
    assert_eq!(h.copy(), text);

    h.click("GeoLayout");
    h.visible();
    let no_model = h
        .state
        .script_dumps
        .objects()
        .iter()
        .position(|o| o.model_id == 0)
        .unwrap();
    h.state.script_dumps.select_object(no_model);
    assert!(h.shows(NO_SCRIPT));
    h.click("Fast3D");
    assert!(h.shows(NO_SCRIPT));
}

#[test]
fn text_is_cached_and_invalidated() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::open(&rom, BOB);
    h.visible();
    let renders = h.state.script_dumps.render_count();
    for _ in 0..10 {
        h.frame(Vec::new());
    }
    h.click("Word wrap");
    h.click("Word wrap");
    assert_eq!(h.state.script_dumps.render_count(), renders);
    h.click("Format bytes");
    assert_eq!(h.state.script_dumps.render_count(), renders + 1);

    let revision = |h: &Harness| h.state.service.session().map(RomSession::revision);
    let before = revision(&h);
    let session = h.state.service.session_mut().unwrap();
    let entry = session.list_objects(1).unwrap()[0];
    let mut object = entry.object;
    object.data_mut().position[0] += 1;
    session.edit_object(entry.id, object).unwrap();
    assert_ne!(revision(&h), before);
    h.visible();
    assert_eq!(h.state.script_dumps.render_count(), renders + 2);

    let session = h.state.service.session_mut().unwrap();
    let data = *session.object(entry.id).unwrap().data();
    session.rename_object_combo(&data, "Renamed here").unwrap();
    h.visible();
    let names = h.state.script_dumps.objects().iter().map(|o| &o.name);
    assert_eq!(names.filter(|n| *n == "Renamed here").count(), 1);

    h.state.apply(MenuAction::LoadLevel(0x0C));
    let level_text = h.copy();
    h.click("GeoLayout");
    h.state.apply(MenuAction::LoadArea(2));
    h.visible();
    assert_eq!(h.state.script_dumps.area_id, 2);
    h.click("LevelScript");
    assert_eq!(h.copy(), level_text);

    h.state.apply(MenuAction::CloseRom);
    h.state.resolve_unsaved(false);
    assert!(h.shows("No level loaded"));
    assert_eq!(h.state.script_dumps.text().as_str(), "");
}

#[test]
fn unusual_scripts_show_messages() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::open(&rom, END_CAKE);
    h.click("Fast3D");
    assert!(h.shows(NO_SCRIPT));
    h.state.apply(MenuAction::LoadLevel(BOB));
    h.visible();
    h.state.script_dumps.area_id = 7;
    assert!(h.shows(NO_SCRIPT));

    let mut rom = std::fs::read(&rom).unwrap();
    let list = [0x15, 0x01, 0x00, 0x00, 0x0E, 0x00];
    let at = rom.windows(6).position(|w| w == list);
    if let Some(at) = at {
        rom[at + 4] = 0;
        h.state.service.open_bytes(rom).unwrap();
        h.state.apply(MenuAction::LoadLevel(BOB));
        assert!(!h.shows(UNREADABLE_LIST_TEXT));
    }
}

#[test]
fn clicking_around_never_panics() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::open(&rom, 0x0C);
    let mut seed = 0x2545_F491u32;
    let mut next = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    let levels = [0x0C, END_CAKE, BOB, 0x06];
    for step in 0..400 {
        let pos = egui::pos2(300.0 + next(980) as f32, 60.0 + next(740) as f32);
        h.click_at(pos);
        match step % 20 {
            5 => {
                h.state
                    .apply(MenuAction::LoadLevel(levels[next(4) as usize]));
            }
            9 => {
                h.frame(vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -(next(400) as f32)),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            12 => {
                h.state
                    .script_dumps
                    .select_kind(DUMP_KINDS[next(4) as usize]);
            }
            15 => {
                h.sized_frame(egui::vec2(820.0, 522.0), Vec::new());
            }
            17 => {
                h.state.layout.central = CentralView::ScriptDumps;
            }
            _ => {}
        }
    }
    assert!(h.state.service.is_loaded());
}
