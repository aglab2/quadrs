mod snapshot;

use quad64_sm64::{AreaWarps, LEVEL_IDS, RomDescriptor, parse_level_warps};
use serde_json::Value;
use snapshot::{Section, render, rom_sha1, snapshot};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;

const US_SHA1: &str = "9bef1128717f958171a4afac3ed78ee2bb4e86ce";
const ROMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ROMs");

const EDITED_WARPS_SHA1: &str = "38b9e8886d720821342c4e9a43ba59c261b406df";

struct Golden {
    rom: Vec<u8>,
    got: Vec<Section>,
    want: Value,
}

static US: LazyLock<Option<Golden>> = LazyLock::new(|| {
    let custom = std::env::var_os("QUAD64_ROM").map(PathBuf::from);
    let required = custom.is_some();
    let path = custom.unwrap_or_else(|| PathBuf::from(ROMS).join("baserom.us.z64"));
    if !required && !path.exists() {
        eprintln!("skipping: no {}", path.display());
        return None;
    }
    let rom = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        rom_sha1(&rom),
        US_SHA1,
        "{} is not US retail",
        path.display()
    );
    let got = snapshot(rom.clone()).unwrap();
    let json = PathBuf::from(ROMS).join("golden/us.json");
    if std::env::var_os("QUAD64_BLESS").is_some() {
        fs::create_dir_all(json.parent().unwrap()).unwrap();
        fs::write(&json, render(&got)).unwrap();
    }
    let text = fs::read_to_string(&json).unwrap_or_else(|e| panic!("{}: {e}", json.display()));
    let want = serde_json::from_str(&text).unwrap();
    Some(Golden { rom, got, want })
});

fn by_id(rows: impl IntoIterator<Item = Value>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for row in rows {
        let id = row["id"].as_str().unwrap().to_string();
        assert!(out.insert(id.clone(), row).is_none(), "duplicate id {id}");
    }
    out
}

fn differences(id: &str, got: &Value, want: &Value) -> Vec<String> {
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

fn check(section: &str) {
    let Some(golden) = US.as_ref() else { return };
    let (_, rows) = golden.got.iter().find(|(n, _)| *n == section).unwrap();
    let got = by_id(rows.iter().map(|r| serde_json::from_str(r).unwrap()));
    let want = by_id(golden.want[section].as_array().unwrap().iter().cloned());
    let mut bad = Vec::new();
    for (id, want) in &want {
        match got.get(id) {
            Some(got) => bad.extend(differences(id, got, want)),
            None => bad.push(format!("{id}: missing")),
        }
    }
    bad.extend(
        got.keys()
            .filter(|k| !want.contains_key(*k))
            .map(|k| format!("{k}: extra")),
    );
    assert!(
        bad.is_empty(),
        "{section}: {} differences\n{}",
        bad.len(),
        bad[..bad.len().min(20)].join("\n")
    );
}

macro_rules! sections {
    ($($name:ident),+) => {
        $(#[test]
        fn $name() {
            check(stringify!($name));
        })+
    };
}

sections!(
    rom,
    levels,
    areas,
    objects,
    warps,
    macro_presets,
    special_presets
);

fn edit_warps(area: &mut AreaWarps) {
    for w in &mut area.warps {
        w.from_id ^= 0xA5;
        w.to_level ^= 0x3C;
        w.to_area ^= 0x0F;
        w.to_warp_id ^= 0x5A;
    }
    for w in &mut area.painting_warps {
        w.from_id ^= 0xA5;
        w.to_level ^= 0x3C;
        w.to_area ^= 0x0F;
        w.to_warp_id ^= 0x5A;
    }
    for w in &mut area.instant_warps {
        w.trigger_id ^= 0xA5;
        w.to_area ^= 0x0F;
        w.teleport[0] ^= 0x1234;
        w.teleport[1] = (w.teleport[1] as i16 ^ 0x8001u16 as i16).into();
        w.teleport[2] ^= 0x7F7F;
    }
}

#[test]
fn warps_write_back() {
    let Some(golden) = US.as_ref() else { return };
    let rom = RomDescriptor::from_bytes(golden.rom.clone()).unwrap();
    let (mut same, mut edited) = (rom.data.clone(), rom.data.clone());
    for (_, id) in LEVEL_IDS {
        for mut area in parse_level_warps(&rom, id).unwrap() {
            area.write_to(&mut same).unwrap();
            edit_warps(&mut area);
            area.write_to(&mut edited).unwrap();
        }
    }
    assert!(same == rom.data);
    assert_eq!(rom_sha1(&edited), EDITED_WARPS_SHA1);
}
