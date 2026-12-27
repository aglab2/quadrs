use crate::decomp::{EngineSegment, is_code_address, word};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_VISITS: usize = 64;
const MAX_DRAW_VISITS: usize = 4;
const MAX_COMMAND_LENGTH: u32 = 0x40;
const ZERO: usize = 0;
const ARGUMENTS: std::ops::Range<usize> = 4..8;
const JAL: u32 = 0x03;
const ORI: u32 = 0x0D;
const PARAMS: u32 = 1;
const PARAMS_VALUES: usize = 0x100;
const MAX_CALL_DEPTH: usize = 1;
const RETURN_VALUES: [usize; 2] = [2, 3];
const FIRST_ARGUMENT: usize = 4;
const SECOND_ARGUMENT: usize = 5;
const DRAW: u32 = 1;
const NUMBER_OF_GEO_NODE: u32 = 0x18;
const GP: usize = 28;
const SP: usize = 29;
const RA: usize = 31;
const GP_VALUE: u32 = 0xC000_0000;
const SP_VALUE: u32 = 0xD000_0000;
const STACK: std::ops::Range<u32> = SP_VALUE - 0x1000..SP_VALUE + 0x10;

/// The length of a command for every value of its second byte, where the code of its handler tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLengths([Option<usize>; PARAMS_VALUES]);

impl Default for CommandLengths {
    fn default() -> Self {
        Self([None; PARAMS_VALUES])
    }
}

impl CommandLengths {
    pub fn from_fn(length: impl Fn(u8) -> Option<usize>) -> Self {
        Self(std::array::from_fn(|params| length(params as u8)))
    }

    pub fn get(&self, params: u8) -> Option<usize> {
        self.0[params as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Value {
    Unknown,
    Constant(u32),
    Script(u32),
}

impl Value {
    fn add(self, offset: u32) -> Self {
        match self {
            Self::Unknown => Self::Unknown,
            Self::Constant(v) => Self::Constant(v.wrapping_add(offset)),
            Self::Script(v) => Self::Script(v.wrapping_add(offset)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct State {
    pc: u32,
    registers: [Value; 32],
    stack: BTreeMap<u32, Value>,
    script: Value,
    params: Option<u8>,
    field: Option<Field>,
}

/// A word of the script that is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Field {
    offset: u32,
    value: u32,
}

enum Flow {
    Next,
    Return,
    Call,
    Branch {
        target: u32,
        falls_through: bool,
        likely: bool,
    },
}

#[derive(Default)]
struct Trace {
    loads: BTreeSet<u32>,
    stores: BTreeSet<u32>,
    ends: BTreeSet<Option<u32>>,
    returned: HashSet<Value>,
    operands: BTreeSet<Operand>,
    constants: Constants,
}

/// What code computes, stores and combines without knowing any memory.
#[derive(Debug, Default)]
pub(crate) struct Constants {
    pub computed: BTreeSet<u32>,
    pub returned: BTreeSet<u32>,
    pub stored_bytes: BTreeSet<u32>,
    pub set_bits: BTreeSet<u32>,
}

/// A value that a handler reads from its command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Operand {
    pub offset: u32,
    pub size: u32,
}

fn fields(w: u32) -> [usize; 3] {
    [21, 16, 11].map(|shift| (w >> shift) as usize & 0x1F)
}

fn arithmetic(w: u32, a: u32, b: u32) -> Option<u32> {
    let shift = w >> 6 & 0x1F;
    Some(match w & 0x3F {
        0x00 => b << shift,
        0x02 => b >> shift,
        0x03 => (b as i32 >> shift) as u32,
        0x04 => b << (a & 0x1F),
        0x06 => b >> (a & 0x1F),
        0x07 => (b as i32 >> (a & 0x1F)) as u32,
        0x20 | 0x21 => a.wrapping_add(b),
        0x22 | 0x23 => a.wrapping_sub(b),
        0x24 => a & b,
        0x25 => a | b,
        0x26 => a ^ b,
        0x27 => !(a | b),
        0x2A => u32::from((a as i32) < b as i32),
        0x2B => u32::from(a < b),
        _ => return None,
    })
}

fn immediate_arithmetic(w: u32, a: u32) -> Option<u32> {
    let unsigned = w & 0xFFFF;
    Some(match w >> 26 {
        0x0A => u32::from((a as i32) < immediate(w) as i32),
        0x0B => u32::from(a < immediate(w)),
        0x0C => a & unsigned,
        0x0D => a | unsigned,
        0x0E => a ^ unsigned,
        _ => return None,
    })
}

fn immediate(w: u32) -> u32 {
    w as u16 as i16 as u32
}

fn flow(pc: u32, w: u32) -> Flow {
    let [rs, rt, _] = fields(w);
    let branch = |falls_through, likely| Flow::Branch {
        target: pc.wrapping_add(4).wrapping_add(immediate(w) << 2),
        falls_through,
        likely,
    };
    match (w >> 26, w & 0x3F) {
        (0, 0x08) => Flow::Return,
        (0, 0x09) | (0x03, _) => Flow::Call,
        (0x01, _) if rt >= 0x10 => Flow::Call,
        (0x01, _) => branch(true, rt & 2 != 0),
        (0x02, _) => Flow::Branch {
            target: pc & 0xF000_0000 | (w & 0x03FF_FFFF) << 2,
            falls_through: false,
            likely: false,
        },
        (0x04, _) if rs == rt => branch(false, false),
        (0x04..=0x07, _) => branch(true, false),
        (0x14..=0x17, _) => branch(true, true),
        (0x11, _) if rs == 8 => branch(true, rt & 2 != 0),
        _ => Flow::Next,
    }
}

impl State {
    fn new(pc: u32, params: Option<u8>) -> Self {
        let mut registers = [Value::Unknown; 32];
        registers[ZERO] = Value::Constant(0);
        registers[GP] = Value::Constant(GP_VALUE);
        registers[SP] = Value::Constant(SP_VALUE);
        Self {
            pc,
            registers,
            stack: BTreeMap::new(),
            script: Value::Script(0),
            params,
            field: None,
        }
    }

    fn is_taken(&self, w: u32) -> Option<bool> {
        if self.params.is_none() && self.field.is_none() {
            return None;
        }
        let [rs, rt, _] = fields(w);
        let Value::Constant(a) = self.registers[rs] else {
            return None;
        };
        let signed = a as i32;
        match w >> 26 {
            0x01 if rt & 1 == 0 => Some(signed < 0),
            0x01 => Some(signed >= 0),
            0x06 | 0x16 => Some(signed <= 0),
            0x07 | 0x17 => Some(signed > 0),
            opcode @ (0x04 | 0x05 | 0x14 | 0x15) => match self.registers[rt] {
                Value::Constant(b) => Some((a == b) == (opcode & 1 == 0)),
                _ => None,
            },
            _ => None,
        }
    }

    fn execute(&mut self, w: u32, pointer: Option<u32>, trace: &mut Trace) {
        let [rs, rt, rd] = fields(w);
        let r = &self.registers;
        let address = match r[rs].add(immediate(w)) {
            Value::Constant(address) => Some(address),
            _ => None,
        };
        if let Value::Script(offset) = r[rs].add(immediate(w)) {
            let size = match w >> 26 {
                0x20 | 0x24 => 1,
                0x21 | 0x25 => 2,
                0x23 => 4,
                _ => 0,
            };
            if size > 0 {
                trace.operands.insert(Operand { offset, size });
            }
        }
        let (register, value) = match (w >> 26, w & 0x3F) {
            (0, 0x21 | 0x25) if r[rt] == Value::Constant(0) => (rd, r[rs]),
            (0, 0x21 | 0x25) if r[rs] == Value::Constant(0) => (rd, r[rt]),
            (0, function) => {
                let value = match (r[rs], r[rt]) {
                    (Value::Constant(a), Value::Constant(b)) => {
                        arithmetic(w, a, b).map_or(Value::Unknown, Value::Constant)
                    }
                    (script @ Value::Script(_), Value::Constant(offset))
                    | (Value::Constant(offset), script @ Value::Script(_))
                        if function == 0x21 =>
                    {
                        script.add(offset)
                    }
                    _ => Value::Unknown,
                };
                (rd, value)
            }
            (0x08 | 0x09, _) => {
                trace.constants.computed.extend(address);
                (rt, r[rs].add(immediate(w)))
            }
            (0x0A..=0x0E, _) => {
                let result = match r[rs] {
                    Value::Constant(a) => immediate_arithmetic(w, a),
                    _ => None,
                };
                if w >> 26 == ORI {
                    trace.constants.computed.extend(result);
                    if r[rs] == Value::Unknown {
                        trace.constants.set_bits.insert(w & 0xFFFF);
                    }
                }
                (rt, result.map_or(Value::Unknown, Value::Constant))
            }
            (0x0F, _) => (rt, Value::Constant(w << 16)),
            (0x23, _) => {
                trace.loads.extend(address);
                let kept = address.and_then(|a| self.stack.get(&a).copied());
                let is_script = address.is_some() && address == pointer;
                let field = self
                    .field
                    .filter(|field| r[rs].add(immediate(w)) == Value::Script(field.offset));
                let value = match field {
                    Some(field) => Some(Value::Constant(field.value)),
                    None if is_script => Some(self.script),
                    None => kept,
                };
                (rt, value.unwrap_or(Value::Unknown))
            }
            (0x2B, _) => {
                trace.stores.extend(address);
                if address.is_some() && address == pointer {
                    self.script = r[rt];
                } else if let Some(address) = address.filter(|a| STACK.contains(a)) {
                    self.stack.insert(address, r[rt]);
                }
                return;
            }
            (0x20 | 0x24, _) if r[rs].add(immediate(w)) == Value::Script(PARAMS) => {
                let params = self.params.map(|params| match w >> 26 {
                    0x20 => params as i8 as u32,
                    _ => params as u32,
                });
                (rt, params.map_or(Value::Unknown, Value::Constant))
            }
            (0x20 | 0x21 | 0x24 | 0x25, _) => {
                let kept = address.and_then(|a| self.stack.get(&a).copied());
                let extend = |v: u32| match w >> 26 {
                    0x20 => v as i8 as u32,
                    0x21 => v as i16 as u32,
                    0x24 => v & 0xFF,
                    _ => v & 0xFFFF,
                };
                let value = match kept {
                    Some(Value::Constant(v)) => Value::Constant(extend(v)),
                    _ => Value::Unknown,
                };
                (rt, value)
            }
            (0x28 | 0x29, _) => {
                if let (0x28, Some(address), Value::Constant(value)) = (w >> 26, address, r[rt])
                    && !STACK.contains(&address)
                {
                    trace.constants.stored_bytes.insert(value);
                }
                if let Some(address) = address.filter(|a| STACK.contains(a)) {
                    self.stack.insert(address, r[rt]);
                }
                return;
            }
            (0x18..=0x1B | 0x22 | 0x26 | 0x27 | 0x37, _) => (rt, Value::Unknown),
            (0x11, _) if rs < 3 => (rt, Value::Unknown),
            _ => return,
        };
        if register != ZERO {
            self.registers[register] = value;
        }
    }
}

struct Code<'a> {
    rom: &'a [u8],
    segments: &'a [EngineSegment],
    skips_unreadable: bool,
    follows_calls: bool,
    max_visits: usize,
}

impl<'a> Code<'a> {
    fn new(rom: &'a [u8], segments: &'a [EngineSegment]) -> Self {
        Self {
            rom,
            segments,
            skips_unreadable: false,
            follows_calls: false,
            max_visits: MAX_VISITS,
        }
    }

    fn word(&self, address: u32) -> Option<u32> {
        self.segments.iter().find_map(|s| {
            let offset = address.checked_sub(s.ram)?;
            (offset < s.rom.1 - s.rom.0)
                .then(|| word(self.rom, (s.rom.0 + offset) as usize))
                .flatten()
        })
    }

    fn returned_script(&self, call: u32, state: &State, pointer: Option<u32>) -> Option<Value> {
        let passes_script = state.registers[ARGUMENTS]
            .iter()
            .any(|v| matches!(v, Value::Script(_)));
        if call >> 26 != JAL || !passes_script {
            return None;
        }
        let callee = State {
            pc: state.pc & 0xF000_0000 | (call & 0x03FF_FFFF) << 2,
            ..state.clone()
        };
        let returned = self.trace(callee, pointer, MAX_CALL_DEPTH)?.returned;
        match Vec::from_iter(returned)[..] {
            [value @ Value::Script(_)] => Some(value),
            _ => None,
        }
    }

    fn followed(&self, call: u32, state: &State, depth: usize) -> Option<Trace> {
        if call >> 26 != JAL {
            return None;
        }
        let callee = State {
            pc: state.pc & 0xF000_0000 | (call & 0x03FF_FFFF) << 2,
            ..state.clone()
        };
        self.trace(callee, None, depth + 1)
    }

    fn trace(&self, start: State, pointer: Option<u32>, depth: usize) -> Option<Trace> {
        let mut trace = Trace::default();
        let mut seen = HashSet::new();
        let mut visits = HashMap::<u32, usize>::new();
        let mut pending = vec![start];
        while let Some(mut state) = pending.pop() {
            if !seen.insert(state.clone()) {
                continue;
            }
            let pc = state.pc;
            let visits = visits.entry(pc).or_default();
            *visits += 1;
            if *visits > self.max_visits {
                continue;
            }
            let w = match self.word(pc) {
                Some(w) => w,
                None if self.skips_unreadable => continue,
                None => return None,
            };
            let flow = flow(pc, w);
            if matches!(flow, Flow::Next) {
                state.execute(w, pointer, &mut trace);
                state.pc = pc + 4;
                pending.push(state);
                continue;
            }
            let skipped = State {
                pc: pc + 8,
                ..state.clone()
            };
            let is_taken = state.is_taken(w);
            state.execute(self.word(pc + 4)?, pointer, &mut trace);
            state.pc = pc + 8;
            match flow {
                Flow::Next => {}
                Flow::Return => {
                    trace.returned.insert(state.registers[RETURN_VALUES[0]]);
                    trace.ends.insert(match state.script {
                        Value::Script(advance) => Some(advance),
                        _ => None,
                    });
                }
                Flow::Call => {
                    let returned = if depth >= MAX_CALL_DEPTH {
                        None
                    } else if self.follows_calls {
                        self.followed(w, &state, depth).and_then(|callee| {
                            trace.constants.extend(callee.constants);
                            match Vec::from_iter(callee.returned)[..] {
                                [value @ Value::Constant(address)] => {
                                    trace.constants.returned.insert(address);
                                    Some(value)
                                }
                                _ => None,
                            }
                        })
                    } else {
                        self.returned_script(w, &state, pointer)
                    };
                    for register in RETURN_VALUES.into_iter().chain([RA]) {
                        state.registers[register] = Value::Unknown;
                    }
                    if let Some(value) = returned {
                        state.registers[RETURN_VALUES[0]] = value;
                    }
                    pending.push(state);
                }
                Flow::Branch {
                    target,
                    falls_through,
                    likely,
                } => {
                    if falls_through && is_taken != Some(true) {
                        pending.push(if likely { skipped } else { state.clone() });
                    }
                    if !falls_through || is_taken != Some(false) {
                        state.pc = target;
                        pending.push(state);
                    }
                }
            }
        }
        Some(trace)
    }

    fn script_pointer(&self, handlers: &[u32]) -> Option<u32> {
        let mut users = BTreeMap::<u32, usize>::new();
        for handler in handlers {
            if let Some(trace) = self.trace(State::new(*handler, None), None, 0) {
                for address in trace.loads.intersection(&trace.stores) {
                    *users.entry(*address).or_default() += 1;
                }
            }
        }
        let (pointer, count) = users.into_iter().max_by_key(|(_, count)| *count)?;
        (count > handlers.len() / 2).then_some(pointer)
    }
}

impl Constants {
    fn extend(&mut self, other: Self) {
        self.computed.extend(other.computed);
        self.returned.extend(other.returned);
        self.stored_bytes.extend(other.stored_bytes);
        self.set_bits.extend(other.set_bits);
    }
}

impl Trace {
    fn length(&self) -> Option<usize> {
        let mut lengths = self
            .ends
            .iter()
            .flatten()
            .filter(|a| *a % 4 == 0 && (1..=MAX_COMMAND_LENGTH).contains(*a));
        let length = lengths.next()?;
        lengths.next().is_none().then_some(*length as usize)
    }
}

impl Code<'_> {
    fn length(&self, handler: u32, pointer: u32) -> Option<usize> {
        self.trace(State::new(handler, None), Some(pointer), 0)?
            .length()
    }

    fn lengths(&self, handler: u32, pointer: u32) -> CommandLengths {
        let any = self.trace(State::new(handler, None), Some(pointer), 0);
        if let Some(any) = any.filter(|t| t.ends.len() <= 1) {
            return CommandLengths::from_fn(|_| any.length());
        }
        let length = |params| {
            self.trace(State::new(handler, Some(params)), Some(pointer), 0)?
                .length()
        };
        CommandLengths::from_fn(length)
    }
}

/// The length of the commands of each handler, if it is the same for all of them.
pub(crate) fn fixed_lengths(
    rom: &[u8],
    segments: &[EngineSegment],
    handlers: &[u32],
) -> Vec<Option<usize>> {
    let code = Code::new(rom, segments);
    let pointer = code.script_pointer(handlers);
    let length = |handler: &u32| code.length(*handler, pointer?);
    handlers.iter().map(length).collect()
}

/// What each handler reads from its command, nothing if the handlers do not share a script pointer.
pub(crate) fn operands(
    rom: &[u8],
    segments: &[EngineSegment],
    handlers: &[u32],
) -> Vec<BTreeSet<Operand>> {
    let code = Code::new(rom, segments);
    let pointer = code.script_pointer(handlers);
    let operands = |handler: &u32| {
        let trace = code.trace(State::new(*handler, None), Some(pointer?), 0)?;
        Some(trace.operands)
    };
    handlers
        .iter()
        .map(|handler| operands(handler).unwrap_or_default())
        .collect()
}

/// Whether a function has a constant that it can only compare with, up to its return.
pub(crate) fn has_small_constant(
    rom: &[u8],
    segments: &[EngineSegment],
    function: u32,
    constant: u32,
) -> bool {
    let code = Code::new(rom, segments);
    (function..)
        .step_by(4)
        .map_while(|pc| code.word(pc))
        .take_while(|w| !matches!(flow(0, *w), Flow::Return))
        .any(|w| {
            let from_zero = w >> 26 == 0x09 && fields(w)[0] == ZERO;
            (from_zero || w >> 26 == 0x0E) && w & 0xFFFF == constant
        })
}

/// What a function called by a geo layout to draw something works with, for the number that it was called with.
pub(crate) fn constants_of_draw_call(
    rom: &[u8],
    segments: &[EngineSegment],
    function: u32,
    number: u32,
) -> Constants {
    let code = Code {
        skips_unreadable: true,
        follows_calls: true,
        max_visits: MAX_DRAW_VISITS,
        ..Code::new(rom, segments)
    };
    let mut state = State::new(function, None);
    state.registers[FIRST_ARGUMENT] = Value::Constant(DRAW);
    state.registers[SECOND_ARGUMENT] = Value::Script(0);
    state.script = Value::Unknown;
    state.field = Some(Field {
        offset: NUMBER_OF_GEO_NODE,
        value: number,
    });
    code.trace(state, None, 0)
        .map(|trace| trace.constants)
        .unwrap_or_default()
}

/// The address that a function adds its second argument to, to read a byte. The argument may be kept on the stack.
/// Hacks hook such functions with jumps to code that is loaded from elsewhere.
pub(crate) fn table_of_second_argument(
    rom: &[u8],
    segments: &[EngineSegment],
    function: u32,
) -> Option<u32> {
    let code = Code {
        skips_unreadable: true,
        ..Code::new(rom, segments)
    };
    let mut state = State::new(function, None);
    state.registers[SECOND_ARGUMENT] = Value::Script(0);
    state.registers[SP] = Value::Constant(SP_VALUE);
    state.script = Value::Unknown;
    let trace = |slot| code.trace(state.clone(), slot, MAX_CALL_DEPTH);
    let direct = trace(None)?;
    let slots = direct.stores.iter().filter(|a| STACK.contains(*a));
    let kept = slots.filter_map(|slot| trace(Some(*slot)));
    let operands = kept.flat_map(|t| t.operands).chain(direct.operands.clone());
    let tables: BTreeSet<u32> = operands
        .filter(|o| o.size == 1 && is_code_address(o.offset & !3))
        .map(|o| o.offset)
        .collect();
    tables.first().copied().filter(|_| tables.len() == 1)
}

pub(crate) fn lengths_by_params(
    rom: &[u8],
    segments: &[EngineSegment],
    handlers: &[u32],
) -> Vec<CommandLengths> {
    let code = Code::new(rom, segments);
    let Some(pointer) = code.script_pointer(handlers) else {
        return vec![CommandLengths::default(); handlers.len()];
    };
    let lengths = |handler: &u32| code.lengths(*handler, pointer);
    handlers.iter().map(lengths).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAM: u32 = 0x8010_0000;
    const JR_RA: u32 = 0x03E0_0008;
    const LOAD: u32 = 0x8F82_0010;
    const STORE: u32 = 0xAF82_0010;

    fn advance(length: u32) -> u32 {
        0x2442_0000 | length
    }

    fn lengths(handlers: &[&[u32]]) -> Vec<Option<usize>> {
        let (mut rom, mut table) = (Vec::new(), Vec::new());
        for handler in handlers {
            table.push(RAM + rom.len() as u32);
            rom.extend(handler.iter().flat_map(|w| w.to_be_bytes()));
        }
        let segments = [EngineSegment {
            ram: RAM,
            rom: (0, rom.len() as u32),
        }];
        fixed_lengths(&rom, &segments, &table)
    }

    #[test]
    fn lengths_are_read_from_the_script_pointer() {
        let waits = [LOAD, 0x5080_0001, advance(4), JR_RA, STORE];
        let jumps = [LOAD, advance(4), STORE, 0x0C04_0000, 0, STORE, JR_RA, 0];
        let calls_first = [0x0C04_0000, 0, LOAD, advance(12), JR_RA, STORE];
        assert_eq!(
            lengths(&[
                &[LOAD, advance(4), JR_RA, STORE],
                &[LOAD, advance(8), STORE, JR_RA, 0],
                &waits,
                &jumps,
                &calls_first,
                &[JR_RA, 0],
            ]),
            [Some(4), Some(8), Some(4), None, Some(12), None]
        );
    }

    #[test]
    fn calls_can_return_the_advanced_script() {
        let callee = [JR_RA, 0x24A2_0006];
        let caller = [
            0x8F85_0010,
            0x80B0_0001,
            0x0C04_0000,
            0x24A5_0002,
            0x3210_0080,
            0x5600_0001,
            advance(4),
            JR_RA,
            STORE,
        ];
        let mut rom = Vec::new();
        for w in callee.into_iter().chain(caller) {
            rom.extend(w.to_be_bytes());
        }
        let segments = [EngineSegment {
            ram: RAM,
            rom: (0, rom.len() as u32),
        }];
        assert_eq!(
            lengths_by_params(&rom, &segments, &[RAM + 8]),
            [CommandLengths::from_fn(|params| {
                Some(if params & 0x80 == 0 { 8 } else { 12 })
            })]
        );
        assert_eq!(fixed_lengths(&rom, &segments, &[RAM + 8]), [None]);
    }

    #[test]
    fn operands_are_read_through_the_script_pointer() {
        let handler = [LOAD, 0x8443_0006, 0x9044_0004, advance(8), JR_RA, STORE];
        let rom: Vec<u8> = handler.iter().flat_map(|w| u32::to_be_bytes(*w)).collect();
        let segments = [EngineSegment {
            ram: RAM,
            rom: (0, rom.len() as u32),
        }];
        let want = [(4, 1), (6, 2)].map(|(offset, size)| Operand { offset, size });
        assert_eq!(operands(&rom, &segments, &[RAM]), [BTreeSet::from(want)]);
    }

    #[test]
    fn tables_are_found_by_what_indexes_them() {
        let table = |code: &[u32]| {
            let rom: Vec<u8> = code.iter().flat_map(|w| w.to_be_bytes()).collect();
            let segments = [EngineSegment {
                ram: RAM,
                rom: (0, rom.len() as u32),
            }];
            table_of_second_argument(&rom, &segments, RAM)
        };
        let optimized = [0x3C02_8033, 0x0045_1021, JR_RA, 0x8042_DD97];
        let unoptimized = [
            0x27BD_FFE8,
            0xAFA5_001C,
            0x8FAE_001C,
            0x3C04_8033,
            0x008E_2021,
            0x8084_DD97,
            JR_RA,
            0x27BD_0018,
        ];
        let kept_over_a_call = [
            0x27BD_FFF0,
            0xAFA5_0000,
            0x0C04_0000,
            0,
            0x8FA5_0000,
            0x3C02_8033,
            0x0045_1021,
            JR_RA,
            0x8043_DD97,
        ];
        let hooked = [
            0x3C02_8033,
            0x0045_1021,
            0x1080_0003,
            0x8042_DD97,
            0x0810_0BC0,
            0,
            JR_RA,
            0,
        ];
        assert_eq!(table(&hooked), Some(0x8032_DD97));
        assert_eq!(table(&kept_over_a_call), Some(0x8032_DD97));
        assert_eq!(table(&optimized), Some(0x8032_DD97));
        assert_eq!(table(&unoptimized), Some(0x8032_DD97));
        assert_eq!(table(&[JR_RA, 0x80A2_0001]), None);
    }

    #[test]
    fn unreadable_code_has_no_lengths() {
        assert_eq!(lengths(&[&[JR_RA, 0], &[LOAD]]), [None, None]);
        let endless = [0x1000_FFFF, 0];
        assert_eq!(lengths(&[&endless]), [None]);
    }

    #[test]
    fn counting_loops_are_left() {
        let loops = [
            0x2403_0000,
            0x1465_FFFF,
            0x2463_0001,
            LOAD,
            advance(8),
            JR_RA,
            STORE,
        ];
        assert_eq!(lengths(&[&loops]), [Some(8)]);
    }
}
