use super::{CommandKind as K, Condition, MODEL_ID_MASK, Reader, SegmentLoad, WarpNode};
use super::{WIDE_INSTANT_WARP, WIDE_MODEL_FROM_DL, WIDE_OBJECT};
use crate::descriptions::{byte, half, short, word};

type Decode = fn(&Reader) -> K;
type Text = fn(&[u8]) -> Option<String>;

#[derive(Debug)]
pub struct LevelParser {
    pub(super) handler: &'static str,
    pub(crate) vanilla_opcode: Option<u8>,
    pub(super) min_len: usize,
    decode: Option<Decode>,
    pub(crate) text: Option<Text>,
}

impl PartialEq for LevelParser {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for LevelParser {}

impl LevelParser {
    const fn vanilla(opcode: u8, handler: &'static str, min_len: usize, decode: Decode) -> Self {
        Self {
            handler,
            vanilla_opcode: Some(opcode),
            min_len,
            decode: Some(decode),
            text: None,
        }
    }

    const fn hackersm64(
        opcode: u8,
        handler: &'static str,
        min_len: usize,
        decode: Decode,
        text: Option<Text>,
    ) -> Self {
        Self {
            handler,
            vanilla_opcode: Some(opcode),
            min_len,
            decode: Some(decode),
            text,
        }
    }

    const fn custom(
        handler: &'static str,
        min_len: usize,
        decode: Option<Decode>,
        text: Text,
    ) -> Self {
        Self {
            handler,
            vanilla_opcode: None,
            min_len,
            decode,
            text: Some(text),
        }
    }

    pub(super) fn decode(&self, bytes: &[u8]) -> Option<K> {
        let decode = self.decode.filter(|_| bytes.len() >= self.min_len)?;
        Some(decode(&Reader(bytes)))
    }
}

fn load(r: &Reader) -> SegmentLoad {
    SegmentLoad {
        segment: r.u8(3),
        rom_start: r.u32(4),
        rom_end: r.u32(8),
    }
}

fn condition(r: &Reader) -> Condition {
    Condition {
        operation: r.u8(2),
        argument: r.u32(4),
    }
}

fn warp(r: &Reader) -> WarpNode {
    WarpNode {
        id: r.u8(2),
        dest_level: r.u8(3),
        dest_area: r.u8(4),
        dest_node: r.u8(5),
        flags: r.u8(6),
    }
}

fn model_from_dl(r: &Reader) -> K {
    let is_wide = r.0.len() >= WIDE_MODEL_FROM_DL;
    K::LoadModelFromDl {
        model: r.u16(if is_wide { 10 } else { 2 }),
        display_list: r.u32(4),
    }
}

fn object(r: &Reader) -> K {
    K::Object {
        acts: r.u8(2),
        model: if r.0.len() >= WIDE_OBJECT {
            r.u32(24) as u16
        } else {
            r.u8(3) as u16
        },
        position: r.vec3(4),
        rotation: r.vec3(10),
        behavior_params: [r.u8(16), r.u8(17), r.u8(18), r.u8(19)],
        behavior: r.u32(20),
    }
}

fn instant_warp(r: &Reader) -> K {
    K::InstantWarp {
        trigger: r.u8(2),
        dest_area: r.u8(3),
        displacement: if r.0.len() >= WIDE_INSTANT_WARP {
            [4, 8, 12].map(|o| r.u32(o) as i32)
        } else {
            r.vec3(4).map(i32::from)
        },
    }
}

pub(super) static VANILLA: [LevelParser; 52] = {
    use LevelParser as P;
    [
        P::vanilla(0x00, "load_and_execute", 16, |r| K::Execute {
            load: load(r),
            entry: r.u32(12),
        }),
        P::vanilla(0x01, "exit_and_execute", 16, |r| K::ExitAndExecute {
            load: load(r),
            entry: r.u32(12),
        }),
        P::vanilla(0x02, "exit", 4, |_| K::Exit),
        P::vanilla(0x03, "sleep", 4, |r| K::Sleep { frames: r.u16(2) }),
        P::vanilla(0x04, "sleep2", 4, |r| K::SleepBeforeExit {
            frames: r.u16(2),
        }),
        P::vanilla(0x05, "jump", 8, |r| K::Jump { target: r.u32(4) }),
        P::vanilla(0x06, "jump_and_link", 8, |r| K::JumpLink {
            target: r.u32(4),
        }),
        P::vanilla(0x07, "return", 4, |_| K::Return),
        P::vanilla(0x08, "jump_and_link_push_arg", 4, |r| K::JumpLinkPushArg {
            arg: r.u16(2),
        }),
        P::vanilla(0x09, "jump_repeat", 4, |_| K::JumpNTimes),
        P::vanilla(0x0A, "loop_begin", 4, |_| K::LoopBegin),
        P::vanilla(0x0B, "loop_until", 8, |r| K::LoopUntil {
            condition: condition(r),
        }),
        P::vanilla(0x0C, "jump_if", 12, |r| K::JumpIf {
            condition: condition(r),
            target: r.u32(8),
        }),
        P::vanilla(0x0D, "jump_and_link_if", 12, |r| K::JumpLinkIf {
            condition: condition(r),
            target: r.u32(8),
        }),
        P::vanilla(0x0E, "skip_if", 8, |r| K::SkipIf {
            condition: condition(r),
        }),
        P::vanilla(0x0F, "skip", 4, |_| K::Skip),
        P::vanilla(0x10, "skippable_nop", 4, |_| K::SkipNop),
        P::vanilla(0x11, "call", 8, |r| K::Call {
            arg: r.u16(2),
            function: r.u32(4),
        }),
        P::vanilla(0x12, "call_loop", 8, |r| K::CallLoop {
            arg: r.u16(2),
            function: r.u32(4),
        }),
        P::vanilla(0x13, "set_register", 4, |r| K::SetRegister {
            value: r.u16(2),
        }),
        P::vanilla(0x14, "push_pool_state", 4, |_| K::PushPool),
        P::vanilla(0x15, "pop_pool_state", 4, |_| K::PopPool),
        P::vanilla(0x16, "load_to_fixed_address", 16, |r| K::LoadCode {
            ram: r.u32(4),
            rom_start: r.u32(8),
            rom_end: r.u32(12),
        }),
        P::vanilla(0x17, "load_raw", 12, |r| K::LoadRaw(load(r))),
        P::vanilla(0x18, "load_mio0", 12, |r| K::LoadMio0(load(r))),
        P::vanilla(0x19, "load_mario_head", 4, |r| K::LoadMarioHead {
            face: r.u16(2),
        }),
        P::vanilla(0x1A, "load_mio0_texture", 12, |r| {
            K::LoadMio0Texture(load(r))
        }),
        P::vanilla(0x1B, "init_level", 4, |_| K::InitLevel),
        P::vanilla(0x1C, "clear_level", 4, |_| K::ClearLevel),
        P::vanilla(0x1D, "alloc_level_pool", 4, |_| K::AllocLevelPool),
        P::vanilla(0x1E, "free_level_pool", 4, |_| K::FreeLevelPool),
        P::vanilla(0x1F, "begin_area", 8, |r| K::Area {
            area: r.u8(2),
            geo_layout: r.u32(4),
        }),
        P::vanilla(0x20, "end_area", 4, |_| K::EndArea),
        P::vanilla(0x21, "load_model_from_dl", 8, model_from_dl),
        P::vanilla(0x22, "load_model_from_geo", 8, |r| K::LoadModelFromGeo {
            model: r.u16(2),
            geo_layout: r.u32(4),
        }),
        P::vanilla(0x24, "place_object", 24, object),
        P::vanilla(0x25, "init_mario", 12, |r| K::Mario {
            model: r.u16(2),
            behavior_arg: r.u32(4),
            behavior: r.u32(8),
        }),
        P::vanilla(0x26, "create_warp_node", 8, |r| K::Warp(warp(r))),
        P::vanilla(0x27, "create_painting_warp_node", 8, |r| {
            K::PaintingWarp(warp(r))
        }),
        P::vanilla(0x28, "create_instant_warp", 10, instant_warp),
        P::vanilla(0x2B, "set_mario_start_pos", 12, |r| K::MarioStart {
            area: r.u8(2),
            yaw: r.i16(4),
            position: r.vec3(6),
        }),
        P::vanilla(0x2E, "set_terrain_data", 8, |r| K::Terrain {
            address: r.u32(4),
        }),
        P::vanilla(0x2F, "set_rooms", 8, |r| K::Rooms { address: r.u32(4) }),
        P::vanilla(0x30, "show_dialog", 4, |r| K::ShowDialog {
            index: r.u8(2),
            dialog: r.u8(3),
        }),
        P::vanilla(0x31, "set_terrain_type", 4, |r| K::TerrainType {
            terrain: r.u16(2),
        }),
        P::vanilla(0x32, "nop", 4, |_| K::Nop),
        P::vanilla(0x33, "set_transition", 8, |r| K::Transition {
            transition: r.u8(2),
            duration: r.u8(3),
            color: [r.u8(4), r.u8(5), r.u8(6)],
        }),
        P::vanilla(0x34, "set_blackout", 4, |r| K::Blackout { active: r.u8(2) }),
        P::vanilla(0x36, "set_music", 6, |r| K::SetBackgroundMusic {
            preset: r.u16(2),
            sequence: r.u16(4),
        }),
        P::vanilla(0x37, "set_menu_music", 4, |r| K::SetMenuMusic {
            sequence: r.u16(2),
        }),
        P::vanilla(0x39, "set_macro_objects", 8, |r| K::MacroObjects {
            address: r.u32(4),
        }),
        P::vanilla(0x3B, "create_whirlpool", 12, |r| K::JetStream {
            index: r.u8(2),
            condition: r.u8(3),
            position: r.vec3(4),
            strength: r.i16(10),
        }),
    ]
};

fn compressed_text(c: &[u8]) -> Option<String> {
    Some(format!(
        "Load Segment 0x{:02X} from compressed data at ROM addr 0x{:08X} to 0x{:08X}",
        byte(c, 3)?,
        word(c, 4)?,
        word(c, 8)?
    ))
}

static HACKERSM64: [LevelParser; 6] = {
    use LevelParser as P;
    [
        P::hackersm64(
            0x18,
            "load_yay0",
            12,
            |r| K::LoadMio0(load(r)),
            Some(compressed_text),
        ),
        P::hackersm64(
            0x1A,
            "load_yay0_texture",
            12,
            |r| K::LoadMio0Texture(load(r)),
            Some(compressed_text),
        ),
        P::hackersm64(
            0x21,
            "load_model_from_dl",
            8,
            model_from_dl,
            Some(|c| {
                Some(format!(
                    "Define Model ID 0x{:02X}; Load Fast3D from 0x{:08X}",
                    half(c, 10)?,
                    word(c, 4)?
                ))
            }),
        ),
        P::hackersm64(
            0x22,
            "load_model_from_geo",
            8,
            |r| K::LoadModelFromGeo {
                model: r.u16(2) & MODEL_ID_MASK,
                geo_layout: r.u32(4),
            },
            Some(|c| {
                Some(format!(
                    "Define Model ID 0x{:02X}; Load Geometry layout from 0x{:08X}",
                    half(c, 2)? & MODEL_ID_MASK,
                    word(c, 4)?
                ))
            }),
        ),
        P::hackersm64(
            0x28,
            "create_instant_warp",
            10,
            instant_warp,
            Some(|c| {
                Some(format!(
                    "Define Instant warp (To area {},Teleport ({},{},{}), Trigger = collision id 0x{:02X})",
                    byte(c, 3)?,
                    word(c, 4)? as i32,
                    word(c, 8)? as i32,
                    word(c, 12)? as i32,
                    byte(c, 2)? as u32 + 0x1B
                ))
            }),
        ),
        P::hackersm64(
            0x36,
            "set_music",
            6,
            |r| {
                if r.0.len() < 8 {
                    return K::SetBackgroundMusic {
                        preset: r.u16(2),
                        sequence: r.u16(4),
                    };
                }
                K::SetBackgroundMusicWithReverb {
                    preset: r.u16(2),
                    reverb: [r.u8(4), r.u8(5)],
                    sequence: r.u16(6),
                }
            },
            Some(|c| Some(format!("Set music (Seq = 0x{:02X})", half(c, 6)?))),
        ),
    ]
};

fn variable_text(c: &[u8]) -> Option<String> {
    let is_read = byte(c, 2)? != 0;
    let variable = match byte(c, 3)? {
        0 => "save file",
        1 => "course",
        2 => "act",
        3 => "level",
        4 => "area",
        _ => "unknown variable",
    };
    Some(if is_read {
        format!("Set script_accum to the current {variable}")
    } else {
        format!("Set the current {variable} to script_accum")
    })
}

fn lighting_text(_: &[u8]) -> Option<String> {
    Some("Set up dynamic lighting".into())
}

/// An unnamed 0x3F is an echo only if it is 4 bytes long.
static ADDITIONS: [LevelParser; 6] = {
    use LevelParser as P;
    [
        P::custom("get_or_set_var", 4, None, variable_text),
        P::custom("puppyvolume", 4, None, |_| {
            Some("Define a lighting volume".into())
        }),
        P::custom("change_area_skybox", 12, None, |c| {
            Some(format!(
                "Use the sky background at ROM addr 0x{:08X} to 0x{:08X} in area {}",
                word(c, 4)?,
                word(c, 8)?,
                half(c, 2)?
            ))
        }),
        P::custom("set_echo", 4, None, |c| {
            if c.len() != 4 {
                return lighting_text(c);
            }
            Some(format!(
                "Set echo (console = {}, emulator = {})",
                byte(c, 2)?,
                byte(c, 3)?
            ))
        }),
        P::custom("puppylight_environment", 4, None, lighting_text),
        P::custom("puppylight_node", 4, None, lighting_text),
    ]
};

static MA2: [LevelParser; 1] = [LevelParser::custom("lvl_config", 8, None, |c| {
    Some(format!("Use the level settings at 0x{:08X}", word(c, 4)?))
})];

fn nonstop_text(c: &[u8], place: &str) -> Option<String> {
    Some(format!(
        "Place Object at pos ({},{},{}) (only {place} nonstop mode)",
        short(c, 4)?,
        short(c, 6)?,
        short(c, 8)?
    ))
}

static STAR_ROAD: [LevelParser; 2] = {
    use LevelParser as P;
    [
        P::custom("place_object_ns", 24, Some(object), |c| {
            nonstop_text(c, "in")
        }),
        P::custom("place_obj_not_ns", 24, Some(object), |c| {
            nonstop_text(c, "outside of")
        }),
    ]
};

pub(super) fn find_parser(handler: &str) -> Option<&'static LevelParser> {
    HACKERSM64
        .iter()
        .chain(&VANILLA)
        .chain(&ADDITIONS)
        .chain(&MA2)
        .chain(&STAR_ROAD)
        .find(|p| p.handler == handler)
}
