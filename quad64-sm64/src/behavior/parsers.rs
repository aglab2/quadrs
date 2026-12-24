use super::{Args, BehaviorCommandKind};
use BehaviorCommandKind as K;
use quad64_core::Result;

type Decode = fn(&Args) -> Result<BehaviorCommandKind>;

#[derive(Debug)]
pub struct BehaviorParser {
    pub(super) handler: &'static str,
    pub(super) vanilla_opcode: Option<u8>,
    pub(super) length: usize,
    pub(super) decode: Option<Decode>,
}

impl PartialEq for BehaviorParser {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for BehaviorParser {}

impl BehaviorParser {
    const fn vanilla(opcode: u8, handler: &'static str, length: usize, decode: Decode) -> Self {
        Self {
            handler,
            vanilla_opcode: Some(opcode),
            length,
            decode: Some(decode),
        }
    }

    const fn opaque(opcode: u8, handler: &'static str, length: usize) -> Self {
        Self {
            handler,
            vanilla_opcode: Some(opcode),
            length,
            decode: None,
        }
    }

    const fn custom(handler: &'static str, length: usize, decode: Decode) -> Self {
        Self {
            handler,
            vanilla_opcode: None,
            length,
            decode: Some(decode),
        }
    }

    pub(super) fn fits(&self, length: Option<usize>) -> bool {
        length.is_none_or(|length| length == self.length)
    }
}

fn nop(a: &Args) -> Result<K> {
    Ok(K::Nop { opcode: a.u8(0)? })
}

fn set_random_float(a: &Args) -> Result<K> {
    Ok(K::SetRandomFloat {
        field: a.u8(1)?,
        min: a.u16(2)?,
        range: a.u16(4)?,
    })
}

fn set_random_int(a: &Args) -> Result<K> {
    Ok(K::SetRandomInt {
        field: a.u8(1)?,
        min: a.u16(2)?,
        range: a.u16(4)?,
    })
}

fn set_interact_subtype(a: &Args) -> Result<K> {
    Ok(K::SetInteractSubtype { value: a.u32(4)? })
}

fn parent_bit_clear(a: &Args) -> Result<K> {
    Ok(K::ParentBitClear {
        field: a.u8(1)?,
        value: a.u32(4)?,
    })
}

fn call_native(a: &Args) -> Result<K> {
    Ok(K::CallNative {
        function: a.u32(4)?,
    })
}

/// The original editor does not decode the opaque commands and its lengths of 0x14, 0x15, 0x31 and 0x33 are too short.
pub(super) static VANILLA: [BehaviorParser; 0x38] = {
    use BehaviorParser as P;
    [
        P::vanilla(0x00, "begin", 0x04, |a| Ok(K::Begin { obj_type: a.u8(1)? })),
        P::opaque(0x01, "delay", 0x04),
        P::vanilla(0x02, "call", 0x08, |a| Ok(K::Call { target: a.u32(4)? })),
        P::vanilla(0x03, "return", 0x04, |_| Ok(K::Return)),
        P::vanilla(0x04, "goto", 0x08, |a| Ok(K::Goto { target: a.u32(4)? })),
        P::vanilla(0x05, "begin_repeat", 0x04, |a| {
            Ok(K::BeginRepeat { count: a.u16(2)? })
        }),
        P::vanilla(0x06, "end_repeat", 0x04, |_| Ok(K::EndRepeat)),
        P::vanilla(0x07, "end_repeat_continue", 0x04, |_| {
            Ok(K::EndRepeatContinue)
        }),
        P::vanilla(0x08, "begin_loop", 0x04, |_| Ok(K::BeginLoop)),
        P::vanilla(0x09, "end_loop", 0x04, |_| Ok(K::EndLoop)),
        P::vanilla(0x0A, "break", 0x04, |_| Ok(K::Break)),
        P::vanilla(0x0B, "break_unused", 0x04, |_| Ok(K::Break2)),
        P::vanilla(0x0C, "call_native", 0x08, call_native),
        P::vanilla(0x0D, "add_float", 0x04, |a| {
            Ok(K::AddFloat {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        }),
        P::vanilla(0x0E, "set_float", 0x04, |a| {
            Ok(K::SetFloat {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        }),
        P::vanilla(0x0F, "add_int", 0x04, |a| {
            Ok(K::AddInt {
                field: a.u8(1)?,
                value: a.u16(2)? as i16,
            })
        }),
        P::vanilla(0x10, "set_int", 0x04, |a| {
            Ok(K::SetInt {
                field: a.u8(1)?,
                value: a.u16(2)? as i16,
            })
        }),
        P::vanilla(0x11, "or_int", 0x04, |a| {
            Ok(K::OrInt {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        }),
        P::vanilla(0x12, "bit_clear", 0x04, |a| {
            Ok(K::BitClear {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        }),
        P::vanilla(0x13, "set_int_rand_rshift", 0x08, |a| {
            Ok(K::SetIntRandRshift {
                field: a.u8(1)?,
                min: a.u16(2)?,
                shift: a.u16(4)?,
            })
        }),
        P::vanilla(0x14, "set_random_float", 0x04, set_random_float),
        P::vanilla(0x15, "set_random_int", 0x04, set_random_int),
        P::vanilla(0x16, "add_random_float", 0x08, |a| {
            Ok(K::AddRandomFloat {
                field: a.u8(1)?,
                min: a.u16(2)?,
                range: a.u16(4)?,
            })
        }),
        P::vanilla(0x17, "add_int_rand_rshift", 0x08, |a| {
            Ok(K::AddIntRandRshift {
                field: a.u8(1)?,
                min: a.u16(2)?,
                shift: a.u16(4)?,
            })
        }),
        P::vanilla(0x18, "nop_1", 0x04, nop),
        P::vanilla(0x19, "nop_2", 0x04, nop),
        P::vanilla(0x1A, "nop_3", 0x04, nop),
        P::vanilla(0x1B, "set_model", 0x04, |a| {
            Ok(K::SetModel {
                model_id: a.u16(2)?,
            })
        }),
        P::vanilla(0x1C, "spawn_child", 0x0C, |a| {
            Ok(K::SpawnChild {
                model_id: a.u32(4)?,
                behavior: a.u32(8)?,
            })
        }),
        P::vanilla(0x1D, "deactivate", 0x04, |_| Ok(K::Deactivate)),
        P::vanilla(0x1E, "drop_to_floor", 0x04, |_| Ok(K::DropToFloor)),
        P::vanilla(0x1F, "sum_float", 0x04, |a| {
            Ok(K::SumFloat {
                dest: a.u8(1)?,
                a: a.u8(2)?,
                b: a.u8(3)?,
            })
        }),
        P::vanilla(0x20, "sum_int", 0x04, |a| {
            Ok(K::SumInt {
                dest: a.u8(1)?,
                a: a.u8(2)?,
                b: a.u8(3)?,
            })
        }),
        P::vanilla(0x21, "billboard", 0x04, |_| Ok(K::Billboard)),
        P::vanilla(0x22, "hide", 0x04, |_| Ok(K::Hide)),
        P::vanilla(0x23, "set_hitbox", 0x08, |a| {
            Ok(K::SetHitbox {
                radius: a.u16(4)?,
                height: a.u16(6)?,
            })
        }),
        P::vanilla(0x24, "nop_4", 0x04, |_| Ok(K::Nop24)),
        P::vanilla(0x25, "delay_var", 0x04, |a| {
            Ok(K::CycleCounter { field: a.u8(1)? })
        }),
        P::vanilla(0x26, "begin_repeat_unused", 0x04, |a| {
            Ok(K::BeginRepeatByte { count: a.u8(1)? })
        }),
        P::vanilla(0x27, "load_animations", 0x08, |a| {
            Ok(K::SetWord {
                field: a.u8(1)?,
                value: a.u32(4)?,
            })
        }),
        P::vanilla(0x28, "animate", 0x04, |a| {
            Ok(K::Animate { index: a.u8(1)? })
        }),
        P::vanilla(0x29, "spawn_child_with_param", 0x0C, |a| {
            Ok(K::SpawnChildWithParam {
                bparam: a.u16(2)?,
                model_id: a.u32(4)?,
                behavior: a.u32(8)?,
            })
        }),
        P::vanilla(0x2A, "load_collision_data", 0x08, |a| {
            Ok(K::LoadCollisionData { address: a.u32(4)? })
        }),
        P::vanilla(0x2B, "set_hitbox_with_offset", 0x0C, |a| {
            Ok(K::SetHitboxWithOffset {
                radius: a.u16(4)?,
                height: a.u16(6)?,
                down_offset: a.u16(8)?,
            })
        }),
        P::vanilla(0x2C, "spawn_obj", 0x0C, |a| {
            Ok(K::SpawnObj {
                model_id: a.u32(4)?,
                behavior: a.u32(8)?,
            })
        }),
        P::vanilla(0x2D, "set_home", 0x04, |_| Ok(K::SetHome)),
        P::vanilla(0x2E, "set_hurtbox", 0x08, |a| {
            Ok(K::SetHurtbox {
                radius: a.u16(4)?,
                height: a.u16(6)?,
            })
        }),
        P::vanilla(0x2F, "set_interact_type", 0x08, |a| {
            Ok(K::SetInteractType { value: a.u32(4)? })
        }),
        P::vanilla(0x30, "set_obj_physics", 0x14, |a| {
            Ok(K::SetObjPhysics {
                wall_hitbox_radius: a.u16(4)?,
                gravity: a.u16(6)?,
                bounciness: a.u16(8)?,
                drag_strength: a.u16(10)?,
                friction: a.u16(12)?,
                buoyancy: a.u16(14)?,
            })
        }),
        P::vanilla(0x31, "set_interact_subtype", 0x04, set_interact_subtype),
        P::vanilla(0x32, "scale", 0x04, |a| {
            Ok(K::ScaleUniform { percent: a.u16(2)? })
        }),
        P::vanilla(0x33, "parent_bit_clear", 0x04, parent_bit_clear),
        P::vanilla(0x34, "animate_texture", 0x04, |a| {
            Ok(K::AnimateTexture {
                field: a.u8(1)?,
                rate: a.u16(2)?,
            })
        }),
        P::vanilla(0x35, "disable_rendering", 0x04, |_| Ok(K::DisableRendering)),
        P::vanilla(0x36, "set_int_unused", 0x08, |a| {
            Ok(K::SetIntUnused {
                field: a.u8(1)?,
                value: a.u32(4)?,
            })
        }),
        P::opaque(0x37, "spawn_water_droplet", 0x08),
    ]
};

static HACKERSM64: [BehaviorParser; 10] = {
    use BehaviorParser as P;
    [
        P::vanilla(0x01, "delay", 0x04, |a| Ok(K::Delay { frames: a.u16(2)? })),
        P::vanilla(0x0C, "call_native", 0x04, |a| {
            Ok(K::CallNative {
                function: a.packed_address()?,
            })
        }),
        P::vanilla(0x0C, "call_native", 0x08, call_native),
        P::custom("or_long", 0x08, |a| {
            Ok(K::OrLong {
                field: a.u8(1)?,
                value: a.u32(4)?,
            })
        }),
        P::vanilla(0x14, "set_random_float", 0x08, set_random_float),
        P::vanilla(0x15, "set_random_int", 0x08, set_random_int),
        P::vanilla(0x31, "set_interact_subtype", 0x08, set_interact_subtype),
        P::vanilla(0x33, "parent_bit_clear", 0x08, parent_bit_clear),
        P::vanilla(0x37, "spawn_water_droplet", 0x04, |a| {
            Ok(K::SpawnWaterDroplet {
                params: a.packed_address()?,
            })
        }),
        P::vanilla(0x37, "spawn_water_droplet", 0x08, |a| {
            Ok(K::SpawnWaterDroplet { params: a.u32(4)? })
        }),
    ]
};

static MA2: [BehaviorParser; 1] = [BehaviorParser::custom("call_indexed", 0x04, |a| {
    Ok(K::CallIndexed { index: a.u16(2)? })
})];

static STAR_ROAD: [BehaviorParser; 1] = [BehaviorParser::custom("randomize_object", 0x04, |_| {
    Ok(K::RandomizeObject)
})];

pub(super) fn find_parser(handler: &str, length: Option<usize>) -> Option<&'static BehaviorParser> {
    let is_handler = |p: &&BehaviorParser| p.handler == handler;
    let mut changed = HACKERSM64.iter().filter(is_handler).peekable();
    if changed.peek().is_some() {
        return changed.find(|p| p.fits(length));
    }
    let mut others = VANILLA.iter().chain(&MA2).chain(&STAR_ROAD);
    others.find(|p| is_handler(p) && p.fits(length))
}
