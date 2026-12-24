use crate::commands::CommandTable;
use crate::segments::{SegmentBanks, split_segmented};
use quad64_core::{Quad64CoreError, Result};

const MAX_CALL_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BehaviorCommandKind {
    Begin {
        obj_type: u8,
    },
    Call {
        target: u32,
    },
    Return,
    Goto {
        target: u32,
    },
    BeginRepeat {
        count: u16,
    },
    EndRepeat,
    EndRepeatContinue,
    BeginLoop,
    EndLoop,
    Break,
    Break2,
    CallNative {
        function: u32,
    },
    AddFloat {
        field: u8,
        value: u16,
    },
    SetFloat {
        field: u8,
        value: u16,
    },
    AddInt {
        field: u8,
        value: i16,
    },
    SetInt {
        field: u8,
        value: i16,
    },
    OrInt {
        field: u8,
        value: u16,
    },
    Delay {
        frames: u16,
    },
    OrLong {
        field: u8,
        value: u32,
    },
    SpawnWaterDroplet {
        params: u32,
    },
    CallIndexed {
        index: u16,
    },
    RandomizeObject,
    BitClear {
        field: u8,
        value: u16,
    },
    SetIntRandRshift {
        field: u8,
        min: u16,
        shift: u16,
    },
    SetRandomFloat {
        field: u8,
        min: u16,
        range: u16,
    },
    SetRandomInt {
        field: u8,
        min: u16,
        range: u16,
    },
    AddRandomFloat {
        field: u8,
        min: u16,
        range: u16,
    },
    AddIntRandRshift {
        field: u8,
        min: u16,
        shift: u16,
    },
    Nop {
        opcode: u8,
    },
    SetModel {
        model_id: u16,
    },
    SpawnChild {
        model_id: u32,
        behavior: u32,
    },
    Deactivate,
    DropToFloor,
    SumFloat {
        dest: u8,
        a: u8,
        b: u8,
    },
    SumInt {
        dest: u8,
        a: u8,
        b: u8,
    },
    Billboard,
    Hide,
    SetHitbox {
        radius: u16,
        height: u16,
    },
    Nop24,
    CycleCounter {
        field: u8,
    },
    BeginRepeatByte {
        count: u8,
    },
    SetWord {
        field: u8,
        value: u32,
    },
    Animate {
        index: u8,
    },
    SpawnChildWithParam {
        bparam: u16,
        model_id: u32,
        behavior: u32,
    },
    LoadCollisionData {
        address: u32,
    },
    SetHitboxWithOffset {
        radius: u16,
        height: u16,
        down_offset: u16,
    },
    SpawnObj {
        model_id: u32,
        behavior: u32,
    },
    SetHome,
    SetHurtbox {
        radius: u16,
        height: u16,
    },
    SetInteractType {
        value: u32,
    },
    SetObjPhysics {
        wall_hitbox_radius: u16,
        gravity: u16,
        bounciness: u16,
        drag_strength: u16,
        friction: u16,
        buoyancy: u16,
    },
    SetInteractSubtype {
        value: u32,
    },
    ScaleUniform {
        percent: u16,
    },
    ParentBitClear {
        field: u8,
        value: u32,
    },
    AnimateTexture {
        field: u8,
        rate: u16,
    },
    DisableRendering,
    SetIntUnused {
        field: u8,
        value: u32,
    },
    Unknown {
        opcode: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BehaviorCommand {
    pub seg_address: u32,
    pub rom_address: Option<u32>,
    pub bytes: Vec<u8>,
    pub kind: BehaviorCommandKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BehaviorScript {
    pub address: u32,
    pub commands: Vec<BehaviorCommand>,
}

pub fn behavior_command_length(opcode: u8) -> usize {
    match opcode {
        0x02 | 0x04 | 0x0C | 0x13 | 0x16 | 0x17 | 0x23 | 0x27 | 0x2A | 0x2E | 0x2F | 0x36
        | 0x37 => 0x08,
        0x1C | 0x29 | 0x2B | 0x2C => 0x0C,
        0x30 => 0x14,
        _ => 0x04,
    }
}

pub fn behavior_field_offset(field: u8) -> u32 {
    field as u32 * 4 + 0x88
}

struct Args<'a>(&'a [u8]);

impl Args<'_> {
    fn u8(&self, o: usize) -> Result<u8> {
        self.0.get(o).copied().ok_or(self.oob(o, 1))
    }

    fn u16(&self, o: usize) -> Result<u16> {
        self.0
            .get(o..o + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .ok_or(self.oob(o, 2))
    }

    fn u32(&self, o: usize) -> Result<u32> {
        self.0
            .get(o..o + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or(self.oob(o, 4))
    }

    fn oob(&self, offset: usize, len: usize) -> Quad64CoreError {
        Quad64CoreError::OutOfBounds { offset, len }
    }
}

pub fn decode_behavior_command(bytes: &[u8]) -> Result<BehaviorCommandKind> {
    use BehaviorCommandKind as K;
    let a = Args(bytes);
    let op = a.u8(0)?;
    Ok(match op {
        0x00 => K::Begin { obj_type: a.u8(1)? },
        0x02 => K::Call { target: a.u32(4)? },
        0x03 => K::Return,
        0x04 => K::Goto { target: a.u32(4)? },
        0x05 => K::BeginRepeat { count: a.u16(2)? },
        0x06 => K::EndRepeat,
        0x07 => K::EndRepeatContinue,
        0x08 => K::BeginLoop,
        0x09 => K::EndLoop,
        0x0A => K::Break,
        0x0B => K::Break2,
        0x0C => K::CallNative {
            function: a.u32(4)?,
        },
        0x0D => K::AddFloat {
            field: a.u8(1)?,
            value: a.u16(2)?,
        },
        0x0E => K::SetFloat {
            field: a.u8(1)?,
            value: a.u16(2)?,
        },
        0x0F => K::AddInt {
            field: a.u8(1)?,
            value: a.u16(2)? as i16,
        },
        0x10 => K::SetInt {
            field: a.u8(1)?,
            value: a.u16(2)? as i16,
        },
        0x11 => K::OrInt {
            field: a.u8(1)?,
            value: a.u16(2)?,
        },
        0x12 => K::BitClear {
            field: a.u8(1)?,
            value: a.u16(2)?,
        },
        0x13 => K::SetIntRandRshift {
            field: a.u8(1)?,
            min: a.u16(2)?,
            shift: a.u16(4)?,
        },
        0x14 => K::SetRandomFloat {
            field: a.u8(1)?,
            min: a.u16(2)?,
            range: a.u16(4)?,
        },
        0x15 => K::SetRandomInt {
            field: a.u8(1)?,
            min: a.u16(2)?,
            range: a.u16(4)?,
        },
        0x16 => K::AddRandomFloat {
            field: a.u8(1)?,
            min: a.u16(2)?,
            range: a.u16(4)?,
        },
        0x17 => K::AddIntRandRshift {
            field: a.u8(1)?,
            min: a.u16(2)?,
            shift: a.u16(4)?,
        },
        0x18..=0x1A => K::Nop { opcode: op },
        0x1B => K::SetModel {
            model_id: a.u16(2)?,
        },
        0x1C => K::SpawnChild {
            model_id: a.u32(4)?,
            behavior: a.u32(8)?,
        },
        0x1D => K::Deactivate,
        0x1E => K::DropToFloor,
        0x1F => K::SumFloat {
            dest: a.u8(1)?,
            a: a.u8(2)?,
            b: a.u8(3)?,
        },
        0x20 => K::SumInt {
            dest: a.u8(1)?,
            a: a.u8(2)?,
            b: a.u8(3)?,
        },
        0x21 => K::Billboard,
        0x22 => K::Hide,
        0x23 => K::SetHitbox {
            radius: a.u16(4)?,
            height: a.u16(6)?,
        },
        0x24 => K::Nop24,
        0x25 => K::CycleCounter { field: a.u8(1)? },
        0x26 => K::BeginRepeatByte { count: a.u8(1)? },
        0x27 => K::SetWord {
            field: a.u8(1)?,
            value: a.u32(4)?,
        },
        0x28 => K::Animate { index: a.u8(1)? },
        0x29 => K::SpawnChildWithParam {
            bparam: a.u16(2)?,
            model_id: a.u32(4)?,
            behavior: a.u32(8)?,
        },
        0x2A => K::LoadCollisionData { address: a.u32(4)? },
        0x2B => K::SetHitboxWithOffset {
            radius: a.u16(4)?,
            height: a.u16(6)?,
            down_offset: a.u16(8)?,
        },
        0x2C => K::SpawnObj {
            model_id: a.u32(4)?,
            behavior: a.u32(8)?,
        },
        0x2D => K::SetHome,
        0x2E => K::SetHurtbox {
            radius: a.u16(4)?,
            height: a.u16(6)?,
        },
        0x2F => K::SetInteractType { value: a.u32(4)? },
        0x30 => K::SetObjPhysics {
            wall_hitbox_radius: a.u16(4)?,
            gravity: a.u16(6)?,
            bounciness: a.u16(8)?,
            drag_strength: a.u16(10)?,
            friction: a.u16(12)?,
            buoyancy: a.u16(14)?,
        },
        0x31 => K::SetInteractSubtype { value: a.u32(4)? },
        0x32 => K::ScaleUniform { percent: a.u16(2)? },
        0x33 => K::ParentBitClear {
            field: a.u8(1)?,
            value: a.u32(4)?,
        },
        0x34 => K::AnimateTexture {
            field: a.u8(1)?,
            rate: a.u16(2)?,
        },
        0x35 => K::DisableRendering,
        0x36 => K::SetIntUnused {
            field: a.u8(1)?,
            value: a.u32(4)?,
        },
        _ => K::Unknown { opcode: op },
    })
}

pub(crate) const BEHAVIOR_HANDLER_PREFIX: &str = "bhv_cmd_";
const UNKNOWN_LENGTH: usize = 4;
const OR_LONG: u8 = 0x12;
const BIT_CLEAR: u8 = 0x13;
const ADD_INT_RAND_RSHIFT: u8 = 0x18;
const CALL_INDEXED: u8 = 0x38;
const RANDOMIZE_OBJECT: u8 = 0x39;
const NOP_3: u8 = 0x3A;

pub(crate) const BEHAVIOR_HANDLERS: [&str; 0x3B] = [
    "begin",
    "delay",
    "call",
    "return",
    "goto",
    "begin_repeat",
    "end_repeat",
    "end_repeat_continue",
    "begin_loop",
    "end_loop",
    "break",
    "break_unused",
    "call_native",
    "add_float",
    "set_float",
    "add_int",
    "set_int",
    "or_int",
    "or_long",
    "bit_clear",
    "set_int_rand_rshift",
    "set_random_float",
    "set_random_int",
    "add_random_float",
    "add_int_rand_rshift",
    "nop_1",
    "nop_2",
    "set_model",
    "spawn_child",
    "deactivate",
    "drop_to_floor",
    "sum_float",
    "sum_int",
    "billboard",
    "hide",
    "set_hitbox",
    "nop_4",
    "delay_var",
    "begin_repeat_unused",
    "load_animations",
    "animate",
    "spawn_child_with_param",
    "load_collision_data",
    "set_hitbox_with_offset",
    "spawn_obj",
    "set_home",
    "set_hurtbox",
    "set_interact_type",
    "set_obj_physics",
    "set_interact_subtype",
    "scale",
    "parent_bit_clear",
    "animate_texture",
    "disable_rendering",
    "set_int_unused",
    "spawn_water_droplet",
    "call_indexed",
    "randomize_object",
    "nop_3",
];

fn known_tables() -> [Vec<&'static str>; 3] {
    let (before, after) = BEHAVIOR_HANDLERS[..CALL_INDEXED as usize].split_at(OR_LONG as usize);
    let (random_and_nops, last) = after[2..].split_at(0x1B - BIT_CLEAR as usize - 1);
    [
        [before, after].concat(),
        [before, &["bit_clear"], random_and_nops, &["nop_3"], last].concat(),
        [before, &["or_long"], random_and_nops, &["nop_3"], last].concat(),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BehaviorFormat {
    pub has_packed_addresses: bool,
    pub commands: CommandTable,
    pub lengths: Vec<Option<usize>>,
}

impl BehaviorFormat {
    pub fn from_handlers<'a>(
        handlers: impl IntoIterator<Item = &'a str>,
        lengths: Vec<Option<usize>>,
    ) -> Self {
        let mut format = Self::unchecked(handlers, lengths);
        for opcode in format.contradictions() {
            format.commands.forget(opcode);
        }
        format
    }

    pub fn from_lengths(lengths: Vec<Option<usize>>) -> Self {
        let mut format = known_tables()
            .into_iter()
            .map(|handlers| Self::unchecked(handlers, lengths.clone()))
            .min_by_key(|format| format.contradictions().len())
            .expect("there are known tables");
        for opcode in format.contradictions() {
            format.commands.forget_name(opcode);
        }
        format
    }

    fn unchecked<'a>(
        handlers: impl IntoIterator<Item = &'a str>,
        lengths: Vec<Option<usize>>,
    ) -> Self {
        let commands = CommandTable::new(handlers, &BEHAVIOR_HANDLERS);
        let call_native = commands.names().position(|name| name == "call_native");
        let native_length = call_native.and_then(|opcode| *lengths.get(opcode)?);
        Self {
            has_packed_addresses: native_length != Some(8),
            commands,
            lengths,
        }
    }

    fn contradictions(&self) -> Vec<usize> {
        let is_wrong = |opcode: usize, length: usize| {
            let standard = self.commands.standard_opcode(opcode as u8);
            standard.is_some_and(|s| self.standard_length(s) != length)
        };
        self.lengths
            .iter()
            .enumerate()
            .filter_map(|(opcode, length)| is_wrong(opcode, (*length)?).then_some(opcode))
            .collect()
    }

    fn standard_length(&self, standard: u8) -> usize {
        match standard {
            0x0C | 0x37 if self.has_packed_addresses => 0x04,
            OR_LONG | 0x31 | 0x33 | 0x37 => 0x08,
            BIT_CLEAR | CALL_INDEXED | RANDOMIZE_OBJECT | NOP_3 => 0x04,
            0x14..=ADD_INT_RAND_RSHIFT => 0x08,
            original => behavior_command_length(original),
        }
    }

    pub fn command_length(&self, opcode: u8) -> usize {
        match self.commands.standard_opcode(opcode) {
            Some(standard) => self.standard_length(standard),
            None => {
                let length = self.lengths.get(opcode as usize).copied().flatten();
                length.unwrap_or(UNKNOWN_LENGTH)
            }
        }
    }

    pub fn decode(&self, bytes: &[u8]) -> Result<BehaviorCommandKind> {
        use BehaviorCommandKind as K;
        let a = Args(bytes);
        let address = || {
            if self.has_packed_addresses {
                a.u32(0).map(|w| 0x8000_0000 | (w & 0x00FF_FFFF))
            } else {
                a.u32(4)
            }
        };
        let opcode = a.u8(0)?;
        let Some(standard) = self.commands.standard_opcode(opcode) else {
            return Ok(K::Unknown { opcode });
        };
        Ok(match standard {
            0x01 => K::Delay { frames: a.u16(2)? },
            0x0C => K::CallNative {
                function: address()?,
            },
            OR_LONG => K::OrLong {
                field: a.u8(1)?,
                value: a.u32(4)?,
            },
            0x19 | 0x1A | NOP_3 => K::Nop { opcode },
            0x37 => K::SpawnWaterDroplet { params: address()? },
            CALL_INDEXED => K::CallIndexed { index: a.u16(2)? },
            RANDOMIZE_OBJECT => K::RandomizeObject,
            _ => {
                let mut original = bytes.to_vec();
                original[0] = match standard {
                    BIT_CLEAR..=ADD_INT_RAND_RSHIFT => standard - 1,
                    _ => standard,
                };
                decode_behavior_command(&original)?
            }
        })
    }
}

impl BehaviorCommandKind {
    pub fn ends_script(&self) -> bool {
        use BehaviorCommandKind as K;
        matches!(
            self,
            K::Return | K::Goto { .. } | K::EndRepeat | K::EndLoop | K::Break | K::Break2
        )
    }

    pub fn jump_target(&self) -> Option<u32> {
        match self {
            Self::Call { target } | Self::Goto { target } => Some(*target),
            _ => None,
        }
    }

    pub fn description(&self) -> String {
        use BehaviorCommandKind as K;
        let f = |field: &u8| format!("{:02X}", behavior_field_offset(*field));
        let pct = |v: &u16| *v as f32 / 100.0;
        match self {
            K::Begin { obj_type } => format!("Start Behavior (Object type = {obj_type})"),
            K::Call { target } => format!("Jump & link to address 0x{target:08X}"),
            K::Return => "Return back from jump & link".into(),
            K::Goto { target } => format!("Jump to address 0x{target:08X}"),
            K::BeginRepeat { count } => format!("Loop {count} times"),
            K::EndRepeatContinue => "Infinite loop (jump back 4 bytes)".into(),
            K::BeginLoop => "Start of loop".into(),
            K::EndRepeat | K::EndLoop => "End of loop".into(),
            K::Break | K::Break2 => "End behavior script".into(),
            K::CallNative { function } => format!("Call ASM function 0x{function:08X}"),
            K::AddFloat { field, value } => format!("Add (float){value} to the value at obj->_0x{}", f(field)),
            K::SetFloat { field, value } => format!("(Set value) obj->_0x{} = (float){value}", f(field)),
            K::AddInt { field, value } => format!("Add {value} to the value at obj->_0x{}", f(field)),
            K::SetInt { field, value } => format!("(Set value) obj->_0x{} = {value}", f(field)),
            K::OrInt { field, value } => format!("(Set bits) obj->_0x{} |= 0x{value:04X}", f(field)),
            K::Delay { frames } => format!("Wait for {frames} frames"),
            K::OrLong { field, value } => format!("(Set bits) obj->_0x{} |= 0x{value:08X}", f(field)),
            K::SpawnWaterDroplet { params } => {
                format!("Spawn water droplet with parameters at 0x{params:08X}")
            }
            K::CallIndexed { index } => format!("Call the action function of the object with argument {index}"),
            K::RandomizeObject => "Randomize the object".into(),
            K::BitClear { field, value } => {
                format!("(Clear bits) obj->_0x{} &= (0x{value:04X} ^ 0xFFFF)", f(field))
            }
            K::SetIntRandRshift { field, min, shift } => {
                format!("(Set RNG) obj->_0x{} = {min} + (randU16() >> {shift})", f(field))
            }
            K::SetRandomFloat { field, min, range } => {
                format!("(Set float from multi) obj->_0x{} = (float){min} * (float){range})", f(field))
            }
            K::SetRandomInt { field, min, range } => format!(
                "(Set float RNG from multi) obj->_0x{} = (float){min} + (randFloat() * (float){range})",
                f(field)
            ),
            K::AddRandomFloat { field, min, range } => format!(
                "(Set float RNG from add) obj->_0x{} = (float){min} + randFloat() + (float){range}",
                f(field)
            ),
            K::AddIntRandRshift { field, min, shift } => format!(
                "(Set RNG) obj->_0x{0} = (obj->_0x{0} + {min}) + (randU16() >> {shift})",
                f(field)
            ),
            K::Nop { .. } => "Do nothing".into(),
            K::SetModel { model_id } => format!("Set Model ID to 0x{model_id:04X}"),
            K::SpawnChild { model_id, behavior } => {
                format!("Spawn child object (Model ID = 0x{model_id:04X}, Behavior = 0x{behavior:08X}")
            }
            K::Deactivate => "Deactivate object".into(),
            K::DropToFloor => "Drop object to ground, and object->_0xEC |= 0x2".into(),
            K::SumFloat { dest, a, b } => format!(
                "(Add floats) obj->_0x{} = (float)obj->_0x{} + (float)obj->_0x{}",
                f(dest),
                f(a),
                f(b)
            ),
            K::SumInt { dest, a, b } => {
                format!("(Add values) obj->_0x{} = obj->_0x{} + obj->_0x{}", f(dest), f(a), f(b))
            }
            K::Billboard => "Set billboarding flag in graph flags (obj->_0x02 |= 0x04)".into(),
            K::Hide => "Set 0x10 flag in graph flags (obj->_0x02 |= 0x10)".into(),
            K::SetHitbox { radius, height } => {
                format!("Set Collision sphere size (XZ radius = {radius}, Y radius = {height})")
            }
            K::Nop24 => "Do nothing. (Unused function)".into(),
            K::CycleCounter { field } => format!(
                "obj->_0x1F4 = ((obj->_0x1F4 < (obj->_0x{} - 1)) ? obj->_0x1F4 + 1 : 0)",
                f(field)
            ),
            K::BeginRepeatByte { count } => format!("Loop {count} times"),
            K::SetWord { field, value } => format!("(Set word) obj->_0x{} = 0x{value:08X}", f(field)),
            K::Animate { index } => format!("Set obj->_0x3C from (obj->_0x120 + 0x{:X})", *index as u32 * 4),
            K::SpawnChildWithParam { bparam, model_id, behavior } => format!(
                "Spawn child object (Model ID = 0x{model_id:04X}, Behavior = 0x{behavior:08X}, B.Param = 0x{bparam:04X}"
            ),
            K::LoadCollisionData { address } => {
                format!("Set collision address (obj->_0x218) from address 0x{address:08X}")
            }
            K::SetHitboxWithOffset { radius, height, down_offset } => format!(
                "Set Collision sphere size (XZ radius = {radius}, Y radius = {height}, obj->_0x208 = {down_offset})"
            ),
            K::SpawnObj { model_id, behavior } => format!(
                "(Spawn child object) obj->_0x6C = (Model ID = 0x{model_id:04X}, Behavior = 0x{behavior:08X}"
            ),
            K::SetHome => {
                "Set inital position. (Used in Dorrie, Fly guys, etc. to determine in which range they can move)".into()
            }
            K::SetHurtbox { radius, height } => {
                format!("obj->_0x200 = (float){radius:04X}, obj->_0x204 = (float){height:04X}")
            }
            K::SetInteractType { value } => format!("(Set interaction value) obj->_0x130 = 0x{value:08X}"),
            K::SetObjPhysics { wall_hitbox_radius, gravity, bounciness, drag_strength, friction, buoyancy } => format!(
                "(Set gravity) obj->_0x128 = {wall_hitbox_radius}f, obj->_0xE8 = {}f, obj->_0x158 = {}f, obj->_0x12C = {}f, obj->_0x170 = {}f, obj->_0x174 = {}f",
                pct(gravity),
                pct(bounciness),
                pct(drag_strength),
                pct(friction),
                pct(buoyancy)
            ),
            K::SetInteractSubtype { value } => format!("obj->_0x190 = 0x{value:08X}"),
            K::ScaleUniform { percent } => format!("Set uniform scaling to {}%", pct(percent)),
            K::ParentBitClear { field, value } => {
                format!("(Clear flags in child) obj->_0x68->_0x{} &= ~0x{value:08X}", f(field))
            }
            K::AnimateTexture { field, rate } => format!(
                "(Increment texture animate rate) if((*0x8032D5D4) / {rate} == 0) obj->_0x{}++",
                f(field)
            ),
            K::DisableRendering => "(Clear lsb of graph flags) obj->_0x2 &= 0xFFFE".into(),
            K::SetIntUnused { field, value } => format!("obj->_0x{} = {:04X}", f(field), *value as u16),
            K::Unknown { .. } => "Unknown command".into(),
        }
    }
}

impl BehaviorCommand {
    pub fn opcode(&self) -> u8 {
        self.bytes[0]
    }

    pub fn description(&self) -> String {
        self.kind.description()
    }
}

pub fn parse_behavior_script(banks: &SegmentBanks, address: u32) -> Result<BehaviorScript> {
    let mut commands = Vec::new();
    let (segment, offset) = split_segmented(address);
    parse_into(banks, segment, offset, &mut commands, 0)?;
    Ok(BehaviorScript { address, commands })
}

fn parse_into(
    banks: &SegmentBanks,
    segment: u8,
    mut offset: u32,
    out: &mut Vec<BehaviorCommand>,
    depth: usize,
) -> Result<()> {
    if segment == 0 {
        return Ok(());
    }
    if depth > MAX_CALL_DEPTH {
        return Err(Quad64CoreError::InvalidData(format!(
            "behavior script call depth exceeds {MAX_CALL_DEPTH} at 0x{segment:02X}{offset:06X}"
        )));
    }
    let data = banks
        .data(segment, None)
        .ok_or(Quad64CoreError::UnmappedSegment { segment })?
        .clone();
    let dialect = banks.dialect();
    loop {
        let start = offset as usize;
        let opcode = *data.get(start).ok_or(Quad64CoreError::OutOfBounds {
            offset: start,
            len: 1,
        })?;
        let len = dialect.behavior_command_length(opcode);
        let bytes = data[start..(start + len).min(data.len())].to_vec();
        let kind = dialect.parse_behavior_command(&bytes).map_err(|_| {
            Quad64CoreError::InvalidData(format!(
                "behavior command 0x{opcode:02X} at 0x{segment:02X}{offset:06X} is truncated to {} bytes",
                bytes.len()
            ))
        })?;
        out.push(BehaviorCommand {
            seg_address: (segment as u32) << 24 | offset,
            rom_address: banks.resolve_parts(segment, offset, None).ok(),
            bytes,
            kind,
        });
        if let Some(target) = kind.jump_target() {
            let (seg, off) = split_segmented(target);
            if !dialect.follows_visited_behavior() && out.iter().any(|c| c.seg_address == target) {
                if kind.ends_script() {
                    return Ok(());
                }
                offset += len as u32;
                continue;
            }
            parse_into(banks, seg, off, out, depth + 1)?;
        }
        if dialect.behavior_ends(&kind) {
            return Ok(());
        }
        offset += len as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segments::SegmentBank;
    use std::sync::Arc;

    fn banks_with(data: Vec<u8>) -> SegmentBanks {
        let mut banks = SegmentBanks::new();
        banks.insert(
            0x13,
            SegmentBank {
                rom_start: 0x1000,
                is_compressed: false,
                data: Arc::new(data),
            },
            None,
        );
        banks
    }

    #[test]
    fn lengths_match_original_table() {
        assert_eq!(behavior_command_length(0x30), 0x14);
        assert_eq!(behavior_command_length(0x29), 0x0C);
        assert_eq!(behavior_command_length(0x37), 0x08);
        assert_eq!(behavior_command_length(0x31), 0x04);
        assert_eq!(behavior_command_length(0xFF), 0x04);
    }

    #[test]
    fn parses_calls_inline_and_stops_at_end() {
        let data = vec![
            0x00, 0x09, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x13, 0x00, 0x00, 0x18, 0x01, 0x02,
            0x03, 0x04, 0x0A, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x2D, 0x00, 0x00, 0x00,
            0x03, 0x00, 0x00, 0x00,
        ];
        let script = parse_behavior_script(&banks_with(data), 0x1300_0000).unwrap();
        let ops: Vec<u8> = script.commands.iter().map(|c| c.opcode()).collect();
        assert_eq!(ops, vec![0x00, 0x02, 0x2D, 0x03, 0x01, 0x0A]);
        assert_eq!(
            script.commands[4].kind,
            BehaviorCommandKind::Unknown { opcode: 0x01 }
        );
        assert_eq!(script.commands[4].bytes, vec![0x01, 0x02, 0x03, 0x04]);
        assert_eq!(script.commands[4].description(), "Unknown command");
        assert_eq!(script.commands[2].seg_address, 0x1300_0018);
        assert_eq!(script.commands[2].rom_address, Some(0x1018));
    }

    #[test]
    fn truncated_field_reads_fail_like_original() {
        let data = vec![0x15, 0x1B, 0x00, 0x02, 0x0A, 0x00, 0x00, 0x00];
        assert!(parse_behavior_script(&banks_with(data), 0x1300_0000).is_err());
    }

    #[test]
    fn descriptions_match_original_formatting() {
        let k = decode_behavior_command(&[
            0x30, 0, 0, 0, 0x00, 0x1E, 0xFE, 0x70, 0xFF, 0xCE, 0x03, 0xE8, 0x03, 0xE8, 0x00, 0xC8,
            0, 0, 0, 0,
        ])
        .unwrap();
        assert_eq!(
            k.description(),
            "(Set gravity) obj->_0x128 = 30f, obj->_0xE8 = 651.36f, obj->_0x158 = 654.86f, obj->_0x12C = 10f, obj->_0x170 = 10f, obj->_0x174 = 2f"
        );
        assert_eq!(
            decode_behavior_command(&[0x10, 0x2A, 0xFF, 0xFF])
                .unwrap()
                .description(),
            "(Set value) obj->_0x130 = -1"
        );
        assert_eq!(
            decode_behavior_command(&[0x36, 0x01, 0, 0, 0x12, 0x34, 0xAB, 0xCD])
                .unwrap()
                .description(),
            "obj->_0x8C = ABCD"
        );
    }

    #[test]
    fn recursive_call_is_bounded() {
        let data = vec![0x02, 0x00, 0x00, 0x00, 0x13, 0x00, 0x00, 0x00];
        assert!(parse_behavior_script(&banks_with(data), 0x1300_0000).is_err());
    }

    #[test]
    fn decomp_opcodes_are_shifted() {
        use BehaviorCommandKind as K;
        let decode = |raw: &[u8]| {
            let format = BehaviorFormat::from_lengths(Vec::new());
            assert_eq!(format.command_length(raw[0]), raw.len());
            format.decode(raw).unwrap()
        };
        assert_eq!(
            decode(&[0x0C, 0x30, 1, 2]),
            K::CallNative {
                function: 0x8030_0102
            }
        );
        assert_eq!(
            decode(&[0x12, 1, 0, 0, 0, 1, 0, 2]),
            K::OrLong {
                field: 1,
                value: 0x1_0002
            }
        );
        assert_eq!(decode(&[0x13, 1, 0, 2]), K::BitClear { field: 1, value: 2 });
        assert_eq!(
            decode(&[0x18, 1, 0, 2, 0, 3, 0, 0]),
            K::AddIntRandRshift {
                field: 1,
                min: 2,
                shift: 3
            }
        );
        assert_eq!(
            decode(&[0x33, 1, 0, 0, 0, 0, 0, 4]),
            K::ParentBitClear { field: 1, value: 4 }
        );
    }

    fn known_lengths(table: usize, native: usize) -> Vec<Option<usize>> {
        let mut lengths = vec![None; 0x38];
        lengths[0x0C] = Some(native);
        let format = BehaviorFormat::unchecked(known_tables()[table].iter().copied(), lengths);
        (0..0x38)
            .map(|op| Some(format.command_length(op)))
            .collect()
    }

    #[test]
    fn handler_lengths_tell_forks_apart() {
        use BehaviorCommandKind as K;
        let native = K::CallNative {
            function: 0x8030_0102,
        };
        for (length, raw) in [
            (8, &[0x0C, 0, 0, 0, 0x80, 0x30, 1, 2][..]),
            (4, &[0x0C, 0x30, 1, 2]),
        ] {
            for (table, names) in known_tables().iter().enumerate() {
                let format = BehaviorFormat::from_lengths(known_lengths(table, length));
                assert!(format.commands.names().eq(names.iter().copied()));
                assert_eq!(names.len(), 0x38);
                assert_eq!(format.commands.name(0x1B), Some("set_model"));
                assert_eq!(format.command_length(0x0C), raw.len());
                assert_eq!(format.decode(raw).unwrap(), native);
            }
        }
    }

    #[test]
    fn commands_follow_their_handlers() {
        use BehaviorCommandKind as K;
        let format = BehaviorFormat::from_handlers(
            [
                "randomize_object",
                "made_up",
                "call_indexed",
                "begin",
                "hide",
            ],
            vec![None, Some(12), None, Some(4), Some(8)],
        );
        for (raw, length, want) in [
            ([0, 0, 0, 0], 4, K::RandomizeObject),
            ([1, 0, 0, 0], 12, K::Unknown { opcode: 1 }),
            ([2, 0, 0, 7], 4, K::CallIndexed { index: 7 }),
            ([3, 4, 0, 0], 4, K::Begin { obj_type: 4 }),
            ([4, 0, 0, 0], 8, K::Unknown { opcode: 4 }),
            ([5, 0, 0, 0], 4, K::Unknown { opcode: 5 }),
        ] {
            assert_eq!(format.command_length(raw[0]), length);
            assert_eq!(format.decode(&raw).unwrap(), want);
        }
        assert_eq!(format.commands.name(4), Some("hide"));
    }

    #[test]
    fn contradicted_guesses_are_dropped() {
        let mut lengths = known_lengths(2, 4);
        lengths[0x36] = Some(4);
        let format = BehaviorFormat::from_lengths(lengths);
        assert_eq!(format.commands.name(0x12), Some("or_long"));
        assert_eq!(format.commands.name(0x36), None);
        assert_eq!(format.command_length(0x36), 4);
    }
}
