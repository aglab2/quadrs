//! Behavior scripts, behavior names and object combos vs the ORIGINAL C# BehaviorScripts/JSON loaders
//! (golden/behavior.tsv, from tools/oracle/behavior).

use crate::ctx::Ctx;
use quad64_core::Quad64CoreError;
use quad64_sm64::{
    BehaviorNames, ObjectCombos, RomDescriptor, RomRegion, SegmentBanks, behavior_names_file_name,
    object_combos_file_name, parse_behavior_script, parse_level_script_with,
};
use std::collections::{BTreeMap, BTreeSet};

const REGIONS: [(RomRegion, &str); 5] = [
    (RomRegion::NorthAmerica, "NA"),
    (RomRegion::Europe, "EU"),
    (RomRegion::Japan, "JP"),
    (RomRegion::JapanShindou, "JS"),
    (RomRegion::IQue, "IQ"),
];

fn region_name(region: RomRegion) -> &'static str {
    match region {
        RomRegion::NorthAmerica => "NORTH_AMERICA",
        RomRegion::Europe => "EUROPE",
        RomRegion::Japan => "JAPAN",
        RomRegion::JapanShindou => "JAPAN_SHINDOU",
        RomRegion::IQue => "CHINESE_IQUE",
    }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

fn esc_opt(s: &Option<String>) -> String {
    s.as_deref().map_or_else(|| "<null>".into(), esc)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

pub fn run(r: &mut Ctx) {
    r.section("behavior scripts, names and object combos vs original Quad64 BehaviorScripts/JSON");
    let Some(want) = r.golden("behavior") else {
        return;
    };
    let rom = match RomDescriptor::from_bytes(r.rom.clone()) {
        Ok(d) => d,
        Err(e) => {
            r.check("RomDescriptor::from_bytes", false, || e.to_string());
            return;
        }
    };

    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    got.insert(
        "region".into(),
        vec![
            region_name(rom.region).into(),
            object_combos_file_name(rom.region).into(),
            behavior_names_file_name(rom.region).into(),
        ],
    );

    let names = BehaviorNames::bundled();
    let mut behaviors: BTreeSet<u32> = BTreeSet::new();
    for (i, e) in names.entries().iter().enumerate() {
        got.insert(
            format!("name:{i:04}"),
            vec![format!("{:08X}", e.behavior), esc(&e.name)],
        );
        behaviors.insert(e.behavior);
    }
    for (region, tag) in REGIONS {
        let combos = ObjectCombos::bundled(region, &names);
        for (i, c) in combos.entries().iter().enumerate() {
            let mut row = vec![
                esc(&c.name),
                format!("{:02X}", c.model_id),
                format!("{:08X}", c.model_address),
                format!("{:08X}", c.behavior),
                esc(&c.behavior_name),
            ];
            row.extend(c.bp_names.iter().map(esc_opt));
            row.extend(c.bp_descriptions.iter().map(esc_opt));
            got.insert(format!("combo:{tag}:{i:04}"), row);
            if region == rom.region {
                behaviors.insert(c.behavior);
            }
        }
    }
    for b in [0x0000_0000u32, 0x13FF_FFFC, 0x1300_00AC, 0x1300_2250] {
        got.insert(
            format!("lookup:{b:08X}"),
            vec![esc(names.name_or_undefined(b))],
        );
    }

    let mut banks = match SegmentBanks::for_rom(&rom) {
        Ok(b) => b,
        Err(e) => {
            r.check("SegmentBanks::for_rom", false, || e.to_string());
            return;
        }
    };
    banks.clear_level();
    if let Err(e) = parse_level_script_with(&rom.data, &mut banks, 0x10, 0x15, 0) {
        r.check("level 0x10 script loads segment 0x13", false, || {
            e.to_string()
        });
        return;
    }
    let mut errors = 0usize;
    for b in behaviors {
        match parse_behavior_script(&banks, b) {
            Ok(script) => {
                for (i, c) in script.commands.iter().enumerate() {
                    got.insert(
                        format!("beh:{b:08X}:{i:04}"),
                        vec![
                            format!("{:08X}", c.seg_address),
                            format!("{:08X}", c.rom_address.unwrap_or(0xFFFF_FFFF)),
                            hex(&c.bytes),
                            esc(&c.description()),
                        ],
                    );
                }
            }
            Err(e) => {
                errors += 1;
                let kind = match e {
                    Quad64CoreError::UnmappedSegment { .. } => "NullReferenceException",
                    Quad64CoreError::OutOfBounds { .. } | Quad64CoreError::InvalidData(_) => {
                        "IndexOutOfRangeException"
                    }
                    _ => "Exception",
                };
                got.insert(format!("beh:{b:08X}:err"), vec![kind.into()]);
            }
        }
    }
    println!("       {errors} behavior scripts fail to parse (original throws on the same ones)");

    r.eq("row count", got.len(), want.len());
    let mismatches: Vec<String> = want
        .iter()
        .filter(|(k, v)| got.get(*k) != Some(*v))
        .map(|(k, v)| format!("{k}: got {:?}, want {v:?}", got.get(k)))
        .chain(
            got.keys()
                .filter(|k| !want.contains_key(*k))
                .map(|k| format!("{k}: extra")),
        )
        .take(10)
        .collect();
    r.check(
        "region file selection, behavior names, combos (all regions) and behavior script dumps match original",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );
}
