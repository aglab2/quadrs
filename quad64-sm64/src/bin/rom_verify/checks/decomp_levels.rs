//! Levels of the HackerSM64 decomp ROM vs its C sources (golden/decomp.tsv, from tools/oracle/decomp).

use super::decomp_service::level_ids;
use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    Area, AreaWarps, CommandKind, Level, ObjectData, RomDescriptor, RomSession, RomWrite,
    SegmentBanks, parse_level, warps_from_script,
};
use std::collections::BTreeMap;

fn open_level(rom: &RomDescriptor, id: u16) -> quad64_core::Result<Level> {
    parse_level(rom, &mut SegmentBanks::for_rom(rom)?, id)
}

fn digest(rows: Vec<String>) -> [String; 2] {
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    [rows.len().to_string(), sha1_hex(text.as_bytes())]
}

fn hex16(values: &[i16]) -> String {
    let parts: Vec<String> = values
        .iter()
        .map(|v| format!("{:04X}", *v as u16))
        .collect();
    parts.join(" ")
}

fn placed(preset_id: u16, d: &ObjectData) -> String {
    format!(
        "{preset_id} {:04X} {:08X} {}",
        d.model_id,
        d.behavior,
        hex16(&d.position)
    )
}

fn models(level: &Level) -> [String; 2] {
    let mut table = BTreeMap::new();
    for node in level.script.flatten() {
        match node.command.kind {
            CommandKind::LoadModelFromGeo { model, geo_layout } => table.insert(model, geo_layout),
            CommandKind::LoadModelFromDl {
                model,
                display_list,
            } => table.insert(model, display_list),
            _ => None,
        };
    }
    digest(
        table
            .iter()
            .map(|(m, a)| format!("{m:04X} {a:08X}"))
            .collect(),
    )
}

fn area_row(area: &Area, warps: Option<&AreaWarps>) -> Vec<String> {
    let mut row = vec![format!("{:08X}", area.geo_layout)];
    let objects = area.objects.iter().map(|o| {
        let d = &o.data;
        format!(
            "{:02X} {:04X} {} {} {:08X} {:08X}",
            d.act_mask(),
            d.model_id,
            hex16(&d.position),
            hex16(&d.rotation),
            u32::from_be_bytes(d.behavior_params),
            d.behavior
        )
    });
    row.extend(digest(objects.collect()));
    let macros = area.macro_objects.iter();
    row.extend(digest(
        macros.map(|o| placed(o.preset_id, &o.data)).collect(),
    ));
    let specials = area.special_objects.iter();
    row.extend(digest(
        specials.map(|o| placed(o.preset_id, &o.data)).collect(),
    ));
    let mut lines = Vec::new();
    if let Some(w) = warps {
        lines.extend(w.warps.iter().map(|w| {
            let ids = [w.from_id, w.to_level, w.to_area, w.to_warp_id];
            format!("W {} {} {} {}", ids[0], ids[1], ids[2], ids[3])
        }));
        lines.extend(w.painting_warps.iter().map(|w| {
            let ids = [w.from_id, w.to_level, w.to_area, w.to_warp_id];
            format!("P {} {} {} {}", ids[0], ids[1], ids[2], ids[3])
        }));
        lines.extend(w.instant_warps.iter().map(|w| {
            let [x, y, z] = w.teleport;
            format!("I {} {} {x} {y} {z}", w.trigger_id, w.to_area)
        }));
    }
    lines.sort();
    row.extend(digest(lines));
    let c = &area.collision;
    row.extend(digest(c.vertices.iter().map(|v| hex16(v)).collect()));
    let triangles = c.surfaces.iter().flat_map(|s| {
        s.indices
            .iter()
            .map(move |t| format!("{} {} {} {}", s.kind, t[0], t[1], t[2]))
    });
    row.extend(digest(triangles.collect()));
    row
}

pub fn run(r: &mut Ctx) {
    r.section("decomp ROM levels vs HackerSM64 sources");
    let Some(rom) = r.decomp_rom() else { return };
    let Some(want) = r.golden("decomp") else {
        return;
    };
    let want: BTreeMap<String, Vec<String>> = want
        .into_iter()
        .filter(|(k, _)| k.starts_with("level:") || k.starts_with("area:"))
        .map(|(k, mut row)| {
            if k.starts_with("level:") {
                row.remove(0);
            }
            (k, row)
        })
        .collect();
    let desc = match RomDescriptor::from_bytes(rom.clone()) {
        Ok(d) => d,
        Err(e) => return r.check("open ROM", false, || e.to_string()),
    };
    let ids = match RomSession::from_bytes(rom.clone()) {
        Ok(s) => level_ids(&s),
        Err(e) => return r.check("open ROM", false, || e.to_string()),
    };
    let mut got = BTreeMap::new();
    let mut rewritten = rom.clone();
    let mut errors = Vec::new();
    let mut edits = 0;
    let mut bad_edits = Vec::new();
    for id in ids {
        let parsed =
            open_level(&desc, id).and_then(|l| warps_from_script(&l.script).map(|w| (l, w)));
        let (level, warps) = match parsed {
            Ok(found) => found,
            Err(e) => {
                errors.push(format!("{id:02X}: {e}"));
                continue;
            }
        };
        let ids: Vec<String> = level
            .areas
            .iter()
            .map(|a| format!("{:02X}", a.area_id))
            .collect();
        let mut row = vec![ids.join(",")];
        row.extend(models(&level));
        got.insert(format!("level:{id:02X}"), row);
        for area in &level.areas {
            let warps = warps.iter().find(|w| w.area_id == area.area_id);
            got.insert(
                format!("area:{id:02X}:{:02X}", area.area_id),
                area_row(area, warps),
            );
            let mut write = |item: &dyn Fn(&mut [u8]) -> quad64_core::Result<bool>| {
                if let Err(e) = item(&mut rewritten) {
                    errors.push(format!("{id:02X}: {e}"));
                }
            };
            for o in &area.objects {
                write(&|rom| o.write_rom(rom));
            }
            for o in &area.macro_objects {
                write(&|rom| o.write_rom(rom));
            }
            for o in &area.special_objects {
                write(&|rom| o.write_rom(rom));
            }
            for w in warps.iter().flat_map(|w| &w.instant_warps) {
                write(&|rom| w.write_rom(rom));
            }
        }
        let mut edited = rom.clone();
        let mut expected = level.areas.clone();
        for o in expected.iter_mut().flat_map(|a| &mut a.objects) {
            o.data.model_id = o.data.model_id.wrapping_mul(3) ^ 0x1234;
            o.data.position[1] ^= 0x0101;
            o.data.set_act_mask(0x15);
            edits += 1;
            if let Err(e) = o.write_rom(&mut edited) {
                errors.push(format!("{id:02X}: {e}"));
            }
        }
        let reread = RomDescriptor::from_bytes(edited).and_then(|d| open_level(&d, id));
        let same = reread.is_ok_and(|l| {
            l.areas
                .iter()
                .zip(&expected)
                .all(|(a, b)| a.objects == b.objects)
        });
        if !same {
            bad_edits.push(format!("{id:02X}"));
        }
    }
    r.check("every level parses", errors.is_empty(), || {
        errors.join("; ")
    });
    r.eq(
        "levels and areas",
        got.keys().collect::<Vec<_>>(),
        want.keys().collect(),
    );
    let bad: Vec<String> = want
        .iter()
        .filter(|(k, row)| got.get(*k) != Some(row))
        .map(|(k, row)| format!("{k}: got {:?}, want {row:?}", got.get(k)))
        .collect();
    r.check(
        "models, objects, macros, specials, warps and collision match the sources",
        bad.is_empty(),
        || bad.join("\n       "),
    );
    r.check(
        "writing unchanged objects and instant warps keeps the ROM",
        rewritten == rom,
        || "bytes changed".into(),
    );
    r.check(
        &format!("{edits} objects keep edited 16-bit models, acts and positions"),
        bad_edits.is_empty() && edits > 0,
        || bad_edits.join(","),
    );
}
