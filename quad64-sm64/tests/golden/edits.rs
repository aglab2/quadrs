use crate::cases::{
    EXTRA_LEVEL, EditPick, Item, KINDS, PICKS, RETARGETED_LEVEL, VARIANTS, encoded_at_zero,
    item_address, known_edit, patch_at_zero, read_item, variant, write_item,
};
use crate::format::{Failure, Rows, Sections, hex, hex2, hex8, lines_sha1, row, sha1_hex};
use crate::levels::RETAIL_LEVELS;
use quad64_sm64::export::object_kind;
use quad64_sm64::{
    CollisionMap, InstantWarp, LevelObject, LevelWarp, ObjectData, ObjectKind, RomSession,
    RomWrite, ServiceError, ServiceResult,
};

const VARIANT_LEVELS: [u16; 8] = [
    0x09,
    0x10,
    RETARGETED_LEVEL,
    EXTRA_LEVEL,
    0x01,
    0x03,
    0x25,
    0xFF,
];
const FAKE_LEVEL: u16 = 0x09;
const FAKE_SEGMENT: u8 = 0x07;

fn mutate_common(d: &mut ObjectData) {
    d.model_id ^= 0x5A;
    d.position[0] ^= 0x1234;
    d.position[1] ^= 0x8001u16 as i16;
    d.position[2] ^= 0x0F0F;
    for (b, x) in d.behavior_params.iter_mut().zip([0x11, 0x22, 0x33, 0x44]) {
        *b ^= x;
    }
    d.behavior ^= 0x00AB_CDEF;
}

fn mutate_placed(preset_id: &mut u16, d: &mut ObjectData, k: usize) {
    *preset_id = (*preset_id ^ (k as u16 & 0x3F)) & 0x1FF;
    d.rotation[1] ^= if k.is_multiple_of(2) {
        0x8123u16 as i16
    } else {
        (0x0101 + k % 97) as i16
    };
    mutate_common(d);
}

pub fn mutate_object(object: &mut LevelObject, k: usize) {
    match object {
        LevelObject::Regular(o) => {
            let d = &mut o.data;
            if k.is_multiple_of(5) {
                d.set_all_acts(true);
            } else {
                d.set_act_mask(((d.act_mask() as usize ^ (k * 7)) & 0x3F) as u8);
            }
            d.rotation[0] ^= 0x2222;
            d.rotation[1] ^= 0x4444;
            d.rotation[2] ^= 0x1111;
            mutate_common(d);
        }
        LevelObject::Macro(o) => mutate_placed(&mut o.preset_id, &mut o.data, k),
        LevelObject::Special(o) => mutate_placed(&mut o.preset_id, &mut o.data, k),
    }
}

pub fn mutate_ids(ids: [&mut u8; 4]) {
    for (id, mask) in ids.into_iter().zip([0xA5, 0x3C, 0x0F, 0x5A]) {
        *id ^= mask;
    }
}

pub fn mutate_instant(w: &mut InstantWarp) {
    w.trigger_id ^= 0xA5;
    w.to_area ^= 0x0F;
    w.teleport[0] ^= 0x1234;
    w.teleport[1] = (w.teleport[1] as i16 ^ 0x8001u16 as i16).into();
    w.teleport[2] ^= 0x7F7F;
}

fn mutate_warp(warp: &mut LevelWarp) {
    match warp {
        LevelWarp::Normal(w) => mutate_ids([
            &mut w.from_id,
            &mut w.to_level,
            &mut w.to_area,
            &mut w.to_warp_id,
        ]),
        LevelWarp::Painting(w) => mutate_ids([
            &mut w.from_id,
            &mut w.to_level,
            &mut w.to_area,
            &mut w.to_warp_id,
        ]),
        LevelWarp::Instant(w) => mutate_instant(w),
    }
}

pub struct Mutation {
    pub level: u16,
    pub before: Item,
    pub after: Item,
}

impl Mutation {
    pub fn kind(&self) -> usize {
        match &self.before {
            Item::Object(id, _) => id.kind as usize,
            Item::Warp(id, _) => 3 + id.kind as usize,
        }
    }
}

pub fn mutations(session: &mut RomSession) -> ServiceResult<Vec<Mutation>> {
    let mut out = Vec::new();
    let mut counter = [0usize; 3];
    for level in RETAIL_LEVELS {
        session.load_level(level)?;
        let loaded = session.level()?;
        for area in loaded.area_ids() {
            for e in session.list_objects(area)? {
                let k = &mut counter[e.id.kind as usize];
                let mut object = e.object;
                mutate_object(&mut object, *k);
                *k += 1;
                out.push(Mutation {
                    level,
                    before: Item::Object(e.id, e.object),
                    after: Item::Object(e.id, object),
                });
            }
        }
        for area in &loaded.warps {
            for e in session.list_warps(area.area_id)? {
                let mut warp = e.warp;
                mutate_warp(&mut warp);
                out.push(Mutation {
                    level,
                    before: Item::Warp(e.id, e.warp),
                    after: Item::Warp(e.id, warp),
                });
            }
        }
    }
    Ok(out)
}

fn writer(item: &Item) -> &dyn WriteVerbatim {
    match item {
        Item::Object(_, LevelObject::Regular(o)) => o,
        Item::Object(_, LevelObject::Macro(o)) => o,
        Item::Object(_, LevelObject::Special(o)) => o,
        Item::Warp(_, LevelWarp::Normal(w)) => w,
        Item::Warp(_, LevelWarp::Painting(w)) => w,
        Item::Warp(_, LevelWarp::Instant(w)) => w,
    }
}

pub trait WriteVerbatim {
    fn verbatim(&self, rom: &mut Vec<u8>) -> quad64_core::Result<()>;
    fn lossless(&self, rom: &mut Vec<u8>) -> quad64_core::Result<()>;
}

impl<T: RomWrite> WriteVerbatim for T {
    fn verbatim(&self, rom: &mut Vec<u8>) -> quad64_core::Result<()> {
        self.patch_verbatim().map_or(Ok(()), |p| p.apply(rom))
    }

    fn lossless(&self, rom: &mut Vec<u8>) -> quad64_core::Result<()> {
        self.write_rom(rom).map(drop)
    }
}

pub fn write_verbatim(item: &Item, rom: &mut Vec<u8>) -> quad64_core::Result<()> {
    writer(item).verbatim(rom)
}

pub fn write_lossless(item: &Item, rom: &mut Vec<u8>) -> quad64_core::Result<()> {
    writer(item).lossless(rom)
}

pub fn bulk_edits(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mutations = mutations(&mut session)?;
    let mut encodings = Rows::new();
    let mut edits = Rows::new();
    let mut everything = rom.to_vec();
    let mut unedited = rom.to_vec();
    for (k, kind) in KINDS.iter().enumerate() {
        let mut edited = rom.to_vec();
        let mut written = 0;
        for m in mutations.iter().filter(|m| m.kind() == k) {
            write_verbatim(&m.before, &mut unedited)?;
            write_verbatim(&m.after, &mut edited)?;
            written += usize::from(item_address(&m.before).is_some());
        }
        edits.push(row! {
            "id": format!("all_{kind}"),
            "written": written,
            "rom_sha1": sha1_hex(&edited),
        });
    }
    for m in &mutations {
        write_verbatim(&m.after, &mut everything)?;
        if let (Item::Object(id, before), Item::Object(_, after)) = (m.before, m.after) {
            encodings.push(row! {
                "id": format!(
                    "{:02X}:{:02X}:{}:{:03}",
                    m.level, id.area_id, object_kind(id.kind), id.index
                ),
                "before": encoded_at_zero(before),
                "after": encoded_at_zero(after),
            });
        }
    }
    let changed = everything.iter().zip(rom).filter(|(a, b)| a != b).count();
    edits.push(row! {
        "id": "everything",
        "changed_bytes": changed,
        "rom_sha1": sha1_hex(&everything),
    });
    edits.push(row! { "id": "written_back_unedited", "rom_sha1": sha1_hex(&unedited) });
    Ok(vec![("object_encodings", encodings), ("bulk_edits", edits)])
}

fn single_edit(rom: &[u8], pick: &EditPick) -> Result<String, Failure> {
    let EditPick {
        kind,
        variant,
        level,
        area,
    } = *pick;
    let mut s = RomSession::from_bytes(rom.to_vec())?;
    s.load_level(level)?;
    let original = read_item(&s, kind, area, 0)?;
    let edited = known_edit(original);
    let at = item_address(&original);
    match write_item(&mut s, edited) {
        Ok(()) if at.is_some() => {}
        Err(ServiceError::ReadOnly) if at.is_none() => {}
        other => return Err(format!("{kind}:{variant} at {at:X?}: {other:?}").into()),
    }
    let changes: Vec<String> = rom
        .iter()
        .zip(s.data())
        .enumerate()
        .filter(|(_, (old, new))| old != new)
        .map(|(i, (old, new))| format!("{i:08X}: {old:02X} -> {new:02X}"))
        .collect();
    Ok(row! {
        "id": format!("{variant}:{kind}"),
        "item": format!("{level:02X}:{area:02X}:{kind}:0"),
        "rom": at.map(hex8),
        "encoded": match edited {
            Item::Object(_, o) => Some(encoded_at_zero(o)),
            Item::Warp(..) => None,
        },
        "rom_sha1": sha1_hex(s.data()),
        "changes": changes,
    })
}

fn variant_level(s: &mut RomSession, name: &str, id: u16) -> ServiceResult<String> {
    s.load_level(id)?;
    let lines: Vec<String> = s
        .dump_levelscript()?
        .entries
        .iter()
        .map(|e| {
            let rom = e.rom_address.unwrap_or(u32::MAX);
            format!("{:08X}\t{rom:08X}\t{}", e.seg_address, hex(&e.bytes))
        })
        .collect();
    let areas = &s.level()?.level.areas;
    let counts = areas.iter().map(|a| {
        let (o, m, s) = (&a.objects, &a.macro_objects, &a.special_objects);
        format!("{}/{}/{}", o.len(), m.len(), s.len())
    });
    Ok(row! {
        "id": format!("{name}:{id:02X}"),
        "areas": areas.iter().map(|a| hex2(a.area_id)).collect::<Vec<_>>(),
        "commands": lines.len(),
        "commands_sha1": lines_sha1(&lines),
        "regular_macro_special": counts.collect::<Vec<_>>(),
    })
}

pub fn rom_variants(us: &[u8]) -> Sections {
    let (mut variants, mut levels, mut edits) = (Rows::new(), Rows::new(), Rows::new());
    for name in VARIANTS {
        let rom = variant(us, name)?;
        let mut s = RomSession::from_bytes(rom.clone())?;
        let extra = s.list_levels().iter();
        variants.push(row! {
            "id": name,
            "sha1": sha1_hex(&rom),
            "extra_levels": extra
                .filter(|l| !RETAIL_LEVELS.contains(&l.level_id))
                .map(|l| hex2(l.level_id))
                .collect::<Vec<_>>(),
        });
        for id in VARIANT_LEVELS {
            if name != "fake" || id == FAKE_LEVEL {
                levels.push(variant_level(&mut s, name, id)?);
            }
        }
        for pick in PICKS.iter().filter(|p| p.variant == name) {
            edits.push(single_edit(&rom, pick)?);
        }
    }

    let mut s = RomSession::from_bytes(variant(us, "fake")?)?;
    s.load_level(FAKE_LEVEL)?;
    let bank = s.level()?.banks.bank(FAKE_SEGMENT, None).unwrap();
    let mut fake = vec![row! {
        "id": format!("segment:{FAKE_SEGMENT:02X}"),
        "rom": hex8(bank.rom_start),
        "compressed": bank.is_compressed,
        "size": bank.bytes(s.data()).len(),
        "sha1": sha1_hex(bank.bytes(s.data())),
    }];
    for e in s.list_objects(1)? {
        let Some(preset) = e.object.preset_id() else {
            continue;
        };
        let d = e.object.data();
        fake.push(row! {
            "id": format!("{}:{:03}", object_kind(e.id.kind), e.id.index),
            "rom": e.object.address().map(hex8),
            "preset": format!("{preset:04X}"),
            "pos": d.position,
            "rot_y": d.rotation[1],
            "params": hex(&d.behavior_params[..2]),
        });
    }
    Ok(vec![
        ("variants", variants),
        ("variant_levels", levels),
        ("fake_mio0_level", fake),
        ("single_edits", edits),
    ])
}

fn collision_sha1(map: &CollisionMap) -> String {
    let mut bytes = Vec::new();
    for v in map.vertices.iter().flatten() {
        bytes.extend(v.to_be_bytes());
    }
    for s in &map.surfaces {
        bytes.extend((s.indices.len() as u32).to_be_bytes());
        for i in s.indices.iter().flatten() {
            bytes.extend(u32::from(*i).to_be_bytes());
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

pub fn choices(rom: &[u8]) -> Sections {
    let mut session = RomSession::from_bytes(rom.to_vec())?;
    let mut edited = RomSession::from_bytes(rom.to_vec())?;
    let (mut lists, mut collisions) = (Rows::new(), Rows::new());
    let mut count = [0usize; 3];
    let mut encoded: [Vec<u8>; 3] = Default::default();
    for id in RETAIL_LEVELS {
        session.load_level(id)?;
        edited.load_level(id)?;
        let level = session.level()?;
        let combos = session.object_combos();
        let available = level.available_combos(combos);
        let labels = |list: Vec<quad64_sm64::PresetChoice>| -> Vec<String> {
            list.into_iter().map(|c| c.label).collect()
        };
        let combo_lines = available.iter().map(|c| {
            let model = hex2(c.model_id);
            format!(
                "{}\t{model}\t{:08X}\t{:08X}",
                c.name, c.model_address, c.behavior
            )
        });
        for (key, lines) in [
            ("combos", combo_lines.collect()),
            ("macro", labels(level.macro_preset_choices(combos))),
            ("special08", labels(level.special_preset_choices(combos, 8))),
            (
                "special10",
                labels(level.special_preset_choices(combos, 10)),
            ),
            (
                "special12",
                labels(level.special_preset_choices(combos, 12)),
            ),
        ] {
            lists.push(row! {
                "id": format!("{id:02X}:{key}"),
                "choices": lines.len(),
                "sha1": lines_sha1(&lines),
            });
        }
        for area in &level.level.areas {
            let map = &area.collision;
            collisions.push(row! {
                "id": format!("{id:02X}:{:02X}", area.area_id),
                "vertices": map.vertices.len(),
                "surfaces": map.surfaces.len(),
                "triangles": map.triangle_count(),
                "sha1": collision_sha1(map),
            });
            for entry in session.list_objects(area.area_id)? {
                let k = entry.id.kind as usize;
                let mut object = entry.object;
                if !replace(&session, &mut object, count[k])? {
                    continue;
                }
                count[k] += 1;
                if entry.id.kind == ObjectKind::Regular && !object.is_read_only() {
                    edited.edit_object(entry.id, object)?;
                }
                let mut bytes = [0u8; 24];
                if let Some(p) = patch_at_zero(object) {
                    let start = p.address as usize;
                    bytes[start..start + p.bytes.len()].copy_from_slice(&p.bytes);
                }
                encoded[k].extend(bytes);
            }
        }
    }
    let mut replaced: Rows = (0..3)
        .map(|k| {
            row! {
                "id": KINDS[k],
                "objects": count[k],
                "encoded_sha1": sha1_hex(&encoded[k]),
            }
        })
        .collect();
    replaced.push(row! { "id": "rom", "rom_sha1": sha1_hex(edited.data()) });
    Ok(vec![
        ("choices", lists),
        ("collision", collisions),
        ("replacements", replaced),
    ])
}
