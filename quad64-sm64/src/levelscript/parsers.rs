use super::{CommandKind as K, Condition, MODEL_ID_MASK, Reader, SegmentLoad, WarpNode};
use super::{WIDE_INSTANT_WARP, WIDE_MODEL_FROM_DL, WIDE_OBJECT};
use crate::descriptions::{LevelScriptDescriber, byte, condition as describe_condition};
use crate::descriptions::{half, short, word};
use crate::listing::Field::{Byte as B, Half as H, Word as W};
use crate::listing::{HALF, HALF_AND_WORD, Layout, Listing, TWO_WORDS, WORD};

const LIGHTING: &str = "Set up dynamic lighting";

type Decode = fn(&Reader) -> K;
type Text = fn(&LevelScriptDescriber, &[u8]) -> Option<String>;

#[derive(Debug)]
pub struct LevelParser {
    pub(super) handler: &'static str,
    min_len: usize,
    decode: Option<Decode>,
    pub(crate) text: Option<Text>,
    pub(super) listing: Listing,
}

impl PartialEq for LevelParser {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for LevelParser {}

impl LevelParser {
    const fn new(handler: &'static str, min_len: usize, decode: Decode) -> Self {
        Self {
            min_len,
            decode: Some(decode),
            ..Self::opaque(handler)
        }
    }

    const fn opaque(handler: &'static str) -> Self {
        Self {
            handler,
            min_len: 0,
            decode: None,
            text: None,
            listing: Listing::PLAIN,
        }
    }

    const fn text(mut self, text: Text) -> Self {
        self.text = Some(text);
        self
    }

    const fn grouped(mut self, layouts: &'static [Layout]) -> Self {
        self.listing.layouts = layouts;
        self
    }

    const fn indented(mut self, change: i8) -> Self {
        self.listing.indent = change;
        self
    }

    pub(crate) fn decode(&self, bytes: &[u8]) -> Option<K> {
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

fn condition_text(c: &[u8], inverse: bool) -> Option<String> {
    Some(describe_condition(byte(c, 2)?, word(c, 4)?, inverse))
}

fn execute_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    let segment = byte(c, 3)?;
    let skipped = if segment == 0x14 {
        " (This gets skipped in Quad64, since it's just the star select screen data)"
    } else {
        ""
    };
    Some(format!(
        "Load segment 0x{segment:02X} and jump to 0x{segment:02X}{:06X}{skipped}",
        word(c, 12)? & 0x00FF_FFFF
    ))
}

fn mio0_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    Some(format!(
        "Load Segment 0x{:02X} from compressed MIO0 at ROM addr 0x{:08X} to 0x{:08X}",
        byte(c, 3)?,
        word(c, 4)?,
        word(c, 8)?
    ))
}

fn mario_head_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    let face = match byte(c, 3)? {
        1 => "No face",
        2 => "Regular face",
        3 => "Game over face",
        _ => "",
    };
    Some(format!("Create Mario head demo ({face})"))
}

fn instant_warp_text(d: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    let (trigger, area) = (byte(c, 2)?, byte(c, 3)?);
    let destination = if area as u16 == d.placement_area() {
        String::new()
    } else {
        format!("To area {area},")
    };
    Some(format!(
        "Define Instant warp ({destination}Teleport ({},{},{}), Trigger = collision id 0x{:02X})",
        short(c, 4)?,
        short(c, 6)?,
        short(c, 8)?,
        trigger as u32 + 0x1B
    ))
}

fn terrain_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    let terrain = match byte(c, 3)? {
        0 => "Normal",
        1 => "Normal B",
        2 => "Snow",
        3 => "Sand",
        4 => "Haunted House",
        5 => "Water levels",
        6 => "Slippery Slide",
        _ => return None,
    };
    Some(format!("Set default terrain to \"{terrain}\""))
}

fn transition_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    if byte(c, 2)? != 1 {
        return Some("Disable screen fade".into());
    }
    Some(format!(
        "Fade screen with color (R = {}, G = {}, B = {}, duration = {} frames)",
        byte(c, 4)?,
        byte(c, 5)?,
        byte(c, 6)?,
        c[3]
    ))
}

/// The commands of the retail game, by opcode.
pub(super) static VANILLA: [LevelParser; 0x3C] = {
    use LevelParser as P;
    [
        P::new("load_and_execute", 16, |r| K::Execute {
            load: load(r),
            entry: r.u32(12),
        })
        .text(execute_text)
        .grouped(TWO_WORDS)
        .indented(1),
        P::new("exit_and_execute", 16, |r| K::ExitAndExecute {
            load: load(r),
            entry: r.u32(12),
        })
        .text(execute_text)
        .grouped(TWO_WORDS)
        .indented(1),
        P::new("exit", 4, |_| K::Exit)
            .text(|_, _| Some("End level script".into()))
            .indented(-1),
        P::new("sleep", 4, |r| K::Sleep { frames: r.u16(2) })
            .text(|_, _| Some("Delay frames".into()))
            .grouped(HALF),
        P::new("sleep2", 4, |r| K::SleepBeforeExit { frames: r.u16(2) })
            .text(|_, _| Some("Delay frames".into()))
            .grouped(HALF),
        P::new("jump", 8, |r| K::Jump { target: r.u32(4) })
            .text(|_, c| Some(format!("Jump to segment address 0x{:08X}", word(c, 4)?)))
            .grouped(WORD),
        P::new("jump_and_link", 8, |r| K::JumpLink { target: r.u32(4) })
            .text(|_, c| {
                Some(format!(
                    "Push script stack and jump to address 0x{:08X}",
                    word(c, 4)?
                ))
            })
            .grouped(WORD)
            .indented(1),
        P::new("return", 4, |_| K::Return)
            .text(|_, _| Some("Pop script stack and return back".into()))
            .indented(-1),
        P::new("jump_and_link_push_arg", 4, |r| K::JumpLinkPushArg {
            arg: r.u16(2),
        })
        .text(|_, _| Some("Push script stack and a 16-bit parameter onto stack".into()))
        .grouped(HALF),
        P::new("jump_repeat", 4, |_| K::JumpNTimes)
            .text(|_, _| Some("Pops script stack and parameter".into())),
        P::new("loop_begin", 4, |_| K::LoopBegin).text(|_, _| {
            Some("Push next level command on script stack and param 0x00000000 onto stack".into())
        }),
        P::new("loop_until", 8, |r| K::LoopUntil {
            condition: condition(r),
        })
        .text(|_, c| Some(format!("Pop stack  {}", condition_text(c, false)?)))
        .grouped(WORD),
        P::new("jump_if", 12, |r| K::JumpIf {
            condition: condition(r),
            target: r.u32(8),
        })
        .text(|_, c| {
            Some(format!(
                "Jump to address 0x{:08X} {}",
                word(c, 8)?,
                condition_text(c, false)?
            ))
        })
        .grouped(TWO_WORDS),
        P::new("jump_and_link_if", 12, |r| K::JumpLinkIf {
            condition: condition(r),
            target: r.u32(8),
        })
        .text(|_, c| {
            Some(format!(
                "Push next command to stack and jump  {}",
                condition_text(c, false)?
            ))
        })
        .grouped(WORD),
        P::new("skip_if", 8, |r| K::SkipIf {
            condition: condition(r),
        })
        .text(|_, c| {
            Some(format!(
                "Skip following 0x10 and 0x0F levelscript commands if  {}",
                condition_text(c, true)?
            ))
        })
        .grouped(WORD),
        P::new("skip", 4, |_| K::Skip)
            .text(|_, _| Some("Skip following 0x10 (Do nothing) commands".into())),
        P::new("skippable_nop", 4, |_| K::SkipNop).text(|_, _| Some("Do nothing".into())),
        P::new("call", 8, |r| K::Call {
            arg: r.u16(2),
            function: r.u32(4),
        })
        .text(|_, _| Some("Call ASM function and set level accumulator (script_accum)".into()))
        .grouped(HALF_AND_WORD),
        P::new("call_loop", 8, |r| K::CallLoop {
            arg: r.u16(2),
            function: r.u32(4),
        })
        .text(|_, _| Some("Call ASM function loop and set level accumulator (script_accum)".into()))
        .grouped(HALF_AND_WORD),
        P::new("set_register", 4, |r| K::SetRegister { value: r.u16(2) })
            .text(|_, c| {
                Some(format!(
                    "Set level accumulator (script_accum) as 0x{:04X}",
                    half(c, 2)?
                ))
            })
            .grouped(HALF),
        P::new("push_pool_state", 4, |_| K::PushPool)
            .text(|_, _| Some("Call PushPoolState() function".into())),
        P::new("pop_pool_state", 4, |_| K::PopPool)
            .text(|_, _| Some("Call PopPoolState() function".into())),
        P::new("load_to_fixed_address", 16, |r| K::LoadCode {
            ram: r.u32(4),
            rom_start: r.u32(8),
            rom_end: r.u32(12),
        })
        .text(|_, c| {
            Some(format!(
                "Copy bytes from ROM (0x{:08X} to 0x{:08X}) to RAM address 0x{:08X}",
                word(c, 8)?,
                word(c, 12)?,
                word(c, 4)?
            ))
        })
        .grouped(&[&[B, B, B, B, W, W, W]]),
        P::new("load_raw", 12, |r| K::LoadRaw(load(r)))
            .text(|_, c| {
                Some(format!(
                    "Load Segment 0x{:02X} from ROM 0x{:08X} to 0x{:08X}",
                    byte(c, 3)?,
                    word(c, 4)?,
                    word(c, 8)?
                ))
            })
            .grouped(TWO_WORDS),
        P::new("load_mio0", 12, |r| K::LoadMio0(load(r)))
            .text(mio0_text)
            .grouped(TWO_WORDS),
        P::new("load_mario_head", 4, |r| K::LoadMarioHead {
            face: r.u16(2),
        })
        .text(mario_head_text),
        P::new("load_mio0_texture", 12, |r| K::LoadMio0Texture(load(r)))
            .text(mio0_text)
            .grouped(TWO_WORDS),
        P::new("init_level", 4, |_| K::InitLevel)
            .text(|_, _| Some("Start loading sequence".into()))
            .indented(1),
        P::new("clear_level", 4, |_| K::ClearLevel)
            .text(|_, _| Some("Level & Memory cleanup".into())),
        P::new("alloc_level_pool", 4, |_| K::AllocLevelPool)
            .text(|_, _| Some("End loading sequence".into()))
            .indented(-1),
        P::new("free_level_pool", 4, |_| K::FreeLevelPool)
            .text(|_, _| Some("Allocate space for level data from pool".into())),
        P::new("begin_area", 8, |r| K::Area {
            area: r.u8(2),
            geo_layout: r.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Start area {}; Load area geo layout from 0x{:08X}",
                byte(c, 2)?,
                word(c, 4)?
            ))
        })
        .grouped(WORD)
        .indented(1),
        P::new("end_area", 4, |_| K::EndArea)
            .text(|d, _| Some(format!("End of area {}", d.current_area)))
            .indented(-1),
        P::new("load_model_from_dl", 8, model_from_dl)
            .text(|_, c| {
                Some(format!(
                    "Define Model ID 0x{:02X}; Load Fast3D from 0x{:08X}",
                    byte(c, 3)?,
                    word(c, 4)?
                ))
            })
            .grouped(WORD),
        P::new("load_model_from_geo", 8, |r| K::LoadModelFromGeo {
            model: r.u16(2),
            geo_layout: r.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Define Model ID 0x{:02X}; Load Geometry layout from 0x{:08X}",
                byte(c, 3)?,
                word(c, 4)?
            ))
        })
        .grouped(WORD),
        P::opaque("23").grouped(TWO_WORDS),
        P::new("place_object", 24, object)
            .text(|_, c| {
                Some(format!(
                    "Place Object at pos ({},{},{})",
                    short(c, 4)?,
                    short(c, 6)?,
                    short(c, 8)?
                ))
            })
            .grouped(&[&[B, B, B, B, H, H, H, H, H, H, B, B, B, B, W]]),
        P::new("init_mario", 12, |r| K::Mario {
            model: r.u16(2),
            behavior_arg: r.u32(4),
            behavior: r.u32(8),
        })
        .text(|_, _| Some("Setup Mario object".into()))
        .grouped(TWO_WORDS),
        P::new("create_warp_node", 8, |r| K::Warp(warp(r))).text(|d, c| d.warp(c, "warp")),
        P::new("create_painting_warp_node", 8, |r| K::PaintingWarp(warp(r)))
            .text(|d, c| d.warp(c, "painting warp")),
        P::new("create_instant_warp", 10, instant_warp).text(instant_warp_text),
        P::opaque("load_area"),
        P::opaque("unload_area"),
        P::new("set_mario_start_pos", 12, |r| K::MarioStart {
            area: r.u8(2),
            yaw: r.i16(4),
            position: r.vec3(6),
        })
        .text(|_, c| {
            Some(format!(
                "Mario's default pos = ({},{},{}), Y-Rot = {}, start in area {}",
                short(c, 6)?,
                short(c, 8)?,
                short(c, 10)?,
                short(c, 4)?,
                c[2]
            ))
        })
        .grouped(&[&[B, B, B, B, H, H, H, H]]),
        P::opaque("unload_mario_area"),
        P::opaque("update_objects"),
        P::new("set_terrain_data", 8, |r| K::Terrain { address: r.u32(4) })
            .text(|_, c| {
                Some(format!(
                    "Load collision, and place special objects from address 0x{:08X}",
                    word(c, 4)?
                ))
            })
            .grouped(WORD),
        P::new("set_rooms", 8, |r| K::Rooms { address: r.u32(4) }).grouped(WORD),
        P::new("show_dialog", 4, |r| K::ShowDialog {
            index: r.u8(2),
            dialog: r.u8(3),
        })
        .text(|_, c| {
            Some(format!(
                "Show dialog message when level starts; dialog ID = 0x{:02X}",
                byte(c, 3)?
            ))
        }),
        P::new("set_terrain_type", 4, |r| K::TerrainType {
            terrain: r.u16(2),
        })
        .text(terrain_text),
        P::new("nop", 4, |_| K::Nop).text(|_, _| Some("Do nothing".into())),
        P::new("set_transition", 8, |r| K::Transition {
            transition: r.u8(2),
            duration: r.u8(3),
            color: [r.u8(4), r.u8(5), r.u8(6)],
        })
        .text(transition_text),
        P::new("set_blackout", 4, |r| K::Blackout { active: r.u8(2) }).text(|_, c| {
            let text = if byte(c, 2)? == 0 {
                "Cancel blackout"
            } else {
                "Blackout screen"
            };
            Some(text.into())
        }),
        P::opaque("set_gamma"),
        P::new("set_music", 6, |r| K::SetBackgroundMusic {
            preset: r.u16(2),
            sequence: r.u16(4),
        })
        .text(|_, c| Some(format!("Set music (Seq = 0x{:02X})", byte(c, 5)?))),
        P::new("set_menu_music", 4, |r| K::SetMenuMusic {
            sequence: r.u16(2),
        })
        .text(|_, c| Some(format!("Set music (Seq = 0x{:02X})", byte(c, 3)?))),
        P::opaque("fadeout_music").grouped(HALF),
        P::new("set_macro_objects", 8, |r| K::MacroObjects {
            address: r.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Place macro objects loaded from address 0x{:08X}",
                word(c, 4)?
            ))
        })
        .grouped(WORD),
        P::opaque("3A"),
        P::new("create_whirlpool", 12, |r| K::JetStream {
            index: r.u8(2),
            condition: r.u8(3),
            position: r.vec3(4),
            strength: r.i16(10),
        })
        .text(|_, c| {
            Some(format!(
                "Add jet stream; Position = ({},{},{}), Intensity = {}",
                short(c, 4)?,
                short(c, 6)?,
                short(c, 8)?,
                short(c, 10)?
            ))
        })
        .grouped(&[&[B, B, B, B, H, H, H, H]]),
    ]
};

fn compressed_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    Some(format!(
        "Load Segment 0x{:02X} from compressed data at ROM addr 0x{:08X} to 0x{:08X}",
        byte(c, 3)?,
        word(c, 4)?,
        word(c, 8)?
    ))
}

fn wide_instant_warp_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
    Some(format!(
        "Define Instant warp (To area {},Teleport ({},{},{}), Trigger = collision id 0x{:02X})",
        byte(c, 3)?,
        word(c, 4)? as i32,
        word(c, 8)? as i32,
        word(c, 12)? as i32,
        byte(c, 2)? as u32 + 0x1B
    ))
}

static HACKERSM64: [LevelParser; 6] = {
    use LevelParser as P;
    [
        P::new("load_yay0", 12, |r| K::LoadMio0(load(r)))
            .text(compressed_text)
            .grouped(TWO_WORDS),
        P::new("load_yay0_texture", 12, |r| K::LoadMio0Texture(load(r)))
            .text(compressed_text)
            .grouped(TWO_WORDS),
        P::new("load_model_from_dl", 8, model_from_dl)
            .text(|_, c| {
                Some(format!(
                    "Define Model ID 0x{:02X}; Load Fast3D from 0x{:08X}",
                    half(c, 10)?,
                    word(c, 4)?
                ))
            })
            .grouped(WORD),
        P::new("load_model_from_geo", 8, |r| K::LoadModelFromGeo {
            model: r.u16(2) & MODEL_ID_MASK,
            geo_layout: r.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Define Model ID 0x{:02X}; Load Geometry layout from 0x{:08X}",
                half(c, 2)? & MODEL_ID_MASK,
                word(c, 4)?
            ))
        })
        .grouped(WORD),
        P::new("create_instant_warp", 10, instant_warp).text(wide_instant_warp_text),
        P::new("set_music", 6, |r| {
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
        })
        .text(|_, c| Some(format!("Set music (Seq = 0x{:02X})", half(c, 6)?))),
    ]
};

fn variable_text(_: &LevelScriptDescriber, c: &[u8]) -> Option<String> {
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

fn lighting_text(_: &LevelScriptDescriber, _: &[u8]) -> Option<String> {
    Some(LIGHTING.into())
}

/// An unnamed 0x3F is an echo only if it is 4 bytes long.
static ADDITIONS: [LevelParser; 6] = {
    use LevelParser as P;
    [
        P::opaque("get_or_set_var").text(variable_text),
        P::opaque("puppyvolume").text(|_, _| Some("Define a lighting volume".into())),
        P::opaque("change_area_skybox").text(|_, c| {
            Some(format!(
                "Use the sky background at ROM addr 0x{:08X} to 0x{:08X} in area {}",
                word(c, 4)?,
                word(c, 8)?,
                half(c, 2)?
            ))
        }),
        P::opaque("set_echo").text(|_, c| {
            if c.len() != 4 {
                return Some(LIGHTING.into());
            }
            Some(format!(
                "Set echo (console = {}, emulator = {})",
                byte(c, 2)?,
                byte(c, 3)?
            ))
        }),
        P::opaque("puppylight_environment").text(lighting_text),
        P::opaque("puppylight_node").text(lighting_text),
    ]
};

static MA2: [LevelParser; 1] = [LevelParser::opaque("lvl_config")
    .text(|_, c| Some(format!("Use the level settings at 0x{:08X}", word(c, 4)?)))];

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
        P::new("place_object_ns", 24, object).text(|_, c| nonstop_text(c, "in")),
        P::new("place_obj_not_ns", 24, object).text(|_, c| nonstop_text(c, "outside of")),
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

/// UltraSM64 keeps the layouts of the retail game, but `load_model_from_dl` packs a layer above the model.
static ULTRASM64: [LevelParser; 1] =
    [
        LevelParser::new("load_model_from_dl", 8, |r| K::LoadModelFromDl {
            model: r.u16(2) & MODEL_ID_MASK,
            display_list: r.u32(4),
        })
        .text(|_, c| {
            Some(format!(
                "Define Model ID 0x{:02X}; Load Fast3D from 0x{:08X}",
                half(c, 2)? & MODEL_ID_MASK,
                word(c, 4)?
            ))
        })
        .grouped(WORD),
    ];

pub(super) fn find_ultrasm64_parser(handler: &str) -> Option<&'static LevelParser> {
    ULTRASM64
        .iter()
        .chain(&VANILLA)
        .find(|p| p.handler == handler)
        .or_else(|| find_parser(handler))
}
