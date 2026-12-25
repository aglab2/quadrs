use crate::format::{Sections, hex_bytes, hex8, line, row, sha1_hex};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::{LevelObject, LevelWarp, ObjectKind, PresetMacroEntry, RomSession, WarpKind};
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
struct LevelRow {
    id: String,
    areas: usize,
    current_area: String,
    course: Option<u8>,
    label: String,
}

#[derive(Serialize)]
struct AreaRow {
    id: String,
    geo_layout: String,
    regular: usize,
    #[serde(rename = "macro")]
    macros: usize,
    special: usize,
}

#[derive(Serialize)]
struct ActRow {
    id: String,
    without_acts: usize,
    acts: [usize; 6],
}

#[derive(Serialize)]
struct ObjectRow {
    id: String,
    rom: Option<String>,
    model: String,
    behavior: String,
    params: String,
    pos: [i16; 3],
    rot: [i16; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    acts: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    all_acts: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    length: Option<u8>,
    ground: i16,
    name: String,
}

#[derive(Serialize)]
struct WarpRow {
    id: String,
    rom: Option<String>,
    from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    to_level: Option<String>,
    to_area: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    to_warp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    teleport: Option<[i32; 3]>,
    name: String,
}

#[derive(Serialize)]
struct PresetRow {
    id: String,
    preset: String,
    model: String,
    behavior: String,
    params: String,
}

pub fn object_kind(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Regular => "regular",
        ObjectKind::Macro => "macro",
        ObjectKind::Special => "special",
    }
}

pub fn warp_kind(kind: WarpKind) -> &'static str {
    match kind {
        WarpKind::Normal => "warp",
        WarpKind::Painting => "painting",
        WarpKind::Instant => "instant",
    }
}

fn object_row(id: String, object: &LevelObject, ground: i16, name: String) -> ObjectRow {
    let d = object.data();
    let regular = matches!(object, LevelObject::Regular(_));
    ObjectRow {
        id,
        rom: object.address().map(hex8),
        model: format!("{:02X}", d.model_id),
        behavior: hex8(d.behavior),
        params: hex_bytes(&d.behavior_params),
        pos: d.position,
        rot: d.rotation,
        acts: regular.then(|| format!("{:02X}", d.act_mask())),
        all_acts: regular.then_some(d.all_acts),
        preset: object.preset_id().map(|p| format!("{p:04X}")),
        length: match object {
            LevelObject::Special(o) => Some(o.length),
            _ => None,
        },
        ground,
        name,
    }
}

fn warp_row(id: String, warp: &LevelWarp, name: String) -> WarpRow {
    let hex = |v: u8| format!("{v:02X}");
    let rom = warp.address().map(hex8);
    let placed = |from, level, area, to_warp, name| WarpRow {
        id: id.clone(),
        rom: rom.clone(),
        from: hex(from),
        to_level: Some(hex(level)),
        to_area: hex(area),
        to_warp: Some(hex(to_warp)),
        teleport: None,
        name,
    };
    match warp {
        LevelWarp::Normal(w) => placed(w.from_id, w.to_level, w.to_area, w.to_warp_id, name),
        LevelWarp::Painting(w) => placed(w.from_id, w.to_level, w.to_area, w.to_warp_id, name),
        LevelWarp::Instant(w) => WarpRow {
            id: id.clone(),
            rom: rom.clone(),
            from: hex(w.trigger_id),
            to_level: None,
            to_area: hex(w.to_area),
            to_warp: None,
            teleport: Some(w.teleport),
            name,
        },
    }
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
        levels.push(line(&LevelRow {
            id: format!("{:02X}", info.level_id),
            areas: loaded.level.areas.len(),
            current_area: format!("{:02X}", loaded.current_area_id()),
            course: info.course,
            label: info.label(),
        }));
    }
    for id in RETAIL_LEVELS {
        session.load_level(id)?;
        let loaded = session.level()?;
        for area in &loaded.level.areas {
            areas.push(line(&AreaRow {
                id: format!("{id:02X}:{:02X}", area.area_id),
                geo_layout: hex8(area.geo_layout),
                regular: area.objects.len(),
                macros: area.macro_objects.len(),
                special: area.special_objects.len(),
            }));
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
                objects.push(line(&object_row(key, &entry.object, ground, name)));
            }
        }
        for area in &loaded.warps {
            for entry in session.list_warps(area.area_id)? {
                let kind = warp_kind(entry.id.kind);
                let key = format!("{id:02X}:{:02X}:{kind}:{:02}", area.area_id, entry.id.index);
                warps.push(line(&warp_row(
                    key,
                    &entry.warp,
                    session.warp_name(&entry.warp),
                )));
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
