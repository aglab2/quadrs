mod cases;

use cases::{
    EXTRA_LEVEL, Item, RETARGETED_LEVEL, Rows, edit_picks, item_address, known_edit, mismatches,
    read_item, rows, sha1_hex, variant, write_item,
};
use quad64_sm64::{
    DumpOptions, EXTRA_LEVEL_NAME, GeoSource, LevelObject, ObjectData, ObjectFlags, ObjectKind,
    RomFormat, RomSession, ScriptDump, ServiceError, WarpKind,
};
use std::fs;
use std::path::{Path, PathBuf};

const BOB: u16 = 0x09;
const KINDS: [&str; 6] = ["O", "M", "S", "W", "P", "I"];
const US_SHA1: &str = "9bef1128717f958171a4afac3ed78ee2bb4e86ce";
const FORMATS: [(RomFormat, &str); 3] = [
    (RomFormat::Z64, "z64"),
    (RomFormat::V64, "v64"),
    (RomFormat::N64, "n64"),
];

fn is_rom(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| FORMATS.iter().any(|(_, x)| e.eq_ignore_ascii_case(x)))
}

fn fixtures() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(dir) = std::env::var_os("QUAD64_FIXTURES").map(PathBuf::from) {
        match fs::read_dir(&dir) {
            Ok(entries) => found.extend(
                entries
                    .filter_map(|e| Some(e.ok()?.path()))
                    .filter(|p| is_rom(p)),
            ),
            Err(e) => eprintln!("skipping fixture directory {}: {e}", dir.display()),
        }
    }
    let single = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../baserom.us.z64"))
        });
    if single.exists() {
        found.push(single);
    }
    found.sort();
    if found.is_empty() {
        eprintln!("skipping: no fixture ROMs (set QUAD64_FIXTURES or QUAD64_ROM)");
    }
    found
}

fn us_rom() -> Option<Vec<u8>> {
    let rom = fixtures().into_iter().find_map(|path| {
        let s = RomSession::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        (sha1_hex(s.data()) == US_SHA1).then(|| s.data().to_vec())
    });
    if rom.is_none() {
        eprintln!("skipping: no US retail ROM among the fixtures");
    }
    rom
}

fn golden(name: &str) -> Rows {
    let path = format!("{}/golden/{name}.tsv", env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .map(|l| {
            let mut cols = l.split('\t').map(str::to_string);
            (cols.next().unwrap(), cols.collect())
        })
        .collect()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("quad64-regression-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn kind_of(item: &Item) -> usize {
    match item {
        Item::Object(id, _) => id.kind as usize,
        Item::Warp(id, _) => 3 + id.kind as usize,
    }
}

fn first_writable_items(s: &mut RomSession) -> Vec<(u16, Item)> {
    let mut picks: [Option<(u16, Item)>; 6] = [None; 6];
    for info in s.list_levels() {
        let areas = s
            .load_level(info.level_id)
            .unwrap_or_else(|e| panic!("{}: {e}", info.name))
            .area_ids();
        for area in areas {
            let objects = s.list_objects(area).unwrap();
            let warps = s.list_warps(area).unwrap();
            let items = objects
                .into_iter()
                .map(|e| Item::Object(e.id, e.object))
                .chain(warps.into_iter().map(|e| Item::Warp(e.id, e.warp)));
            for item in items.filter(|i| item_address(i).is_some()) {
                picks[kind_of(&item)].get_or_insert((info.level_id, item));
            }
        }
        if picks.iter().all(Option::is_some) {
            break;
        }
    }
    picks.into_iter().flatten().collect()
}

fn reread(s: &RomSession, item: &Item) -> Item {
    let (area, index) = match item {
        Item::Object(id, _) => (id.area_id, id.index),
        Item::Warp(id, _) => (id.area_id, id.index),
    };
    read_item(s, KINDS[kind_of(item)], area, index).unwrap()
}

#[test]
fn every_fixture_survives_edit_save_reopen_in_every_format() {
    for (n, path) in fixtures().iter().enumerate() {
        let mut s = RomSession::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let source = s.metadata();
        let picks = first_writable_items(&mut s);
        for kind in [
            ObjectKind::Regular as usize,
            3 + WarpKind::Normal as usize,
            3 + WarpKind::Painting as usize,
            3 + WarpKind::Instant as usize,
        ] {
            assert!(
                picks.iter().any(|(_, i)| kind_of(i) == kind),
                "{}: no writable {}",
                path.display(),
                KINDS[kind]
            );
        }
        for (level, item) in &picks {
            s.load_level(*level).unwrap();
            write_item(&mut s, known_edit(*item)).unwrap();
        }
        assert!(s.is_dirty());
        let scratch = Scratch::new(&format!("fixture{n}"));
        for (format, ext) in FORMATS {
            let saved = scratch.path(&format!("saved.{ext}"));
            s.save_as(&saved, format).unwrap();
            assert!(!s.is_dirty());
            let mut reopened = RomSession::open(&saved).unwrap();
            let meta = reopened.metadata();
            assert_eq!(meta.format, format);
            assert_eq!(meta.region, source.region);
            assert_eq!(meta.kind, source.kind);
            assert!(reopened.data() == s.data());
            for (level, item) in &picks {
                reopened.load_level(*level).unwrap();
                assert_eq!(reread(&reopened, item), known_edit(*item));
            }
        }
    }
}

fn stored_fields(item: Item) -> Item {
    let Item::Object(id, mut object) = item else {
        return item;
    };
    let hidden = match object {
        LevelObject::Regular(_) => return item,
        LevelObject::Macro(o) => o.hidden_flags(),
        LevelObject::Special(o) => o.hidden_flags(),
    };
    let stored = *object.data();
    let d = object.data_mut();
    *d = ObjectData {
        position: stored.position,
        ..ObjectData::default()
    };
    if !hidden.contains(ObjectFlags::ROTATION_Y) {
        d.rotation[1] = stored.rotation[1];
    }
    if !hidden.contains(ObjectFlags::BPARAM_1) {
        d.behavior_params = stored.behavior_params;
    }
    Item::Object(id, object)
}

#[test]
fn golden_edits_round_trip_field_values() {
    let Some(us) = us_rom() else { return };
    let scratch = Scratch::new("golden-edits");
    let mut edited_kinds = Vec::new();
    for pick in edit_picks(&golden("regression")).unwrap() {
        let rom = variant(&us, &pick.variant).unwrap();
        let path = scratch.path(&format!("{}-{}.z64", pick.kind, pick.variant));
        fs::write(&path, rom).unwrap();
        let mut s = RomSession::open(&path).unwrap();
        s.load_level(pick.level).unwrap();
        let original = read_item(&s, &pick.kind, pick.area, pick.index).unwrap();
        let edited = known_edit(original);
        let expected = if item_address(&original).is_some() {
            write_item(&mut s, edited).unwrap();
            edited_kinds.push(pick.kind.clone());
            edited
        } else {
            assert!(matches!(
                write_item(&mut s, edited),
                Err(ServiceError::ReadOnly)
            ));
            original
        };
        s.save().unwrap();
        let mut reopened = RomSession::open(&path).unwrap();
        reopened.load_level(pick.level).unwrap();
        let reread = read_item(&reopened, &pick.kind, pick.area, pick.index).unwrap();
        assert_eq!(
            stored_fields(reread),
            stored_fields(expected),
            "{}:{}",
            pick.kind,
            pick.variant
        );
    }
    edited_kinds.sort();
    edited_kinds.dedup();
    assert_eq!(edited_kinds, ["I", "M", "O", "P", "S", "W"]);
}

#[test]
fn byte_diffs_levels_and_banks_match_original() {
    let Some(us) = us_rom() else { return };
    let want = golden("regression");
    let got = rows(&us, &want).unwrap();
    let bad = mismatches(&want, &got);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

const SNAPSHOT: DumpOptions = DumpOptions {
    rom_address: true,
    seg_address: true,
    comments: false,
    indent: false,
};

fn snapshot_line(row: &[String]) -> String {
    let rom = match row[1].as_str() {
        "FFFFFFFF" => "--------",
        a => a,
    };
    let bytes: String = row[2]
        .as_bytes()
        .chunks(2)
        .map(|b| format!("{} ", std::str::from_utf8(b).unwrap()))
        .collect();
    format!("[{rom} / {}] {bytes}", row[0])
}

fn golden_snapshot(rows: &Rows, prefix: &str) -> String {
    rows.iter()
        .filter(|(k, _)| k.starts_with(prefix))
        .map(|(_, v)| snapshot_line(v) + "\n")
        .collect()
}

fn last_area_source_key(rows: &Rows, level: u16) -> String {
    let prefix = format!("{level:02X}:");
    rows.iter()
        .filter(|(k, v)| {
            k.starts_with(&prefix) && k.matches(':').count() == 1 && v[0] == "A" && v[1] == "01"
        })
        .map(|(k, _)| k.clone())
        .next_back()
        .unwrap()
}

fn assert_snapshot(name: &str, dump: &ScriptDump, want: &str) {
    let got = dump.render(&SNAPSHOT);
    assert!(!want.is_empty(), "{name}: empty golden");
    if let Some((i, (g, w))) = got
        .lines()
        .zip(want.lines())
        .enumerate()
        .find(|(_, (g, w))| g != w)
    {
        panic!("{name} line {i}:\n got {g}\nwant {w}");
    }
    assert_eq!(got.lines().count(), want.lines().count(), "{name}");
}

#[test]
fn level_script_and_geo_layout_dump_snapshots() {
    let Some(us) = us_rom() else { return };
    let mut s = RomSession::from_bytes(us).unwrap();
    s.load_level(BOB).unwrap();
    assert_snapshot(
        "level script",
        &s.dump_levelscript().unwrap(),
        &golden_snapshot(&golden("levelscript"), "09:"),
    );
    let geo = golden("geolayout");
    let key = last_area_source_key(&geo, BOB);
    assert_snapshot(
        "geo layout",
        &s.dump_geolayout(GeoSource::Area(1)).unwrap(),
        &golden_snapshot(&geo, &format!("{key}:c")),
    );
}

#[test]
fn fast3d_dump_snapshot() {
    let Some(us) = us_rom() else { return };
    let mut s = RomSession::from_bytes(us).unwrap();
    s.load_level(BOB).unwrap();
    let want = golden("fast3d");
    let want = &want[&last_area_source_key(&want, BOB)];
    let source = GeoSource::Area(1);
    let mut lines = Vec::new();
    for i in 0..s.fast3d_display_list_count(source).unwrap() {
        let text = s.dump_fast3d(source, i).unwrap().render(&SNAPSHOT);
        lines.extend(text.lines().map(|line| {
            let (addresses, bytes) = line[1..].split_once("] ").unwrap();
            let (rom, seg) = addresses.split_once(" / ").unwrap();
            let rom = rom.replace("--------", "FFFFFFFF");
            format!("{seg}\t{rom}\t{}\n", bytes.replace(' ', ""))
        }));
    }
    assert_eq!(lines.len().to_string(), want[5]);
    assert_eq!(sha1_hex(lines.concat().as_bytes()), want[6]);
}

#[test]
fn behavior_dump_snapshots() {
    let Some(us) = us_rom() else { return };
    let mut s = RomSession::from_bytes(us).unwrap();
    s.load_level(0x10).unwrap();
    let golden = golden("behavior");
    let mut addresses: Vec<&str> = golden
        .keys()
        .filter_map(|k| k.strip_prefix("beh:")?.split_once(':'))
        .filter(|(_, i)| *i == "0000")
        .map(|(a, _)| a)
        .collect();
    addresses.dedup();
    assert!(addresses.len() > 100);
    for a in addresses {
        let dump = s
            .dump_behavior(u32::from_str_radix(a, 16).unwrap())
            .unwrap();
        assert_snapshot(a, &dump, &golden_snapshot(&golden, &format!("beh:{a}:")));
        let comments: Vec<String> = dump
            .render(&DumpOptions {
                comments: true,
                ..SNAPSHOT
            })
            .lines()
            .map(|l| l.split_once("// ").unwrap().1.to_string())
            .collect();
        let want: Vec<&String> = golden
            .iter()
            .filter(|(k, _)| k.starts_with(&format!("beh:{a}:")))
            .map(|(_, v)| &v[3])
            .collect();
        assert_eq!(comments.iter().collect::<Vec<_>>(), want, "{a}");
    }
}

#[test]
fn fake_mio0_makes_compressed_objects_editable() {
    let Some(us) = us_rom() else { return };
    let macros = |rom: Vec<u8>| {
        let mut s = RomSession::from_bytes(rom).unwrap();
        s.load_level(BOB).unwrap();
        s.list_objects(1)
            .unwrap()
            .into_iter()
            .filter(|e| e.id.kind == ObjectKind::Macro)
            .collect::<Vec<_>>()
    };
    let real = macros(us.clone());
    let fake = macros(variant(&us, "fake").unwrap());
    assert_eq!(real.len(), fake.len());
    for (r, f) in real.iter().zip(&fake) {
        assert!(r.object.is_read_only());
        assert!(!f.object.is_read_only());
        assert_eq!(r.object.data(), f.object.data());
    }
}

#[test]
fn segments_02_and_15_keep_their_startup_banks_across_levels() {
    let Some(us) = us_rom() else { return };
    let want = golden("segments");
    let mut s = RomSession::from_bytes(us).unwrap();
    for level in [BOB, 0x10, 0xFF] {
        s.load_level(level).unwrap();
        for segment in [0x02u8, 0x15] {
            let bank = s.level().unwrap().banks.bank(segment, None).unwrap();
            assert_eq!(
                vec![
                    format!("{:08X}", bank.rom_start),
                    u8::from(bank.is_mio0).to_string(),
                    bank.data.len().to_string(),
                    sha1_hex(&bank.data),
                ],
                want[&format!("init:{segment:02X}")],
                "level {level:02X} segment {segment:02X}"
            );
        }
    }
}

#[test]
fn unknown_and_extra_level_ids() {
    let Some(us) = us_rom() else { return };
    let mut retail = RomSession::from_bytes(us.clone()).unwrap();
    assert!(retail.extra_level_ids().is_empty());
    for id in [0x00, EXTRA_LEVEL, 0xFF, 0xFFFF] {
        let level = retail.load_level(id).unwrap();
        assert!(level.area_ids().is_empty());
        assert!(matches!(
            retail.load_area(1),
            Err(ServiceError::UnknownArea(l, 1)) if l == id
        ));
    }

    let mut extended = RomSession::from_bytes(variant(&us, "ext").unwrap()).unwrap();
    assert_eq!(extended.extra_level_ids(), [EXTRA_LEVEL]);
    let last = *extended.list_levels().last().unwrap();
    assert_eq!((last.name, last.level_id), (EXTRA_LEVEL_NAME, EXTRA_LEVEL));
    assert_eq!(extended.load_level(EXTRA_LEVEL).unwrap().area_ids(), [1]);
    assert!(
        extended
            .load_level(RETARGETED_LEVEL)
            .unwrap()
            .area_ids()
            .is_empty()
    );
    let objects = |s: &mut RomSession, id| {
        s.load_level(id).unwrap();
        s.list_objects(1).unwrap()
    };
    assert_eq!(
        objects(&mut extended, EXTRA_LEVEL),
        objects(&mut retail, RETARGETED_LEVEL)
    );
}

#[test]
fn golden_edit_matrix_is_complete() {
    let golden = golden("regression");
    let picks = edit_picks(&golden).unwrap();
    for kind in KINDS {
        assert!(picks.iter().any(|p| p.kind == kind && p.variant == "us"));
        assert!(
            golden
                .keys()
                .any(|k| k.starts_with(&format!("diff:{kind}:"))),
            "{kind}"
        );
    }
}
