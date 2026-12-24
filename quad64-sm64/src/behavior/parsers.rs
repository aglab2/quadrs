use super::{Args, BehaviorCommandKind};
use crate::listing::Field::{Byte as B, Half as H, Word as W};
use crate::listing::{HALF, Layout, Listing, TWO_WORDS, WORD};
use BehaviorCommandKind as K;
use quad64_core::Result;

const RANDOM: &[Layout] = &[&[B, B, H, H, B, B]];

type Decode = fn(&Args) -> Result<BehaviorCommandKind>;

#[derive(Debug)]
pub struct BehaviorParser {
    pub(super) handler: &'static str,
    pub(super) length: usize,
    pub(super) decode: Option<Decode>,
    pub(super) listing: Listing,
}

impl PartialEq for BehaviorParser {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for BehaviorParser {}

impl BehaviorParser {
    const fn opaque(handler: &'static str, length: usize) -> Self {
        Self {
            handler,
            length,
            decode: None,
            listing: Listing::PLAIN,
        }
    }

    const fn new(handler: &'static str, length: usize, decode: Decode) -> Self {
        Self {
            decode: Some(decode),
            ..Self::opaque(handler, length)
        }
    }

    const fn grouped(mut self, layouts: &'static [Layout]) -> Self {
        self.listing.layouts = layouts;
        self
    }

    const fn indented(mut self, change: i8) -> Self {
        self.listing.indent = change;
        self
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
        P::new("begin", 0x04, |a| Ok(K::Begin { obj_type: a.u8(1)? })).grouped(HALF),
        P::opaque("delay", 0x04).grouped(HALF),
        P::new("call", 0x08, |a| Ok(K::Call { target: a.u32(4)? }))
            .grouped(WORD)
            .indented(1),
        P::new("return", 0x04, |_| Ok(K::Return)).indented(-1),
        P::new("goto", 0x08, |a| Ok(K::Goto { target: a.u32(4)? })).grouped(WORD),
        P::new("begin_repeat", 0x04, |a| {
            Ok(K::BeginRepeat { count: a.u16(2)? })
        })
        .grouped(HALF)
        .indented(1),
        P::new("end_repeat", 0x04, |_| Ok(K::EndRepeat)).indented(-1),
        P::new("end_repeat_continue", 0x04, |_| Ok(K::EndRepeatContinue)),
        P::new("begin_loop", 0x04, |_| Ok(K::BeginLoop)).indented(1),
        P::new("end_loop", 0x04, |_| Ok(K::EndLoop)).indented(-1),
        P::new("break", 0x04, |_| Ok(K::Break)),
        P::new("break_unused", 0x04, |_| Ok(K::Break2)),
        P::new("call_native", 0x08, call_native).grouped(WORD),
        P::new("add_float", 0x04, |a| {
            Ok(K::AddFloat {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        })
        .grouped(HALF),
        P::new("set_float", 0x04, |a| {
            Ok(K::SetFloat {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        })
        .grouped(HALF),
        P::new("add_int", 0x04, |a| {
            Ok(K::AddInt {
                field: a.u8(1)?,
                value: a.u16(2)? as i16,
            })
        })
        .grouped(HALF),
        P::new("set_int", 0x04, |a| {
            Ok(K::SetInt {
                field: a.u8(1)?,
                value: a.u16(2)? as i16,
            })
        })
        .grouped(HALF),
        P::new("or_int", 0x04, |a| {
            Ok(K::OrInt {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        })
        .grouped(HALF),
        P::new("bit_clear", 0x04, |a| {
            Ok(K::BitClear {
                field: a.u8(1)?,
                value: a.u16(2)?,
            })
        })
        .grouped(HALF),
        P::new("set_int_rand_rshift", 0x08, |a| {
            Ok(K::SetIntRandRshift {
                field: a.u8(1)?,
                min: a.u16(2)?,
                shift: a.u16(4)?,
            })
        })
        .grouped(RANDOM),
        P::new("set_random_float", 0x04, set_random_float),
        P::new("set_random_int", 0x04, set_random_int),
        P::new("add_random_float", 0x08, |a| {
            Ok(K::AddRandomFloat {
                field: a.u8(1)?,
                min: a.u16(2)?,
                range: a.u16(4)?,
            })
        })
        .grouped(RANDOM),
        P::new("add_int_rand_rshift", 0x08, |a| {
            Ok(K::AddIntRandRshift {
                field: a.u8(1)?,
                min: a.u16(2)?,
                shift: a.u16(4)?,
            })
        })
        .grouped(RANDOM),
        P::new("nop_1", 0x04, nop),
        P::new("nop_2", 0x04, nop),
        P::new("nop_3", 0x04, nop),
        P::new("set_model", 0x04, |a| {
            Ok(K::SetModel {
                model_id: a.u16(2)?,
            })
        })
        .grouped(HALF),
        P::new("spawn_child", 0x0C, |a| {
            Ok(K::SpawnChild {
                model_id: a.u32(4)?,
                behavior: a.u32(8)?,
            })
        })
        .grouped(TWO_WORDS),
        P::new("deactivate", 0x04, |_| Ok(K::Deactivate)),
        P::new("drop_to_floor", 0x04, |_| Ok(K::DropToFloor)),
        P::new("sum_float", 0x04, |a| {
            Ok(K::SumFloat {
                dest: a.u8(1)?,
                a: a.u8(2)?,
                b: a.u8(3)?,
            })
        }),
        P::new("sum_int", 0x04, |a| {
            Ok(K::SumInt {
                dest: a.u8(1)?,
                a: a.u8(2)?,
                b: a.u8(3)?,
            })
        }),
        P::new("billboard", 0x04, |_| Ok(K::Billboard)),
        P::new("hide", 0x04, |_| Ok(K::Hide)),
        P::new("set_hitbox", 0x08, |a| {
            Ok(K::SetHitbox {
                radius: a.u16(4)?,
                height: a.u16(6)?,
            })
        })
        .grouped(&[&[B, B, B, B, H, H]]),
        P::new("nop_4", 0x04, |_| Ok(K::Nop24)).grouped(HALF),
        P::new("delay_var", 0x04, |a| {
            Ok(K::CycleCounter { field: a.u8(1)? })
        }),
        P::new("begin_repeat_unused", 0x04, |a| {
            Ok(K::BeginRepeatByte { count: a.u8(1)? })
        }),
        P::new("load_animations", 0x08, |a| {
            Ok(K::SetWord {
                field: a.u8(1)?,
                value: a.u32(4)?,
            })
        })
        .grouped(WORD),
        P::new("animate", 0x04, |a| Ok(K::Animate { index: a.u8(1)? })),
        P::new("spawn_child_with_param", 0x0C, |a| {
            Ok(K::SpawnChildWithParam {
                bparam: a.u16(2)?,
                model_id: a.u32(4)?,
                behavior: a.u32(8)?,
            })
        })
        .grouped(&[&[B, B, H, W, W]]),
        P::new("load_collision_data", 0x08, |a| {
            Ok(K::LoadCollisionData { address: a.u32(4)? })
        })
        .grouped(WORD),
        P::new("set_hitbox_with_offset", 0x0C, |a| {
            Ok(K::SetHitboxWithOffset {
                radius: a.u16(4)?,
                height: a.u16(6)?,
                down_offset: a.u16(8)?,
            })
        })
        .grouped(&[&[B, B, B, B, H, H, H, B, B]]),
        P::new("spawn_obj", 0x0C, |a| {
            Ok(K::SpawnObj {
                model_id: a.u32(4)?,
                behavior: a.u32(8)?,
            })
        })
        .grouped(TWO_WORDS),
        P::new("set_home", 0x04, |_| Ok(K::SetHome)),
        P::new("set_hurtbox", 0x08, |a| {
            Ok(K::SetHurtbox {
                radius: a.u16(4)?,
                height: a.u16(6)?,
            })
        })
        .grouped(&[&[B, B, B, B, H, H]]),
        P::new("set_interact_type", 0x08, |a| {
            Ok(K::SetInteractType { value: a.u32(4)? })
        })
        .grouped(WORD),
        P::new("set_obj_physics", 0x14, |a| {
            Ok(K::SetObjPhysics {
                wall_hitbox_radius: a.u16(4)?,
                gravity: a.u16(6)?,
                bounciness: a.u16(8)?,
                drag_strength: a.u16(10)?,
                friction: a.u16(12)?,
                buoyancy: a.u16(14)?,
            })
        })
        .grouped(&[&[B, B, B, B, H, H, H, H, H, H, H, H]]),
        P::new("set_interact_subtype", 0x04, set_interact_subtype),
        P::new("scale", 0x04, |a| {
            Ok(K::ScaleUniform { percent: a.u16(2)? })
        })
        .grouped(HALF),
        P::new("parent_bit_clear", 0x04, parent_bit_clear),
        P::new("animate_texture", 0x04, |a| {
            Ok(K::AnimateTexture {
                field: a.u8(1)?,
                rate: a.u16(2)?,
            })
        }),
        P::new("disable_rendering", 0x04, |_| Ok(K::DisableRendering)),
        P::new("set_int_unused", 0x08, |a| {
            Ok(K::SetIntUnused {
                field: a.u8(1)?,
                value: a.u32(4)?,
            })
        })
        .grouped(WORD),
        P::opaque("spawn_water_droplet", 0x08).grouped(WORD),
    ]
};

static HACKERSM64: [BehaviorParser; 10] = {
    use BehaviorParser as P;
    [
        P::new("delay", 0x04, |a| Ok(K::Delay { frames: a.u16(2)? })).grouped(HALF),
        P::new("call_native", 0x04, |a| {
            Ok(K::CallNative {
                function: a.packed_address()?,
            })
        }),
        P::new("call_native", 0x08, call_native).grouped(WORD),
        P::new("or_long", 0x08, |a| {
            Ok(K::OrLong {
                field: a.u8(1)?,
                value: a.u32(4)?,
            })
        }),
        P::new("set_random_float", 0x08, set_random_float).grouped(RANDOM),
        P::new("set_random_int", 0x08, set_random_int).grouped(RANDOM),
        P::new("set_interact_subtype", 0x08, set_interact_subtype).grouped(WORD),
        P::new("parent_bit_clear", 0x08, parent_bit_clear).grouped(WORD),
        P::new("spawn_water_droplet", 0x04, |a| {
            Ok(K::SpawnWaterDroplet {
                params: a.packed_address()?,
            })
        }),
        P::new("spawn_water_droplet", 0x08, |a| {
            Ok(K::SpawnWaterDroplet { params: a.u32(4)? })
        })
        .grouped(WORD),
    ]
};

pub(super) static LIGHTS: [BehaviorParser; 2] = [
    BehaviorParser::opaque("set_light_color", 0x04),
    BehaviorParser::opaque("set_light_falloff", 0x08).grouped(&[&[B, B, H, H, H]]),
];

static MA2: [BehaviorParser; 1] = [BehaviorParser::new("call_indexed", 0x04, |a| {
    Ok(K::CallIndexed { index: a.u16(2)? })
})];

static STAR_ROAD: [BehaviorParser; 1] = [BehaviorParser::new("randomize_object", 0x04, |_| {
    Ok(K::RandomizeObject)
})];

pub(super) fn find_parser(handler: &str, length: Option<usize>) -> Option<&'static BehaviorParser> {
    let is_handler = |p: &&BehaviorParser| p.handler == handler;
    let mut changed = HACKERSM64.iter().filter(is_handler).peekable();
    if changed.peek().is_some() {
        return changed.find(|p| p.fits(length));
    }
    let mut others = VANILLA.iter().chain(&LIGHTS).chain(&MA2).chain(&STAR_ROAD);
    others.find(|p| is_handler(p) && p.fits(length))
}
