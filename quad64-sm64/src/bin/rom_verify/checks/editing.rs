//! Object names, combo/preset choices, combo/preset replacement and collision vs the ORIGINAL C# code
//! (golden/editing.tsv, from tools/oracle/editing).

use crate::ctx::{Ctx, sha1_hex};
use quad64_sm64::{
    CollisionMap, LEVEL_IDS, LevelObject, ObjectKind, RomSession, RomWrite, ServiceResult,
};
use std::collections::BTreeMap;

const KINDS: [(ObjectKind, &str); 3] = [
    (ObjectKind::Regular, "O"),
    (ObjectKind::Macro, "M"),
    (ObjectKind::Special, "S"),
];

const GROUPS: [(&str, &str); 10] = [
    ("name", "object names match original"),
    ("combo", "object combos available per level match original"),
    ("macro", "macro preset list matches original"),
    ("special8", "8-byte special preset list matches original"),
    ("special10", "10-byte special preset list matches original"),
    ("special12", "12-byte special preset list matches original"),
    ("col", "collision maps match original"),
    (
        "drop",
        "every object dropped to the ground lands where the original puts it",
    ),
    (
        "replaced",
        "ROM after replacing every regular object matches original",
    ),
    (
        "encoded",
        "objects encoded after combo/preset replacement match original",
    ),
];

type Rows = BTreeMap<String, Vec<String>>;

fn collision_sha1(map: &CollisionMap) -> String {
    let mut bytes = Vec::new();
    for v in map.vertices.iter().flatten() {
        bytes.extend_from_slice(&v.to_be_bytes());
    }
    for s in &map.surfaces {
        bytes.extend_from_slice(&(s.indices.len() as u32).to_be_bytes());
        for i in s.indices.iter().flatten() {
            bytes.extend_from_slice(&u32::from(*i).to_be_bytes());
        }
    }
    sha1_hex(&bytes)
}

fn replace(session: &RomSession, object: &mut LevelObject, k: usize) -> ServiceResult<bool> {
    let level = session.level()?;
    let combos = session.object_combos();
    let choices = match object {
        LevelObject::Regular(o) => {
            let list = level.available_combos(combos);
            o.apply_combo(list[k % list.len()]);
            return Ok(true);
        }
        LevelObject::Macro(_) => level.macro_preset_choices(combos),
        LevelObject::Special(o) => level.special_preset_choices(combos, o.length),
    };
    if choices.is_empty() {
        return Ok(false);
    }
    Ok(object.apply_preset(&choices[k % choices.len()].preset))
}

fn encode(object: &LevelObject) -> [u8; 24] {
    let mut out = [0u8; 24];
    let patch = match *object {
        LevelObject::Regular(mut o) => {
            o.address = Some(0);
            o.patch_verbatim()
        }
        LevelObject::Macro(mut o) => {
            o.address = Some(0);
            o.patch_verbatim()
        }
        LevelObject::Special(mut o) => {
            o.address = Some(0);
            o.patch_verbatim()
        }
    };
    if let Some(p) = patch {
        let start = p.address as usize;
        out[start..start + p.bytes.len()].copy_from_slice(&p.bytes);
    }
    out
}

fn rows(rom: &[u8]) -> ServiceResult<Rows> {
    let mut out = Rows::new();
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut edited = RomSession::from_bytes(rom.to_vec())?;
    let mut count = [0usize; 3];
    let mut encoded: [Vec<u8>; 3] = Default::default();
    for (_, id) in LEVEL_IDS {
        session.load_level(id)?;
        edited.load_level(id)?;
        let level = session.level()?;
        let combos = session.object_combos();
        for (n, c) in level.available_combos(combos).iter().enumerate() {
            out.insert(
                format!("combo:{id:02X}:{n:03}"),
                vec![
                    c.name.clone(),
                    format!("{:02X}", c.model_id),
                    format!("{:08X}", c.model_address),
                    format!("{:08X}", c.behavior),
                ],
            );
        }
        for (key, list) in [
            ("macro", level.macro_preset_choices(combos)),
            ("special8", level.special_preset_choices(combos, 8)),
            ("special10", level.special_preset_choices(combos, 10)),
            ("special12", level.special_preset_choices(combos, 12)),
        ] {
            for (n, choice) in list.into_iter().enumerate() {
                out.insert(format!("{key}:{id:02X}:{n:03}"), vec![choice.label]);
            }
        }
        for area in &level.level.areas {
            let map = &area.collision;
            out.insert(
                format!("col:{id:02X}:{:02X}", area.area_id),
                vec![
                    map.vertices.len().to_string(),
                    map.surfaces.len().to_string(),
                    map.triangle_count().to_string(),
                    collision_sha1(map),
                ],
            );
            for entry in session.list_objects(area.area_id)? {
                let l = KINDS
                    .iter()
                    .position(|(k, _)| *k == entry.id.kind)
                    .unwrap_or_default();
                let key = format!(
                    "{id:02X}:{:02X}:{}:{}",
                    area.area_id, KINDS[l].1, entry.id.index
                );
                let data = entry.object.data();
                out.insert(format!("name:{key}"), vec![level.object_name(combos, data)]);
                out.insert(
                    format!("drop:{key}"),
                    vec![map.drop_to_ground(data.position).to_string()],
                );
                let mut object = entry.object;
                if !replace(&session, &mut object, count[l])? {
                    continue;
                }
                count[l] += 1;
                if entry.id.kind == ObjectKind::Regular && !object.is_read_only() {
                    edited.edit_object(entry.id, object)?;
                }
                encoded[l].extend_from_slice(&encode(&object));
            }
        }
    }
    out.insert("replaced:O".into(), vec![sha1_hex(edited.data())]);
    for (l, (_, name)) in KINDS.iter().enumerate() {
        out.insert(
            format!("encoded:{name}"),
            vec![count[l].to_string(), sha1_hex(&encoded[l])],
        );
    }
    Ok(out)
}

pub fn run(r: &mut Ctx) {
    r.section("object editing: names, presets, replacement and collision vs original Quad64");
    let Some(want) = r.golden("editing") else {
        return;
    };
    let got = match rows(&r.rom) {
        Ok(rows) => rows,
        Err(e) => {
            r.check("editing rows build", false, || e.to_string());
            return;
        }
    };
    for (group, name) in GROUPS {
        let prefix = format!("{group}:");
        let of = |rows: &'_ Rows| -> Rows {
            rows.iter()
                .filter(|(k, _)| k.starts_with(&prefix))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        };
        let (w, g) = (of(&want), of(&got));
        let bad: Vec<String> = w
            .keys()
            .chain(g.keys().filter(|k| !w.contains_key(*k)))
            .filter(|k| w.get(*k) != g.get(*k))
            .take(8)
            .map(|k| format!("{k}: got {:?}, want {:?}", g.get(k), w.get(k)))
            .collect();
        r.check(name, !w.is_empty() && bad.is_empty(), || bad.join("; "));
    }
}
