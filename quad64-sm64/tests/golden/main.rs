#[allow(dead_code)]
#[path = "../regression/cases.rs"]
mod cases;
mod coins;
mod dumps;
mod edits;
mod export;
#[path = "../support/extended_rom.rs"]
mod extended_rom;
mod floors;
mod format;
#[path = "../support/levels.rs"]
mod levels;
mod looks;
mod models;
mod parameters;
mod placement;
mod round_trips;
mod scripts;
mod textures;
mod walls;

use format::{Sections, render, sha1_hex};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;

const US_SHA1: &str = "9bef1128717f958171a4afac3ed78ee2bb4e86ce";
const ROMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ROMs");
const SHOWN_DIFFERENCES: usize = 20;

static ROM: LazyLock<Option<Vec<u8>>> = LazyLock::new(|| {
    let custom = std::env::var_os("QUAD64_ROM").map(PathBuf::from);
    let required = custom.is_some();
    let path = custom.unwrap_or_else(|| PathBuf::from(ROMS).join("baserom.us.z64"));
    if !required && !path.exists() {
        eprintln!("skipping: no {}", path.display());
        return None;
    }
    let rom = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        sha1_hex(&rom),
        US_SHA1,
        "{} is not US retail",
        path.display()
    );
    Some(rom)
});

static GOLDEN: LazyLock<Value> = LazyLock::new(|| {
    let path = PathBuf::from(ROMS).join("golden/us.json");
    if std::env::var_os("QUAD64_BLESS").is_some() {
        let rom = ROM.as_ref().expect("blessing needs the ROM");
        let groups: Vec<_> = std::thread::scope(|scope| {
            let running: Vec<_> = GROUPS
                .iter()
                .map(|g| scope.spawn(|| g(rom).unwrap()))
                .collect();
            running.into_iter().map(|t| t.join().unwrap()).collect()
        });
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, render(&groups.concat())).unwrap();
    }
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
});

fn rom() -> Option<&'static [u8]> {
    ROM.as_deref()
}

fn by_id(rows: &[Value]) -> BTreeMap<&str, &Value> {
    let mut out = BTreeMap::new();
    for row in rows {
        let id = row["id"].as_str().unwrap();
        assert!(out.insert(id, row).is_none(), "duplicate id {id}");
    }
    out
}

fn field_differences(id: &str, got: &Value, want: &Value) -> Vec<String> {
    let (got, want) = (got.as_object().unwrap(), want.as_object().unwrap());
    let added = got.keys().filter(|k| !want.contains_key(*k));
    want.keys()
        .chain(added)
        .filter(|k| got.get(*k) != want.get(*k))
        .map(|k| {
            let show = |v: Option<&Value>| v.map_or("nothing".into(), Value::to_string);
            format!(
                "{id} {k}: got {}, want {}",
                show(got.get(k)),
                show(want.get(k))
            )
        })
        .collect()
}

fn differences(got: &[Value], want: &[Value]) -> Vec<String> {
    let (got_ids, want_ids) = (by_id(got), by_id(want));
    let mut out = Vec::new();
    for (id, want) in &want_ids {
        match got_ids.get(id) {
            Some(got) => out.extend(field_differences(id, got, want)),
            None => out.push(format!("{id}: missing")),
        }
    }
    out.extend(
        got_ids
            .keys()
            .filter(|k| !want_ids.contains_key(*k))
            .map(|k| format!("{k}: extra")),
    );
    if out.is_empty() && got != want {
        out.push("same records in another order".into());
    }
    out
}

fn check(group: fn(&[u8]) -> Sections) {
    let Some(rom) = rom() else { return };
    let mut report = String::new();
    for (section, rows) in group(rom).unwrap() {
        let got: Vec<Value> = rows
            .iter()
            .map(|r| serde_json::from_str(r).unwrap())
            .collect();
        assert!(!got.is_empty(), "{section} is empty");
        let bad = match GOLDEN[section].as_array() {
            Some(want) => differences(&got, want),
            None => vec!["section is missing".into()],
        };
        if !bad.is_empty() {
            let shown = bad[..bad.len().min(SHOWN_DIFFERENCES)].join("\n");
            report += &format!("{section}: {} differences\n{shown}\n", bad.len());
        }
    }
    assert!(report.is_empty(), "{report}");
}

macro_rules! groups {
    ($($module:ident::$name:ident),+ $(,)?) => {
        const GROUPS: &[fn(&[u8]) -> Sections] = &[$($module::$name),+];

        $(#[test]
        fn $name() {
            check($module::$name);
        })+
    };
}

groups!(
    placement::placement,
    scripts::rom_info,
    scripts::level_scripts,
    scripts::segments,
    scripts::mio0,
    scripts::behaviors,
    scripts::data_files,
    looks::looks,
    models::geo_layouts,
    models::models,
    models::moving_surfaces,
    models::water,
    textures::texture_codecs,
    textures::texture_editor,
    dumps::dumps,
    dumps::synthetic_dumps,
    edits::bulk_edits,
    edits::rom_variants,
    edits::choices,
    walls::invisible_walls,
    floors::floors,
    coins::coins,
    parameters::parameters,
);
