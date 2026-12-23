use quad64_sm64::{
    EXTRA_LEVEL_NAME, LevelObject, LevelWarp, ObjectKind, ObjectRef, RomSession, RomWrite,
    ServiceError, WarpKind, WarpRef, decode_mio0,
};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::ops::Range;

pub type Rows = BTreeMap<String, Vec<String>>;
type Failure = Box<dyn std::error::Error>;
type CaseResult<T> = Result<T, Failure>;

pub const VARIANTS: [&str; 3] = ["us", "fake", "ext"];
pub const RETARGETED_LEVEL: u16 = 0x1B;
pub const EXTRA_LEVEL: u16 = 0x30;
const BOB_SEG07_CMD: usize = 0x40_5CC8;
const FAKE_AT: usize = 0x7D_0000;
const JUMP_1B: usize = 0x2A_C030;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Item {
    Object(ObjectRef, LevelObject),
    Warp(WarpRef, LevelWarp),
}

pub fn sha1_hex(data: &[u8]) -> String {
    Sha1::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn field(rom: &[u8], range: Range<usize>) -> CaseResult<&[u8]> {
    rom.get(range.clone())
        .ok_or_else(|| format!("ROM too small for {range:X?}").into())
}

fn word(rom: &[u8], at: usize) -> CaseResult<usize> {
    Ok(u32::from_be_bytes(field(rom, at..at + 4)?.try_into()?) as usize)
}

fn fake_mio0_variant(us: &[u8]) -> CaseResult<Vec<u8>> {
    let cmd = field(us, BOB_SEG07_CMD..BOB_SEG07_CMD + 12)?;
    if (cmd[0], cmd[3]) != (0x18, 0x07) {
        return Err("unexpected BoB segment 0x07 command".into());
    }
    let range = word(us, BOB_SEG07_CMD + 4)?..word(us, BOB_SEG07_CMD + 8)?;
    let raw = decode_mio0(field(us, range)?)?;
    let layout = raw.len().div_ceil(32) * 4;
    let compressed = 0x10 + layout;
    let mut packed = b"MIO0".to_vec();
    for w in [raw.len(), compressed, compressed + 2] {
        packed.extend((w as u32).to_be_bytes());
    }
    packed.resize(compressed, 0xFF);
    packed.extend([0, 0]);
    packed.extend(raw);
    let end = FAKE_AT + packed.len();
    field(us, FAKE_AT..end)?;
    let mut rom = us.to_vec();
    rom[FAKE_AT..end].copy_from_slice(&packed);
    rom[BOB_SEG07_CMD + 4..BOB_SEG07_CMD + 8].copy_from_slice(&(FAKE_AT as u32).to_be_bytes());
    rom[BOB_SEG07_CMD + 8..BOB_SEG07_CMD + 12].copy_from_slice(&(end as u32).to_be_bytes());
    Ok(rom)
}

fn extra_level_variant(us: &[u8]) -> CaseResult<Vec<u8>> {
    if field(us, JUMP_1B..JUMP_1B + 1)? != [0x0C]
        || word(us, JUMP_1B + 4)? != RETARGETED_LEVEL as usize
    {
        return Err("unexpected level 0x1B jump".into());
    }
    let mut rom = us.to_vec();
    rom[JUMP_1B + 7] = EXTRA_LEVEL as u8;
    Ok(rom)
}

pub fn variant(us: &[u8], name: &str) -> CaseResult<Vec<u8>> {
    match name {
        "us" => Ok(us.to_vec()),
        "fake" => fake_mio0_variant(us),
        "ext" => extra_level_variant(us),
        _ => Err(format!("unknown ROM variant {name}").into()),
    }
}

pub fn known_edit(item: Item) -> Item {
    match item {
        Item::Object(id, mut object) => {
            if let LevelObject::Macro(m) = &mut object {
                m.preset_id = 0x55;
            }
            let regular = id.kind == ObjectKind::Regular;
            let d = object.data_mut();
            d.position = [100, -200, 300];
            if regular {
                d.model_id = 0x7B;
                d.set_act_mask(0x15);
                d.rotation = [16, 32, 48];
                d.behavior_params = [1, 2, 3, 4];
                d.behavior = 0x1300_1234;
            } else {
                d.rotation[1] = 90;
                d.behavior_params[..2].copy_from_slice(&[0x12, 0x34]);
            }
            Item::Object(id, object)
        }
        Item::Warp(id, mut warp) => {
            match &mut warp {
                LevelWarp::Normal(w) => {
                    (w.from_id, w.to_level, w.to_area, w.to_warp_id) = (0x77, 0x10, 0x02, 0x33);
                }
                LevelWarp::Painting(w) => {
                    (w.from_id, w.to_level, w.to_area, w.to_warp_id) = (0x77, 0x10, 0x02, 0x33);
                }
                LevelWarp::Instant(w) => {
                    (w.trigger_id, w.to_area, w.teleport) = (0x1B, 0x03, [100, -200, 300]);
                }
            }
            Item::Warp(id, warp)
        }
    }
}

pub fn read_item(s: &RomSession, kind: &str, area_id: u8, index: usize) -> CaseResult<Item> {
    let object = |kind| -> CaseResult<Item> {
        let id = ObjectRef {
            area_id,
            kind,
            index,
        };
        Ok(Item::Object(id, s.object(id)?))
    };
    let warp = |kind| -> CaseResult<Item> {
        let id = WarpRef {
            area_id,
            kind,
            index,
        };
        Ok(Item::Warp(id, s.warp(id)?))
    };
    match kind {
        "O" => object(ObjectKind::Regular),
        "M" => object(ObjectKind::Macro),
        "S" => object(ObjectKind::Special),
        "W" => warp(WarpKind::Normal),
        "P" => warp(WarpKind::Painting),
        "I" => warp(WarpKind::Instant),
        _ => Err(format!("unknown item kind {kind}").into()),
    }
}

pub fn write_item(s: &mut RomSession, item: Item) -> Result<(), ServiceError> {
    match item {
        Item::Object(id, o) => s.edit_object(id, o),
        Item::Warp(id, w) => s.edit_warp(id, w),
    }
}

pub fn item_address(item: &Item) -> Option<u32> {
    match item {
        Item::Object(_, o) => o.address(),
        Item::Warp(_, w) => w.address(),
    }
}

fn encoded_at_zero(object: LevelObject) -> String {
    let patch = match object {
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
    patch.map_or_else(String::new, |p| hex(&p.bytes))
}

fn address(a: Option<u32>) -> String {
    a.map_or("N/A".into(), |a| format!("{a:08X}"))
}

pub struct EditPick {
    pub kind: String,
    pub variant: String,
    pub level: u16,
    pub area: u8,
    pub index: usize,
}

pub fn edit_picks(golden: &Rows) -> CaseResult<Vec<EditPick>> {
    golden
        .iter()
        .filter_map(|(k, v)| Some((k.strip_prefix("edit:")?.split_once(':')?, v)))
        .map(|((kind, variant), v)| {
            Ok(EditPick {
                kind: kind.into(),
                variant: variant.into(),
                level: u16::from_str_radix(&v[0], 16)?,
                area: u8::from_str_radix(&v[1], 16)?,
                index: v[2].parse()?,
            })
        })
        .collect()
}

fn edit_rows(rows: &mut Rows, rom: &[u8], pick: &EditPick) -> CaseResult<()> {
    let tag = format!("{}:{}", pick.kind, pick.variant);
    let mut s = RomSession::from_bytes(rom.to_vec())?;
    s.load_level(pick.level)?;
    let original = read_item(&s, &pick.kind, pick.area, pick.index)?;
    let edited = known_edit(original);
    let at = item_address(&original);
    if let Item::Object(_, o) = edited {
        rows.insert(format!("enc:{tag}"), vec![encoded_at_zero(o)]);
    }
    match write_item(&mut s, edited) {
        Ok(()) if at.is_some() => {}
        Err(ServiceError::ReadOnly) if at.is_none() => {}
        other => return Err(format!("edit {tag} at {at:X?}: {other:?}").into()),
    }
    rows.insert(
        format!("edit:{tag}"),
        vec![
            format!("{:02X}", pick.level),
            format!("{:02X}", pick.area),
            pick.index.to_string(),
            address(at),
        ],
    );
    for (i, (old, new)) in rom.iter().zip(s.data()).enumerate() {
        if old != new {
            rows.insert(
                format!("diff:{tag}:{i:08X}"),
                vec![format!("{old:02X}"), format!("{new:02X}")],
            );
        }
    }
    rows.insert(format!("sha1:{tag}"), vec![sha1_hex(s.data())]);
    Ok(())
}

fn level_row(s: &mut RomSession, id: u16) -> CaseResult<Vec<String>> {
    s.load_level(id)?;
    let level = s.level()?;
    let areas = &level.level.areas;
    let join = |parts: Vec<String>| parts.join(",");
    let dump = s.dump_levelscript()?;
    let lines: String = dump
        .entries
        .iter()
        .map(|e| {
            format!(
                "{:08X}\t{:08X}\t{}\n",
                e.seg_address,
                e.rom_address.unwrap_or(u32::MAX),
                hex(&e.bytes)
            )
        })
        .collect();
    Ok(vec![
        areas.len().to_string(),
        join(areas.iter().map(|a| format!("{:02X}", a.area_id)).collect()),
        dump.entries.len().to_string(),
        sha1_hex(lines.as_bytes()),
        join(
            areas
                .iter()
                .map(|a| {
                    format!(
                        "{}/{}/{}",
                        a.objects.len(),
                        a.macro_objects.len(),
                        a.special_objects.len()
                    )
                })
                .collect(),
        ),
    ])
}

fn bank_row(s: &mut RomSession, level: u16, segment: u8) -> CaseResult<Vec<String>> {
    s.load_level(level)?;
    let bank = s
        .level()?
        .banks
        .bank(segment, None)
        .ok_or_else(|| format!("segment 0x{segment:02X} is not loaded"))?;
    Ok(vec![
        format!("{:08X}", bank.rom_start),
        u8::from(bank.is_compressed).to_string(),
        bank.data.len().to_string(),
        sha1_hex(&bank.data),
    ])
}

fn placed_row(s: &mut RomSession, key: &str) -> CaseResult<Vec<String>> {
    let parts: Vec<&str> = key.split(':').collect();
    let [level, area, kind, index] = parts[..] else {
        return Err(format!("bad object key {key}").into());
    };
    let level = u16::from_str_radix(level, 16)?;
    if s.level().ok().map(|l| l.level_id()) != Some(level) {
        s.load_level(level)?;
    }
    let item = read_item(s, kind, u8::from_str_radix(area, 16)?, index.parse()?)?;
    let (preset, object) = match item {
        Item::Object(_, o @ LevelObject::Macro(m)) => (m.preset_id, o),
        Item::Object(_, o @ LevelObject::Special(m)) => (m.preset_id, o),
        _ => return Err(format!("{key} is not a placed object").into()),
    };
    let d = object.data();
    let mut row = vec![address(object.address()), format!("{preset:04X}")];
    row.extend(d.position.iter().map(i16::to_string));
    row.push(d.rotation[1].to_string());
    row.extend(d.behavior_params[..2].iter().map(|b| format!("{b:02X}")));
    Ok(row)
}

fn variant_rows(rows: &mut Rows, golden: &Rows, us: &[u8], name: &str) -> CaseResult<()> {
    let rom = variant(us, name)?;
    rows.insert(format!("rom:{name}"), vec![sha1_hex(&rom)]);
    let mut s = RomSession::from_bytes(rom.clone())?;
    let extra = format!("extra:{name}");
    if golden.contains_key(&extra) {
        let ids: Vec<String> = s
            .list_levels()
            .iter()
            .filter(|l| l.name == EXTRA_LEVEL_NAME)
            .map(|l| format!("{:02X}", l.level_id))
            .collect();
        rows.insert(extra, vec![ids.join(",")]);
    }
    let keys = |group: &str| -> Vec<String> {
        let prefix = format!("{group}:{name}:");
        golden
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .map(str::to_string)
            .collect()
    };
    for id in keys("level") {
        let row = level_row(&mut s, u16::from_str_radix(&id, 16)?)?;
        rows.insert(format!("level:{name}:{id}"), row);
    }
    for key in keys("bank") {
        let (level, segment) = key.split_once(':').ok_or("bad bank key")?;
        let row = bank_row(
            &mut s,
            u16::from_str_radix(level, 16)?,
            u8::from_str_radix(segment, 16)?,
        )?;
        rows.insert(format!("bank:{name}:{key}"), row);
    }
    for key in keys("obj") {
        let row = placed_row(&mut s, &key)?;
        rows.insert(format!("obj:{name}:{key}"), row);
    }
    for pick in edit_picks(golden)?.iter().filter(|p| p.variant == name) {
        edit_rows(rows, &rom, pick)?;
    }
    Ok(())
}

pub fn rows(us: &[u8], golden: &Rows) -> CaseResult<Rows> {
    let mut rows = Rows::new();
    for name in VARIANTS {
        variant_rows(&mut rows, golden, us, name).map_err(|e| format!("variant {name}: {e}"))?;
    }
    Ok(rows)
}

pub fn mismatches(want: &Rows, got: &Rows) -> Vec<String> {
    want.iter()
        .filter(|(k, v)| got.get(*k) != Some(*v))
        .map(|(k, v)| format!("{k}: got {:?}, want {v:?}", got.get(k)))
        .chain(
            got.keys()
                .filter(|k| !want.contains_key(*k))
                .map(|k| format!("{k}: extra")),
        )
        .collect()
}
