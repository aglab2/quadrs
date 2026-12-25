use crate::format::{Sections, hex_bytes, hex8, line, row, sha1_hex};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::export::{AreaRow, LevelRow, ObjectRow, WarpRow, object_kind, warp_kind};
use quad64_sm64::{PresetMacroEntry, RomSession};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
struct Rom {
    id: &'static str,
    sha1: String,
    size: usize,
    internal_name: String,
    game_code: String,
    crc1: String,
    crc2: String,
}

#[derive(Serialize)]
struct ActRow {
    id: String,
    without_acts: usize,
    acts: [usize; 6],
}

#[derive(Serialize)]
struct PresetRow {
    id: String,
    preset: String,
    model: String,
    behavior: String,
    params: String,
}

fn preset_row(id: String, p: &PresetMacroEntry) -> String {
    line(&PresetRow {
        id,
        preset: format!("{:04X}", p.preset_id),
        model: format!("{:02X}", p.model_id),
        behavior: hex8(p.behavior),
        params: hex_bytes(&[p.behavior_param1, p.behavior_param2]),
    })
}

pub fn placement(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let meta = session.metadata();
    let header = line(&Rom {
        id: "rom",
        sha1: sha1_hex(session.data()),
        size: meta.size,
        internal_name: meta.internal_name,
        game_code: meta.game_code,
        crc1: hex8(meta.crc1),
        crc2: hex8(meta.crc2),
    });
    let (mut levels, mut areas, mut objects, mut warps) = (vec![], vec![], vec![], vec![]);
    let mut acts = vec![];
    let mut behaviors = BTreeMap::<u32, usize>::new();
    let (mut macro_presets, mut special_presets) = (vec![], vec![]);
    for info in session.list_levels().to_vec() {
        let loaded = session.load_level(info.level_id)?;
        levels.push(line(&LevelRow::new(&info, loaded)));
    }
    for id in RETAIL_LEVELS {
        session.load_level(id)?;
        let loaded = session.level()?;
        areas.extend(AreaRow::all(loaded).map(|r| line(&r)));
        for area in &loaded.level.areas {
            let entries = session.list_objects(area.area_id)?;
            let in_act = |act| {
                let objects = entries.iter().map(|e| &e.object);
                objects.filter(|o| session.is_in_act(o, act)).count()
            };
            acts.push(line(&ActRow {
                id: format!("{id:02X}:{:02X}", area.area_id),
                without_acts: in_act(0),
                acts: [1, 2, 3, 4, 5, 6].map(in_act),
            }));
            for entry in entries {
                *behaviors.entry(entry.object.data().behavior).or_default() += 1;
                let kind = object_kind(entry.id.kind);
                let key = format!("{id:02X}:{:02X}:{kind}:{:03}", area.area_id, entry.id.index);
                let name = session.object_name(entry.object.data()).unwrap();
                let ground = area.collision.drop_to_ground(entry.object.data().position);
                objects.push(line(&ObjectRow {
                    rom: Some(entry.object.address().map(hex8)),
                    ground: Some(ground),
                    ..ObjectRow::new(key, &entry.object, name)
                }));
            }
        }
        for area in &loaded.warps {
            for entry in session.list_warps(area.area_id)? {
                let kind = warp_kind(entry.id.kind);
                let key = format!("{id:02X}:{:02X}:{kind}:{:02}", area.area_id, entry.id.index);
                let name = session.warp_name(&entry.warp);
                warps.push(line(&WarpRow {
                    rom: Some(entry.warp.address().map(hex8)),
                    ..WarpRow::new(key, &entry.warp, name)
                }));
            }
        }
        let level = &loaded.level;
        for (length, presets) in [
            (8, &level.special_object_presets_8),
            (10, &level.special_object_presets_10),
            (12, &level.special_object_presets_12),
        ] {
            special_presets.extend(
                presets
                    .iter()
                    .enumerate()
                    .map(|(i, p)| preset_row(format!("{id:02X}:special{length:02}:{i:03}"), p)),
            );
        }
        macro_presets = level
            .macro_object_presets
            .iter()
            .enumerate()
            .map(|(i, p)| preset_row(format!("macro:{i:03}"), p))
            .collect();
    }
    let categories = behaviors
        .into_iter()
        .map(|(behavior, objects)| {
            row! {
                "id": hex8(behavior),
                "category": session.object_category(behavior).label(),
                "objects": objects,
            }
        })
        .collect();
    Ok(vec![
        ("rom", vec![header]),
        ("levels", levels),
        ("areas", areas),
        ("objects", objects),
        ("objects_in_acts", acts),
        ("object_categories", categories),
        ("warps", warps),
        ("macro_presets", macro_presets),
        ("special_presets", special_presets),
    ])
}
