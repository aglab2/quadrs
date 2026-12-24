use quad64_sm64::{
    LevelObject, LevelWarp, ObjectKind, ObjectRef, RomPatch, RomSession, RomWrite, ServiceError,
    WarpKind, WarpRef, decode_mio0,
};
use sha1::{Digest, Sha1};
use std::ops::Range;

type Failure = Box<dyn std::error::Error>;
pub type CaseResult<T> = Result<T, Failure>;

pub const VARIANTS: [&str; 3] = ["us", "fake", "ext"];
pub const KINDS: [&str; 6] = ["regular", "macro", "special", "warp", "painting", "instant"];
pub const PICKS: [EditPick; 8] = [
    pick("regular", "us", 0x09, 1),
    pick("macro", "us", 0x09, 1),
    pick("special", "us", 0x09, 1),
    pick("warp", "us", 0x09, 1),
    pick("painting", "us", 0x24, 1),
    pick("instant", "us", 0x08, 2),
    pick("macro", "fake", 0x09, 1),
    pick("special", "fake", 0x09, 1),
];
pub const RETARGETED_LEVEL: u16 = 0x1B;
pub const EXTRA_LEVEL: u16 = 0x30;
const BOB_SEG07_CMD: usize = 0x40_5CC8;
const FAKE_AT: usize = 0x7D_0000;
const JUMP_1B: usize = 0x2A_C030;

pub struct EditPick {
    pub kind: &'static str,
    pub variant: &'static str,
    pub level: u16,
    pub area: u8,
}

const fn pick(kind: &'static str, variant: &'static str, level: u16, area: u8) -> EditPick {
    EditPick {
        kind,
        variant,
        level,
        area,
    }
}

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
        "regular" => object(ObjectKind::Regular),
        "macro" => object(ObjectKind::Macro),
        "special" => object(ObjectKind::Special),
        "warp" => warp(WarpKind::Normal),
        "painting" => warp(WarpKind::Painting),
        "instant" => warp(WarpKind::Instant),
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

pub fn patch_at_zero(object: LevelObject) -> Option<RomPatch> {
    match object {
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
    }
}

pub fn encoded_at_zero(object: LevelObject) -> String {
    patch_at_zero(object).map_or_else(String::new, |p| hex(&p.bytes))
}
