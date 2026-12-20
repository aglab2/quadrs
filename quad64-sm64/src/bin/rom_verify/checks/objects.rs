//! Levels/areas/objects: Rust parse_level vs the ORIGINAL C# level loading (golden/objects.tsv, from tools/oracle/objects).

use crate::ctx::Ctx;
use quad64_sm64::{LEVEL_IDS, PresetMacroEntry, RomDescriptor, SegmentBanks, parse_level};
use std::collections::BTreeMap;

fn addr(a: Option<u32>) -> String {
    a.map_or("N/A".into(), |a| format!("{a:08X}"))
}

fn preset_row(p: &PresetMacroEntry) -> Vec<String> {
    vec![
        format!("{:04X}", p.preset_id),
        format!("{:02X}", p.model_id),
        format!("{:08X}", p.behavior),
        format!("{:02X}", p.behavior_param1),
        format!("{:02X}", p.behavior_param2),
    ]
}

pub fn run(r: &mut Ctx) {
    r.section("levels/areas/objects vs original Quad64 LevelScripts/Level/Object3D");
    let Some(want) = r.golden("objects") else {
        return;
    };
    let rom = match RomDescriptor::from_bytes(r.rom.clone()) {
        Ok(d) => d,
        Err(e) => {
            r.check("RomDescriptor::from_bytes", false, || e.to_string());
            return;
        }
    };
    let mut banks = match SegmentBanks::for_rom(&rom) {
        Ok(b) => b,
        Err(e) => {
            r.check("SegmentBanks::for_rom", false, || e.to_string());
            return;
        }
    };

    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut errors = Vec::new();
    let mut macro_presets = Vec::new();
    for (name, id) in LEVEL_IDS {
        let level = match parse_level(&rom, &mut banks, id) {
            Ok(l) => l,
            Err(e) => {
                errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        got.insert(
            format!("{id:02X}"),
            vec![
                level.areas.len().to_string(),
                format!("{:02X}", level.current_area_id),
            ],
        );
        for (a, area) in level.areas.iter().enumerate() {
            got.insert(
                format!("{id:02X}:{a}"),
                vec![
                    format!("{:02X}", area.area_id),
                    format!("{:08X}", area.geo_layout),
                    area.objects.len().to_string(),
                    area.macro_objects.len().to_string(),
                    area.special_objects.len().to_string(),
                ],
            );
            for (i, o) in area.objects.iter().enumerate() {
                let d = &o.data;
                let mut row = vec![
                    addr(o.address),
                    format!("{:02X}", d.model_id),
                    format!("{:08X}", d.behavior),
                ];
                row.extend(d.behavior_params.iter().map(|b| format!("{b:02X}")));
                row.push(u8::from(d.all_acts).to_string());
                row.push(format!("{:02X}", d.act_mask()));
                row.extend(d.position.iter().chain(&d.rotation).map(i16::to_string));
                got.insert(format!("{id:02X}:{a}:O:{i}"), row);
            }
            for (i, o) in area.macro_objects.iter().enumerate() {
                let d = &o.data;
                let mut row = vec![
                    addr(o.address),
                    format!("{:04X}", o.preset_id),
                    format!("{:02X}", d.model_id),
                    format!("{:08X}", d.behavior),
                    format!("{:02X}", d.behavior_params[0]),
                    format!("{:02X}", d.behavior_params[1]),
                ];
                row.extend(d.position.iter().map(i16::to_string));
                row.push(d.rotation[1].to_string());
                got.insert(format!("{id:02X}:{a}:M:{i}"), row);
            }
            for (i, o) in area.special_objects.iter().enumerate() {
                let d = &o.data;
                let mut row = vec![
                    addr(o.address),
                    format!("{:04X}", o.preset_id),
                    o.length.to_string(),
                    format!("{:02X}", d.model_id),
                    format!("{:08X}", d.behavior),
                    format!("{:02X}", d.behavior_params[0]),
                    format!("{:02X}", d.behavior_params[1]),
                ];
                row.extend(d.position.iter().map(i16::to_string));
                row.push(d.rotation[1].to_string());
                got.insert(format!("{id:02X}:{a}:S:{i}"), row);
            }
        }
        for (tag, list) in [
            ("P8", &level.special_object_presets_8),
            ("P10", &level.special_object_presets_10),
            ("P12", &level.special_object_presets_12),
        ] {
            for (i, p) in list.iter().enumerate() {
                got.insert(format!("{id:02X}:{tag}:{i}"), preset_row(p));
            }
        }
        macro_presets = level.macro_object_presets;
    }
    for (i, p) in macro_presets.iter().enumerate() {
        got.insert(format!("MP:{i}"), preset_row(p));
    }

    r.check("every level parses", errors.is_empty(), || {
        errors.join("; ")
    });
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
        "areas, regular/macro/special objects and presets match original (address, model, behavior, params, acts, pos, rot)",
        mismatches.is_empty(),
        || mismatches.join("; "),
    );
}
