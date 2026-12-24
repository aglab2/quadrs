use crate::commands::CommandTable;
use crate::rom::{RomDescriptor, RomRegion};
use crate::segments::{SegmentBanks, split_segmented};
use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};

pub const LEVEL_IDS: [(&str, u16); 31] = [
    ("[C01] Bob-omb Battlefield", 0x09),
    ("[C02] Whomp's Fortress", 0x18),
    ("[C03] Jolly Roger Bay", 0x0C),
    ("[C04] Cool Cool Mountain", 0x05),
    ("[C05] Big Boo's Haunt", 0x04),
    ("[C06] Hazy Maze Cave", 0x07),
    ("[C07] Lethal Lava Land", 0x16),
    ("[C08] Shifting Sand Land", 0x08),
    ("[C09] Dire Dire Docks", 0x17),
    ("[C10] Snowman's Land", 0x0A),
    ("[C11] Wet Dry World", 0x0B),
    ("[C12] Tall Tall Mountain", 0x24),
    ("[C13] Tiny Huge Island", 0x0D),
    ("[C14] Tick Tock Clock", 0x0E),
    ("[C15] Rainbow Ride", 0x0F),
    ("[OW1] Castle Grounds", 0x10),
    ("[OW2] Inside Castle", 0x06),
    ("[OW3] Castle Courtyard", 0x1A),
    ("[BC1] Bowser Course 1", 0x11),
    ("[BC2] Bowser Course 2", 0x13),
    ("[BC3] Bowser Course 3", 0x15),
    ("[MCL] Metal Cap", 0x1C),
    ("[WCL] Wing Cap", 0x1D),
    ("[VCL] Vanish Cap", 0x12),
    ("[BB1] Bowser Battle 1", 0x1E),
    ("[BB2] Bowser Battle 2", 0x21),
    ("[BB3] Bowser Battle 3", 0x22),
    ("[SC1] Secret Aquarium", 0x14),
    ("[SC2] Rainbow Clouds", 0x1F),
    ("[SC3] End Cake Picture", 0x19),
    ("[SlC] Peach's Secret Slide", 0x1B),
];

const OBJECT: u8 = 0x24;
pub(crate) const PUPPYLIGHT_ENVIRONMENT: u8 = 0x40;
pub(crate) const PUPPYLIGHT_NODE: u8 = 0x41;
pub(crate) const OBJECT_IN_NONSTOP_MODE: u8 = 0x42;
pub(crate) const OBJECT_OUTSIDE_NONSTOP_MODE: u8 = 0x43;
pub(crate) const LEVEL_CONFIG: u8 = 0x44;
pub(crate) const LEVEL_HANDLER_PREFIX: &str = "level_cmd_";
pub(crate) const LEVEL_HANDLERS: [&str; 0x45] = [
    "load_and_execute",
    "exit_and_execute",
    "exit",
    "sleep",
    "sleep2",
    "jump",
    "jump_and_link",
    "return",
    "jump_and_link_push_arg",
    "jump_repeat",
    "loop_begin",
    "loop_until",
    "jump_if",
    "jump_and_link_if",
    "skip_if",
    "skip",
    "skippable_nop",
    "call",
    "call_loop",
    "set_register",
    "push_pool_state",
    "pop_pool_state",
    "load_to_fixed_address",
    "load_raw",
    "load_yay0",
    "load_mario_head",
    "load_yay0_texture",
    "init_level",
    "clear_level",
    "alloc_level_pool",
    "free_level_pool",
    "begin_area",
    "end_area",
    "load_model_from_dl",
    "load_model_from_geo",
    "23",
    "place_object",
    "init_mario",
    "create_warp_node",
    "create_painting_warp_node",
    "create_instant_warp",
    "load_area",
    "unload_area",
    "set_mario_start_pos",
    "unload_mario_area",
    "update_objects",
    "set_terrain_data",
    "set_rooms",
    "show_dialog",
    "set_terrain_type",
    "nop",
    "set_transition",
    "set_blackout",
    "set_gamma",
    "set_music",
    "set_menu_music",
    "fadeout_music",
    "set_macro_objects",
    "3A",
    "create_whirlpool",
    "get_or_set_var",
    "puppyvolume",
    "change_area_skybox",
    "set_echo",
    "puppylight_environment",
    "puppylight_node",
    "place_object_ns",
    "place_obj_not_ns",
    "lvl_config",
];
const MODEL_ID_MASK: u16 = 0x0FFF;
const AREA_WITH_RENDER_OFFSET: usize = 0x14;
pub(crate) const WIDE_OBJECT: usize = 0x1C;
pub(crate) const WIDE_INSTANT_WARP: usize = 0x10;
pub(crate) const WIDE_MODEL_FROM_DL: usize = 0x0C;
const MAX_SCRIPT_DEPTH: usize = 256;
const PER_AREA_BANK_MAGIC: u32 = 0x4BC9_189A;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentLoad {
    pub segment: u8,
    pub rom_start: u32,
    pub rom_end: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    pub operation: u8,
    pub argument: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarpNode {
    pub id: u8,
    pub dest_level: u8,
    pub dest_area: u8,
    pub dest_node: u8,
    pub flags: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandKind {
    Execute {
        load: SegmentLoad,
        entry: u32,
    },
    ExitAndExecute {
        load: SegmentLoad,
        entry: u32,
    },
    Exit,
    Sleep {
        frames: u16,
    },
    SleepBeforeExit {
        frames: u16,
    },
    Jump {
        target: u32,
    },
    JumpLink {
        target: u32,
    },
    Return,
    JumpLinkPushArg {
        arg: u16,
    },
    JumpNTimes,
    LoopBegin,
    LoopUntil {
        condition: Condition,
    },
    JumpIf {
        condition: Condition,
        target: u32,
    },
    JumpLinkIf {
        condition: Condition,
        target: u32,
    },
    SkipIf {
        condition: Condition,
    },
    Skip,
    SkipNop,
    Call {
        arg: u16,
        function: u32,
    },
    CallLoop {
        arg: u16,
        function: u32,
    },
    SetRegister {
        value: u16,
    },
    PushPool,
    PopPool,
    LoadCode {
        ram: u32,
        rom_start: u32,
        rom_end: u32,
    },
    LoadRaw(SegmentLoad),
    LoadMio0(SegmentLoad),
    LoadMarioHead {
        face: u16,
    },
    LoadMio0Texture(SegmentLoad),
    InitLevel,
    ClearLevel,
    AllocLevelPool,
    FreeLevelPool,
    Area {
        area: u8,
        geo_layout: u32,
    },
    EndArea,
    LoadModelFromDl {
        model: u16,
        display_list: u32,
    },
    LoadModelFromGeo {
        model: u16,
        geo_layout: u32,
    },
    Object {
        acts: u8,
        model: u16,
        position: [i16; 3],
        rotation: [i16; 3],
        behavior_params: [u8; 4],
        behavior: u32,
    },
    Mario {
        model: u16,
        behavior_arg: u32,
        behavior: u32,
    },
    Warp(WarpNode),
    PaintingWarp(WarpNode),
    InstantWarp {
        trigger: u8,
        dest_area: u8,
        displacement: [i32; 3],
    },
    MarioStart {
        area: u8,
        yaw: i16,
        position: [i16; 3],
    },
    Terrain {
        address: u32,
    },
    Rooms {
        address: u32,
    },
    ShowDialog {
        index: u8,
        dialog: u8,
    },
    TerrainType {
        terrain: u16,
    },
    Nop,
    Transition {
        transition: u8,
        duration: u8,
        color: [u8; 3],
    },
    Blackout {
        active: u8,
    },
    SetBackgroundMusic {
        preset: u16,
        sequence: u16,
    },
    SetBackgroundMusicWithReverb {
        preset: u16,
        reverb: [u8; 2],
        sequence: u16,
    },
    SetMenuMusic {
        sequence: u16,
    },
    MacroObjects {
        address: u32,
    },
    JetStream {
        index: u8,
        condition: u8,
        position: [i16; 3],
        strength: i16,
    },
    Unknown {
        opcode: u8,
        data: Vec<u8>,
    },
}

impl CommandKind {
    pub fn opcode(&self) -> u8 {
        use CommandKind::*;
        match self {
            Execute { .. } => 0x00,
            ExitAndExecute { .. } => 0x01,
            Exit => 0x02,
            Sleep { .. } => 0x03,
            SleepBeforeExit { .. } => 0x04,
            Jump { .. } => 0x05,
            JumpLink { .. } => 0x06,
            Return => 0x07,
            JumpLinkPushArg { .. } => 0x08,
            JumpNTimes => 0x09,
            LoopBegin => 0x0A,
            LoopUntil { .. } => 0x0B,
            JumpIf { .. } => 0x0C,
            JumpLinkIf { .. } => 0x0D,
            SkipIf { .. } => 0x0E,
            Skip => 0x0F,
            SkipNop => 0x10,
            Call { .. } => 0x11,
            CallLoop { .. } => 0x12,
            SetRegister { .. } => 0x13,
            PushPool => 0x14,
            PopPool => 0x15,
            LoadCode { .. } => 0x16,
            LoadRaw(_) => 0x17,
            LoadMio0(_) => 0x18,
            LoadMarioHead { .. } => 0x19,
            LoadMio0Texture(_) => 0x1A,
            InitLevel => 0x1B,
            ClearLevel => 0x1C,
            AllocLevelPool => 0x1D,
            FreeLevelPool => 0x1E,
            Area { .. } => 0x1F,
            EndArea => 0x20,
            LoadModelFromDl { .. } => 0x21,
            LoadModelFromGeo { .. } => 0x22,
            Object { .. } => OBJECT,
            Mario { .. } => 0x25,
            Warp(_) => 0x26,
            PaintingWarp(_) => 0x27,
            InstantWarp { .. } => 0x28,
            MarioStart { .. } => 0x2B,
            Terrain { .. } => 0x2E,
            Rooms { .. } => 0x2F,
            ShowDialog { .. } => 0x30,
            TerrainType { .. } => 0x31,
            Nop => 0x32,
            Transition { .. } => 0x33,
            Blackout { .. } => 0x34,
            SetBackgroundMusic { .. } | SetBackgroundMusicWithReverb { .. } => 0x36,
            SetMenuMusic { .. } => 0x37,
            MacroObjects { .. } => 0x39,
            JetStream { .. } => 0x3B,
            Unknown { opcode, .. } => *opcode,
        }
    }

    pub fn min_len(&self) -> usize {
        match self {
            CommandKind::Unknown { data, .. } => data.len() + 2,
            CommandKind::SetBackgroundMusicWithReverb { .. } => 8,
            other => typed_min_len(other.opcode()).unwrap_or(4),
        }
    }

    fn decode_decomp(cmd: &[u8], commands: &CommandTable) -> Self {
        let mut standard = cmd.to_vec();
        let kind = commands.standard_opcode(cmd[0]).map(|opcode| {
            standard[0] = match opcode {
                OBJECT_IN_NONSTOP_MODE | OBJECT_OUTSIDE_NONSTOP_MODE => OBJECT,
                _ => opcode,
            };
            Self::decode_standard(&standard)
        });
        match kind {
            None | Some(Self::Unknown { .. }) => Self::Unknown {
                opcode: cmd[0],
                data: cmd[2..].to_vec(),
            },
            Some(kind) => kind,
        }
    }

    fn decode_standard(cmd: &[u8]) -> Self {
        let r = Reader(cmd);
        match cmd[0] {
            0x36 if cmd.len() >= 8 => Self::SetBackgroundMusicWithReverb {
                preset: r.u16(2),
                reverb: [r.u8(4), r.u8(5)],
                sequence: r.u16(6),
            },
            0x22 if cmd.len() >= 8 => Self::LoadModelFromGeo {
                model: r.u16(2) & MODEL_ID_MASK,
                geo_layout: r.u32(4),
            },
            _ => Self::decode(cmd),
        }
    }

    fn decode(cmd: &[u8]) -> Self {
        use CommandKind::*;
        let opcode = cmd[0];
        if typed_min_len(opcode).is_none_or(|min| cmd.len() < min) {
            return Unknown {
                opcode,
                data: cmd.get(2..).unwrap_or_default().to_vec(),
            };
        }
        let r = Reader(cmd);
        let load = || SegmentLoad {
            segment: r.u8(3),
            rom_start: r.u32(4),
            rom_end: r.u32(8),
        };
        let cond = || Condition {
            operation: r.u8(2),
            argument: r.u32(4),
        };
        let warp = || WarpNode {
            id: r.u8(2),
            dest_level: r.u8(3),
            dest_area: r.u8(4),
            dest_node: r.u8(5),
            flags: r.u8(6),
        };
        match opcode {
            0x00 => Execute {
                load: load(),
                entry: r.u32(12),
            },
            0x01 => ExitAndExecute {
                load: load(),
                entry: r.u32(12),
            },
            0x02 => Exit,
            0x03 => Sleep { frames: r.u16(2) },
            0x04 => SleepBeforeExit { frames: r.u16(2) },
            0x05 => Jump { target: r.u32(4) },
            0x06 => JumpLink { target: r.u32(4) },
            0x07 => Return,
            0x08 => JumpLinkPushArg { arg: r.u16(2) },
            0x09 => JumpNTimes,
            0x0A => LoopBegin,
            0x0B => LoopUntil { condition: cond() },
            0x0C => JumpIf {
                condition: cond(),
                target: r.u32(8),
            },
            0x0D => JumpLinkIf {
                condition: cond(),
                target: r.u32(8),
            },
            0x0E => SkipIf { condition: cond() },
            0x0F => Skip,
            0x10 => SkipNop,
            0x11 => Call {
                arg: r.u16(2),
                function: r.u32(4),
            },
            0x12 => CallLoop {
                arg: r.u16(2),
                function: r.u32(4),
            },
            0x13 => SetRegister { value: r.u16(2) },
            0x14 => PushPool,
            0x15 => PopPool,
            0x16 => LoadCode {
                ram: r.u32(4),
                rom_start: r.u32(8),
                rom_end: r.u32(12),
            },
            0x17 => LoadRaw(load()),
            0x18 => LoadMio0(load()),
            0x19 => LoadMarioHead { face: r.u16(2) },
            0x1A => LoadMio0Texture(load()),
            0x1B => InitLevel,
            0x1C => ClearLevel,
            0x1D => AllocLevelPool,
            0x1E => FreeLevelPool,
            0x1F => Area {
                area: r.u8(2),
                geo_layout: r.u32(4),
            },
            0x20 => EndArea,
            0x21 => LoadModelFromDl {
                model: r.u16(if cmd.len() >= WIDE_MODEL_FROM_DL {
                    10
                } else {
                    2
                }),
                display_list: r.u32(4),
            },
            0x22 => LoadModelFromGeo {
                model: r.u16(2),
                geo_layout: r.u32(4),
            },
            OBJECT => Object {
                acts: r.u8(2),
                model: if cmd.len() >= WIDE_OBJECT {
                    r.u32(24) as u16
                } else {
                    r.u8(3) as u16
                },
                position: r.vec3(4),
                rotation: r.vec3(10),
                behavior_params: [r.u8(16), r.u8(17), r.u8(18), r.u8(19)],
                behavior: r.u32(20),
            },
            0x25 => Mario {
                model: r.u16(2),
                behavior_arg: r.u32(4),
                behavior: r.u32(8),
            },
            0x26 => Warp(warp()),
            0x27 => PaintingWarp(warp()),
            0x28 => InstantWarp {
                trigger: r.u8(2),
                dest_area: r.u8(3),
                displacement: if cmd.len() >= WIDE_INSTANT_WARP {
                    [4, 8, 12].map(|o| r.u32(o) as i32)
                } else {
                    r.vec3(4).map(i32::from)
                },
            },
            0x2B => MarioStart {
                area: r.u8(2),
                yaw: r.i16(4),
                position: r.vec3(6),
            },
            0x2E => Terrain { address: r.u32(4) },
            0x2F => Rooms { address: r.u32(4) },
            0x30 => ShowDialog {
                index: r.u8(2),
                dialog: r.u8(3),
            },
            0x31 => TerrainType { terrain: r.u16(2) },
            0x32 => Nop,
            0x33 => Transition {
                transition: r.u8(2),
                duration: r.u8(3),
                color: [r.u8(4), r.u8(5), r.u8(6)],
            },
            0x34 => Blackout { active: r.u8(2) },
            0x36 => SetBackgroundMusic {
                preset: r.u16(2),
                sequence: r.u16(4),
            },
            0x37 => SetMenuMusic { sequence: r.u16(2) },
            0x39 => MacroObjects { address: r.u32(4) },
            0x3B => JetStream {
                index: r.u8(2),
                condition: r.u8(3),
                position: r.vec3(4),
                strength: r.i16(10),
            },
            _ => unreachable!(),
        }
    }

    fn overlay(&self, out: &mut [u8]) {
        use CommandKind::*;
        let mut w = Writer(out);
        let load = |w: &mut Writer, l: &SegmentLoad| {
            w.u8(3, l.segment);
            w.u32(4, l.rom_start);
            w.u32(8, l.rom_end);
        };
        let cond = |w: &mut Writer, c: &Condition| {
            w.u8(2, c.operation);
            w.u32(4, c.argument);
        };
        let warp = |w: &mut Writer, n: &WarpNode| {
            w.u8(2, n.id);
            w.u8(3, n.dest_level);
            w.u8(4, n.dest_area);
            w.u8(5, n.dest_node);
            w.u8(6, n.flags);
        };
        match self {
            Execute { load: l, entry } | ExitAndExecute { load: l, entry } => {
                load(&mut w, l);
                w.u32(12, *entry);
            }
            Sleep { frames } | SleepBeforeExit { frames } => w.u16(2, *frames),
            Jump { target } | JumpLink { target } => w.u32(4, *target),
            JumpLinkPushArg { arg } => w.u16(2, *arg),
            LoopUntil { condition } | SkipIf { condition } => cond(&mut w, condition),
            JumpIf { condition, target } | JumpLinkIf { condition, target } => {
                cond(&mut w, condition);
                w.u32(8, *target);
            }
            Call { arg, function } | CallLoop { arg, function } => {
                w.u16(2, *arg);
                w.u32(4, *function);
            }
            SetRegister { value } => w.u16(2, *value),
            LoadCode {
                ram,
                rom_start,
                rom_end,
            } => {
                w.u32(4, *ram);
                w.u32(8, *rom_start);
                w.u32(12, *rom_end);
            }
            LoadRaw(l) | LoadMio0(l) | LoadMio0Texture(l) => load(&mut w, l),
            LoadMarioHead { face } => w.u16(2, *face),
            Area { area, geo_layout } => {
                w.u8(2, *area);
                w.u32(4, *geo_layout);
            }
            LoadModelFromDl {
                model,
                display_list,
            } => {
                let at = if w.0.len() >= WIDE_MODEL_FROM_DL {
                    10
                } else {
                    2
                };
                w.u16(at, *model);
                w.u32(4, *display_list);
            }
            LoadModelFromGeo {
                model,
                geo_layout: address,
            } => {
                let flags = u16::from_be_bytes([w.0[2], w.0[3]]) & !MODEL_ID_MASK;
                w.u16(2, *model | flags);
                w.u32(4, *address);
            }
            Object {
                acts,
                model,
                position,
                rotation,
                behavior_params,
                behavior,
            } => {
                w.u8(2, *acts);
                if w.0.len() >= WIDE_OBJECT {
                    w.u32(24, *model as u32);
                } else {
                    w.u8(3, *model as u8);
                }
                w.vec3(4, position);
                w.vec3(10, rotation);
                for (i, p) in behavior_params.iter().enumerate() {
                    w.u8(16 + i, *p);
                }
                w.u32(20, *behavior);
            }
            Mario {
                model,
                behavior_arg,
                behavior,
            } => {
                w.u16(2, *model);
                w.u32(4, *behavior_arg);
                w.u32(8, *behavior);
            }
            Warp(n) | PaintingWarp(n) => warp(&mut w, n),
            InstantWarp {
                trigger,
                dest_area,
                displacement,
            } => {
                w.u8(2, *trigger);
                w.u8(3, *dest_area);
                if w.0.len() >= WIDE_INSTANT_WARP {
                    for (i, v) in displacement.iter().enumerate() {
                        w.u32(4 + 4 * i, *v as u32);
                    }
                } else {
                    w.vec3(4, &displacement.map(|v| v as i16));
                }
            }
            MarioStart {
                area,
                yaw,
                position,
            } => {
                w.u8(2, *area);
                w.u16(4, *yaw as u16);
                w.vec3(6, position);
            }
            Terrain { address } | Rooms { address } | MacroObjects { address } => {
                w.u32(4, *address)
            }
            ShowDialog { index, dialog } => {
                w.u8(2, *index);
                w.u8(3, *dialog);
            }
            TerrainType { terrain } => w.u16(2, *terrain),
            Transition {
                transition,
                duration,
                color,
            } => {
                w.u8(2, *transition);
                w.u8(3, *duration);
                for (i, c) in color.iter().enumerate() {
                    w.u8(4 + i, *c);
                }
            }
            Blackout { active } => w.u8(2, *active),
            SetBackgroundMusic { preset, sequence } => {
                w.u16(2, *preset);
                w.u16(4, *sequence);
            }
            SetBackgroundMusicWithReverb {
                preset,
                reverb,
                sequence,
            } => {
                w.u16(2, *preset);
                w.u8(4, reverb[0]);
                w.u8(5, reverb[1]);
                w.u16(6, *sequence);
            }
            SetMenuMusic { sequence } => w.u16(2, *sequence),
            JetStream {
                index,
                condition,
                position,
                strength,
            } => {
                w.u8(2, *index);
                w.u8(3, *condition);
                w.vec3(4, position);
                w.u16(10, *strength as u16);
            }
            Unknown { data, .. } => w.0[2..2 + data.len()].copy_from_slice(data),
            Exit | Return | JumpNTimes | LoopBegin | Skip | SkipNop | PushPool | PopPool
            | InitLevel | ClearLevel | AllocLevelPool | FreeLevelPool | EndArea | Nop => {}
        }
    }
}

fn typed_min_len(opcode: u8) -> Option<usize> {
    Some(match opcode {
        0x00 | 0x01 | 0x16 => 16,
        0x24 => 24,
        0x0C | 0x0D | 0x17 | 0x18 | 0x1A | 0x25 | 0x2B | 0x3B => 12,
        0x28 => 10,
        0x05 | 0x06 | 0x0B | 0x0E | 0x11 | 0x12 | 0x1F | 0x21 | 0x22 | 0x26 | 0x27 | 0x2E
        | 0x2F | 0x33 | 0x39 => 8,
        0x36 => 6,
        0x02
        | 0x03
        | 0x04
        | 0x07..=0x0A
        | 0x0F
        | 0x10
        | 0x13
        | 0x14
        | 0x15
        | 0x19
        | 0x1B..=0x1E
        | 0x20
        | 0x30
        | 0x31
        | 0x32
        | 0x34
        | 0x37 => 4,
        _ => return None,
    })
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u8(&self, o: usize) -> u8 {
        self.0[o]
    }
    fn u16(&self, o: usize) -> u16 {
        u16::from_be_bytes([self.0[o], self.0[o + 1]])
    }
    fn i16(&self, o: usize) -> i16 {
        self.u16(o) as i16
    }
    fn u32(&self, o: usize) -> u32 {
        u32::from_be_bytes([self.0[o], self.0[o + 1], self.0[o + 2], self.0[o + 3]])
    }
    fn vec3(&self, o: usize) -> [i16; 3] {
        [self.i16(o), self.i16(o + 2), self.i16(o + 4)]
    }
}

struct Writer<'a>(&'a mut [u8]);

impl Writer<'_> {
    fn u8(&mut self, o: usize, v: u8) {
        self.0[o] = v;
    }
    fn u16(&mut self, o: usize, v: u16) {
        self.0[o..o + 2].copy_from_slice(&v.to_be_bytes());
    }
    fn u32(&mut self, o: usize, v: u32) {
        self.0[o..o + 4].copy_from_slice(&v.to_be_bytes());
    }
    fn vec3(&mut self, o: usize, v: &[i16; 3]) {
        for (i, c) in v.iter().enumerate() {
            self.u16(o + 2 * i, *c as u16);
        }
    }
}

pub fn level_commands<'a>(handlers: impl IntoIterator<Item = &'a str>) -> CommandTable {
    CommandTable::new(handlers, &LEVEL_HANDLERS)
}

pub fn standard_level_commands() -> CommandTable {
    level_commands(LEVEL_HANDLERS[..=PUPPYLIGHT_NODE as usize].iter().copied())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelScriptCommand {
    pub kind: CommandKind,
    raw: Vec<u8>,
}

impl LevelScriptCommand {
    pub fn new(kind: CommandKind) -> Self {
        let len = kind.min_len();
        let mut raw = vec![0; len];
        raw[0] = kind.opcode();
        raw[1] = len as u8;
        Self { kind, raw }
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 2 {
            return Err(Quad64CoreError::InvalidData(format!(
                "level script command needs at least 2 bytes, got {}",
                bytes.len()
            )));
        }
        Ok(Self {
            kind: CommandKind::decode(bytes),
            raw: bytes.to_vec(),
        })
    }

    pub fn parse_decomp(bytes: &[u8], commands: &CommandTable) -> Result<Self> {
        let mut command = Self::parse(bytes)?;
        command.kind = CommandKind::decode_decomp(bytes, commands);
        Ok(command)
    }

    pub fn opcode(&self) -> u8 {
        self.kind.opcode()
    }

    pub(crate) fn render_offset(&self) -> Option<[i32; 3]> {
        let r = Reader(&self.raw);
        (self.raw.len() >= AREA_WITH_RENDER_OFFSET).then(|| [8, 12, 16].map(|at| r.u32(at) as i32))
    }

    pub fn len(&self) -> usize {
        self.raw.len().max(self.kind.min_len())
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.raw.clone();
        let needed = match &self.kind {
            CommandKind::Unknown { data, .. } => data.len() + 2,
            kind => kind.min_len().max(out.len()),
        };
        if out.len() != needed {
            out.resize(needed, 0);
            out[1] = needed as u8;
        }
        self.kind.overlay(&mut out);
        out
    }
}

pub fn decode_commands(data: &[u8]) -> Result<Vec<LevelScriptCommand>> {
    let mut commands = Vec::new();
    let mut off = 0;
    while off < data.len() {
        let len = *data.get(off + 1).ok_or(Quad64CoreError::OutOfBounds {
            offset: off + 1,
            len: data.len(),
        })? as usize;
        if len < 2 || off + len > data.len() {
            return Err(Quad64CoreError::InvalidData(format!(
                "level script command at 0x{off:X} has invalid length {len}"
            )));
        }
        commands.push(LevelScriptCommand::parse(&data[off..off + len])?);
        off += len;
    }
    Ok(commands)
}

pub fn encode_commands(commands: &[LevelScriptCommand]) -> Vec<u8> {
    commands
        .iter()
        .flat_map(LevelScriptCommand::to_bytes)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelScriptNode {
    pub seg_address: u32,
    pub rom_address: Option<u32>,
    pub command: LevelScriptCommand,
    pub children: Vec<LevelScriptNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelScript {
    pub level_id: u16,
    pub nodes: Vec<LevelScriptNode>,
}

impl LevelScript {
    pub fn flatten(&self) -> Vec<&LevelScriptNode> {
        fn walk<'a>(nodes: &'a [LevelScriptNode], out: &mut Vec<&'a LevelScriptNode>) {
            for n in nodes {
                out.push(n);
                walk(&n.children, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.nodes, &mut out);
        out
    }

    pub fn write_to(&self, rom: &mut [u8]) -> Result<()> {
        for node in self.flatten() {
            let Some(addr) = node.rom_address else {
                continue;
            };
            let bytes = node.command.to_bytes();
            let start = addr as usize;
            let dst =
                rom.get_mut(start..start + bytes.len())
                    .ok_or(Quad64CoreError::OutOfBounds {
                        offset: start,
                        len: bytes.len(),
                    })?;
            dst.copy_from_slice(&bytes);
        }
        Ok(())
    }
}

pub fn parse_level_script(rom: &RomDescriptor, level_id: u16) -> Result<LevelScript> {
    let mut banks = SegmentBanks::for_rom(rom)?;
    let (segment, offset) = split_segmented(banks.script_entry());
    parse_level_script_with(&rom.data, &mut banks, level_id, segment, offset)
}

pub fn parse_level_script_from(
    rom: &[u8],
    region: RomRegion,
    level_id: u16,
    segment: u8,
    offset: u32,
) -> Result<LevelScript> {
    let mut banks = SegmentBanks::for_rom_bytes(rom, region)?;
    parse_level_script_with(rom, &mut banks, level_id, segment, offset)
}

pub fn parse_level_script_with(
    rom: &[u8],
    banks: &mut SegmentBanks,
    level_id: u16,
    segment: u8,
    offset: u32,
) -> Result<LevelScript> {
    parse_level_script_visit(rom, banks, level_id, segment, offset, &mut |_| Ok(()))
}

pub struct CommandVisit<'a> {
    pub banks: &'a SegmentBanks,
    pub area: Option<u8>,
    pub seg_address: u32,
    pub command: &'a LevelScriptCommand,
}

pub fn parse_level_script_visit(
    rom: &[u8],
    banks: &mut SegmentBanks,
    level_id: u16,
    segment: u8,
    offset: u32,
    visit: &mut dyn FnMut(CommandVisit) -> Result<()>,
) -> Result<LevelScript> {
    let mut walker = Walker {
        rom,
        level_id,
        banks,
        depth: 0,
        path: Vec::new(),
        visit,
    };
    let mut nodes = Vec::new();
    walker.parse(segment, offset, &mut nodes)?;
    Ok(LevelScript { level_id, nodes })
}

fn read_u32(data: &[u8], o: usize) -> Result<u32> {
    data.get(o..o + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(Quad64CoreError::OutOfBounds { offset: o, len: 4 })
}

struct Walker<'a> {
    rom: &'a [u8],
    level_id: u16,
    banks: &'a mut SegmentBanks,
    depth: usize,
    path: Vec<u32>,
    visit: &'a mut dyn FnMut(CommandVisit) -> Result<()>,
}

enum End {
    Exit,
    Other,
}

impl Walker<'_> {
    fn rom_address(&self, seg: u8, off: u32, area: Option<u8>) -> Option<u32> {
        self.banks.resolve_parts(seg, off, area).ok()
    }

    fn set_segment(&mut self, seg: u8, start: u32, end: u32, area: Option<u8>) -> Result<()> {
        self.banks.load_raw(self.rom, seg, start, end, area)
    }

    fn set_area_bank_0e(&mut self, area: u8, data: &[u8]) -> Result<()> {
        if data.len() < 0x6000 || read_u32(data, 0x5FFC)? != PER_AREA_BANK_MAGIC {
            return Ok(());
        }
        let off = 0x5F00 + area as usize * 0x10;
        let start = read_u32(data, off)?;
        let end = read_u32(data, off + 4)?;
        self.set_segment(0x0E, start, end, Some(area))
    }

    fn parse(
        &mut self,
        seg: u8,
        mut off: u32,
        out: &mut Vec<LevelScriptNode>,
    ) -> Result<Option<End>> {
        if seg == 0 {
            return Ok(None);
        }
        if self.depth >= MAX_SCRIPT_DEPTH {
            return Err(Quad64CoreError::InvalidData(format!(
                "level script nesting exceeds {MAX_SCRIPT_DEPTH} at 0x{seg:02X}{off:06X}"
            )));
        }
        let data = self
            .banks
            .data(seg, None)
            .cloned()
            .ok_or(Quad64CoreError::UnmappedSegment { segment: seg })?;
        self.depth += 1;
        let path_start = self.path.len();
        let mut area: Option<u8> = None;
        let result = loop {
            let o = off as usize;
            let len = *data.get(o + 1).ok_or(Quad64CoreError::OutOfBounds {
                offset: o + 1,
                len: data.len(),
            })?;
            if len == 0 {
                return Err(Quad64CoreError::InvalidData(format!(
                    "zero-length level script command at 0x{seg:02X}{off:06X}"
                )));
            }
            let cmd = &data[o..(o + len as usize).min(data.len())];
            let command = self.banks.dialect().parse_level_command(cmd)?;
            let seg_address = (seg as u32) << 24 | off;
            self.path.push(seg_address);
            (self.visit)(CommandVisit {
                banks: self.banks,
                area,
                seg_address,
                command: &command,
            })?;
            let mut children = Vec::new();
            let mut end = None;
            let rom_address;
            match &command.kind {
                CommandKind::Execute { load, entry }
                | CommandKind::ExitAndExecute { load, entry } => {
                    self.set_segment(load.segment, load.rom_start, load.rom_end, None)?;
                    rom_address = self.rom_address(seg, off, area);
                    if load.segment != 0x14 {
                        let caller = std::mem::take(&mut self.path);
                        self.parse(load.segment, entry & 0x00FF_FFFF, &mut children)?;
                        self.path = caller;
                    }
                }
                CommandKind::Exit => {
                    rom_address = self.rom_address(seg, off, area);
                    end = Some(End::Exit);
                }
                CommandKind::Jump { target } => {
                    rom_address = self.rom_address(seg, off, area);
                    let (tseg, toff) = split_segmented(*target);
                    end = Some(
                        if self.path.contains(target)
                            || tseg == seg && toff as i64 - off as i64 == -4
                        {
                            End::Exit
                        } else {
                            self.parse(tseg, toff, &mut children)?.unwrap_or(End::Other)
                        },
                    );
                }
                CommandKind::JumpLink { target } => {
                    rom_address = self.rom_address(seg, off, area);
                    let (tseg, toff) = split_segmented(*target);
                    if let Some(End::Exit) = self.parse(tseg, toff, &mut children)? {
                        end = Some(End::Exit);
                    }
                }
                CommandKind::Return => {
                    rom_address = self.rom_address(seg, off, area);
                    end = Some(End::Other);
                }
                CommandKind::JumpIf { condition, target } => {
                    rom_address = self.rom_address(seg, off, area);
                    if seg == 0x15 && condition.argument == self.level_id as u32 {
                        let (tseg, toff) = split_segmented(*target);
                        self.parse(tseg, toff, &mut children)?;
                    }
                }
                CommandKind::LoadRaw(load) => {
                    self.set_segment(load.segment, load.rom_start, load.rom_end, None)?;
                    rom_address = self.rom_address(seg, off, area);
                }
                CommandKind::LoadMio0(load) | CommandKind::LoadMio0Texture(load) => {
                    self.banks.load_compressed(
                        self.rom,
                        load.segment,
                        load.rom_start,
                        load.rom_end,
                    )?;
                    rom_address = self.rom_address(seg, off, area);
                }
                CommandKind::Area { area: id, .. } => {
                    area = Some(*id);
                    self.set_area_bank_0e(*id, &data)?;
                    rom_address = self.rom_address(seg, off, area);
                }
                CommandKind::EndArea => {
                    area = None;
                    rom_address = self.rom_address(seg, off, area);
                }
                _ => rom_address = self.rom_address(seg, off, area),
            }
            out.push(LevelScriptNode {
                seg_address,
                rom_address,
                command,
                children,
            });
            if let Some(end) = end {
                break end;
            }
            off = off.wrapping_add(len as u32);
        };
        self.depth -= 1;
        self.path.truncate(path_start);
        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn decodes_typed_object_command() {
        let cmd = LevelScriptCommand::parse(&bytes(
            "2418 1F 54 FC00 0064 F800 0000 0080 0000 01020304 13002C14"
                .replace(' ', "")
                .as_str(),
        ))
        .unwrap();
        assert_eq!(
            cmd.kind,
            CommandKind::Object {
                acts: 0x1F,
                model: 0x54,
                position: [-1024, 100, -2048],
                rotation: [0, 0x80, 0],
                behavior_params: [1, 2, 3, 4],
                behavior: 0x1300_2C14,
            }
        );
    }

    #[test]
    fn unknown_commands_are_preserved() {
        let raw = bytes("3C08AABBCCDDEEFF");
        let cmd = LevelScriptCommand::parse(&raw).unwrap();
        assert_eq!(
            cmd.kind,
            CommandKind::Unknown {
                opcode: 0x3C,
                data: bytes("AABBCCDDEEFF")
            }
        );
        assert_eq!(cmd.to_bytes(), raw);
    }

    #[test]
    fn truncated_typed_command_falls_back_to_unknown() {
        let cmd = LevelScriptCommand::parse(&bytes("2404AABB")).unwrap();
        assert!(matches!(
            cmd.kind,
            CommandKind::Unknown { opcode: 0x24, .. }
        ));
    }

    #[test]
    fn identity_round_trip_keeps_padding() {
        let raw = bytes(
            "1F080177 0E000650 0204DEAD 2608 0A 10 01 0A 00 99 3608 0000 0003 1234"
                .replace(' ', "")
                .as_str(),
        );
        let cmds = decode_commands(&raw).unwrap();
        assert_eq!(cmds.len(), 4);
        assert_eq!(encode_commands(&cmds), raw);
    }

    #[test]
    fn edits_are_serialized() {
        let mut cmd =
            LevelScriptCommand::parse(&bytes("2608 0A 10 01 0A 00 99".replace(' ', "").as_str()))
                .unwrap();
        if let CommandKind::Warp(w) = &mut cmd.kind {
            w.dest_level = 0x09;
        }
        assert_eq!(cmd.to_bytes(), bytes("26080A09010A0099"));
    }

    #[test]
    fn new_command_has_canonical_length() {
        let cmd = LevelScriptCommand::new(CommandKind::Jump {
            target: 0x1500_0010,
        });
        assert_eq!(cmd.to_bytes(), bytes("0508000015000010"));
    }

    fn synthetic_rom(
        country: u8,
        seg15: usize,
        script: &[u8],
        extra: &[(usize, &[u8])],
    ) -> Vec<u8> {
        let mut rom = vec![0u8; 0x80_0000];
        rom[0] = 0x80;
        rom[1] = 0x37;
        rom[0x3E] = country;
        rom[seg15..seg15 + script.len()].copy_from_slice(script);
        for (at, data) in extra {
            rom[*at..*at + data.len()].copy_from_slice(data);
        }
        rom
    }

    fn eu_fixture() -> RomDescriptor {
        let global = bytes(
            &[
                "0C0C0002 00000005 15000040",
                "0C0C0002 00000009 15000020",
                "02040000",
            ]
            .concat()
            .replace(' ', ""),
        );
        let mut seg15 = vec![0u8; 0x60];
        seg15[..global.len()].copy_from_slice(&global);
        let level9 = bytes(
            "00100019 00400000 00400100 19000000 02040000"
                .replace(' ', "")
                .as_str(),
        );
        seg15[0x20..0x20 + level9.len()].copy_from_slice(&level9);
        let level5 = bytes("02040000");
        seg15[0x40..0x44].copy_from_slice(&level5);
        let area = bytes(
            &[
                "1F080100 0E000000",
                "24181F00 0001 0002 0003 0000 0000 0000 00000000 13000000",
                "26080A09 010A0000",
                "20040000",
                "0204 0000",
            ]
            .concat()
            .replace(' ', ""),
        );
        let rom = synthetic_rom(0x50, 0x28CEE0, &seg15, &[(0x40_0000, &area)]);
        RomDescriptor::from_bytes(rom).unwrap()
    }

    #[test]
    fn walks_eu_fixture_following_level_jump_and_execute() {
        let rom = eu_fixture();
        let script = parse_level_script(&rom, 0x09).unwrap();
        let flat = script.flatten();
        let ops: Vec<u8> = flat.iter().map(|n| n.command.opcode()).collect();
        assert_eq!(
            ops,
            vec![0x0C, 0x0C, 0x00, 0x1F, 0x24, 0x26, 0x20, 0x02, 0x02, 0x02]
        );
        assert_eq!(flat[0].rom_address, Some(0x28CEE0));
        assert_eq!(flat[2].seg_address, 0x1500_0020);
        assert_eq!(flat[3].seg_address, 0x1900_0000);
        assert_eq!(flat[3].rom_address, Some(0x40_0000));
        assert_eq!(script.nodes.len(), 3);
        assert_eq!(script.nodes[1].children.len(), 2);
        assert_eq!(script.nodes[1].children[0].children.len(), 5);
    }

    #[test]
    fn write_to_is_identity_for_unmodified_tree() {
        let rom = eu_fixture();
        let script = parse_level_script(&rom, 0x09).unwrap();
        let mut copy = rom.data.clone();
        script.write_to(&mut copy).unwrap();
        assert_eq!(copy, rom.data);
    }

    #[test]
    fn other_level_takes_other_branch() {
        let rom = eu_fixture();
        let script = parse_level_script(&rom, 0x05).unwrap();
        let ops: Vec<u8> = script
            .flatten()
            .iter()
            .map(|n| n.command.opcode())
            .collect();
        assert_eq!(ops, vec![0x0C, 0x02, 0x0C, 0x02]);
    }

    #[test]
    fn self_jump_terminates() {
        let script = bytes("1D040000 05080000 15000000".replace(' ', "").as_str());
        let rom = synthetic_rom(0x50, 0x28CEE0, &script, &[]);
        let parsed = parse_level_script_from(&rom, RomRegion::Europe, 1, 0x15, 0).unwrap();
        assert_eq!(parsed.flatten().len(), 2);
    }

    #[test]
    fn jumping_back_to_a_running_command_terminates() {
        let script = bytes(
            "05080000 15000008 03040001 11080000 80000000 05080000 15000008"
                .replace(' ', "")
                .as_str(),
        );
        let rom = synthetic_rom(0x50, 0x28CEE0, &script, &[]);
        let parsed = parse_level_script_from(&rom, RomRegion::Europe, 1, 0x15, 0).unwrap();
        let ops: Vec<u8> = parsed
            .flatten()
            .iter()
            .map(|n| n.command.opcode())
            .collect();
        assert_eq!(ops, [0x05, 0x03, 0x11, 0x05]);
    }

    #[test]
    fn functions_can_be_called_twice() {
        let script = bytes(
            "06080000 15000014 06080000 15000014 02040000 03040001 07040000"
                .replace(' ', "")
                .as_str(),
        );
        let rom = synthetic_rom(0x50, 0x28CEE0, &script, &[]);
        let parsed = parse_level_script_from(&rom, RomRegion::Europe, 1, 0x15, 0).unwrap();
        assert_eq!(parsed.flatten().len(), 7);
    }

    #[test]
    fn zero_length_command_is_an_error() {
        let rom = synthetic_rom(0x50, 0x28CEE0, &[0x1D, 0x00], &[]);
        assert!(parse_level_script_from(&rom, RomRegion::Europe, 1, 0x15, 0).is_err());
    }

    #[test]
    fn decomp_commands_round_trip() {
        let object = [
            0x24, 0x1C, 0x3F, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 1, 2, 3, 4, 0x13, 0, 1, 0, 0,
            0, 0x12, 0x34,
        ];
        let warp = [
            0x28, 0x10, 1, 2, 0, 1, 0, 0, 0xFF, 0xFF, 0xFF, 0xFE, 0, 0, 0, 5,
        ];
        let model = [0x21, 0x0C, 0, 0, 0x04, 0, 0, 0x10, 0, 4, 0x01, 0x23];
        let geo = [0x22, 0x08, 0x01, 0x23, 0x0C, 0, 0, 0];
        let music = [0x36, 0x08, 0, 1, 2, 3, 0, 9];
        let kinds: Vec<CommandKind> = [&object[..], &warp, &model, &geo, &music]
            .into_iter()
            .map(|raw| {
                let c = LevelScriptCommand::parse_decomp(raw, &standard_level_commands()).unwrap();
                assert_eq!(c.to_bytes(), raw);
                c.kind
            })
            .collect();
        assert!(matches!(
            kinds[0],
            CommandKind::Object {
                model: 0x1234,
                acts: 0x3F,
                ..
            }
        ));
        assert!(matches!(
            kinds[1],
            CommandKind::InstantWarp {
                displacement: [0x10000, -2, 5],
                ..
            }
        ));
        assert!(matches!(
            kinds[2],
            CommandKind::LoadModelFromDl { model: 0x123, .. }
        ));
        assert!(matches!(
            kinds[3],
            CommandKind::LoadModelFromGeo { model: 0x123, .. }
        ));
        assert!(matches!(
            kinds[4],
            CommandKind::SetBackgroundMusicWithReverb {
                preset: 1,
                reverb: [2, 3],
                sequence: 9
            }
        ));
    }

    #[test]
    fn fork_objects_and_model_flags_survive_edits() {
        let mut handlers = LEVEL_HANDLERS;
        handlers[0x23] = "place_object_ns";
        handlers[0x3A] = "place_obj_not_ns";
        let commands = level_commands(handlers);
        for opcode in [0x23, 0x3A] {
            let mut raw = vec![opcode, 0x1C, 0x3F, 0, 0, 1, 0, 2, 0, 3];
            raw.extend([
                0, 4, 0, 5, 0, 6, 1, 2, 3, 4, 0x13, 0, 1, 0, 0, 0, 0x12, 0x34,
            ]);
            let mut command = LevelScriptCommand::parse_decomp(&raw, &commands).unwrap();
            assert_eq!(command.to_bytes(), raw);
            let CommandKind::Object { model, .. } = &mut command.kind else {
                panic!("{:?}", command.kind);
            };
            *model = 0x0055;
            raw[0x1A..].copy_from_slice(&[0, 0x55]);
            assert_eq!(command.to_bytes(), raw);
        }
        let mut geo =
            LevelScriptCommand::parse_decomp(&[0x22, 8, 0x41, 0x23, 0x0C, 0, 0, 0], &commands)
                .unwrap();
        let CommandKind::LoadModelFromGeo { model, .. } = &mut geo.kind else {
            panic!("{:?}", geo.kind);
        };
        assert_eq!(*model, 0x123);
        *model = 0x124;
        assert_eq!(geo.to_bytes(), [0x22, 8, 0x41, 0x24, 0x0C, 0, 0, 0]);
    }

    #[test]
    fn moved_commands_keep_their_opcodes() {
        let commands = level_commands(["sleep", "made_up", "jump"]);
        for (raw, want) in [
            (&[0, 4, 0, 7][..], CommandKind::Sleep { frames: 7 }),
            (
                &[1, 4, 2, 3],
                CommandKind::Unknown {
                    opcode: 1,
                    data: vec![2, 3],
                },
            ),
            (
                &[2, 8, 0, 0, 0x15, 0, 0, 0],
                CommandKind::Jump {
                    target: 0x1500_0000,
                },
            ),
            (
                &[3, 4, 0, 0],
                CommandKind::Unknown {
                    opcode: 3,
                    data: vec![0, 0],
                },
            ),
        ] {
            let command = LevelScriptCommand::parse_decomp(raw, &commands).unwrap();
            assert_eq!(command.kind, want);
            assert_eq!(command.to_bytes(), raw);
        }
    }
}
