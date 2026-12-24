use crate::decomp::{EngineSegment, word};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_VISITS: usize = 64;
const MAX_COMMAND_LENGTH: u32 = 0x40;
const ZERO: usize = 0;
const ARGUMENTS: std::ops::Range<usize> = 4..8;
const JAL: u32 = 0x03;
const MAX_CALL_DEPTH: usize = 1;
const RETURN_VALUES: [usize; 2] = [2, 3];
const GP: usize = 28;
const RA: usize = 31;
const GP_VALUE: u32 = 0xC000_0000;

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
    script: Value,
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
}

fn fields(w: u32) -> [usize; 3] {
    [21, 16, 11].map(|shift| (w >> shift) as usize & 0x1F)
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
    fn new(pc: u32) -> Self {
        let mut registers = [Value::Unknown; 32];
        registers[ZERO] = Value::Constant(0);
        registers[GP] = Value::Constant(GP_VALUE);
        Self {
            pc,
            registers,
            script: Value::Script(0),
        }
    }

    fn execute(&mut self, w: u32, pointer: Option<u32>, trace: &mut Trace) {
        let [rs, rt, rd] = fields(w);
        let r = &self.registers;
        let address = match r[rs].add(immediate(w)) {
            Value::Constant(address) => Some(address),
            _ => None,
        };
        let (register, value) = match (w >> 26, w & 0x3F) {
            (0, 0x21 | 0x25) if r[rt] == Value::Constant(0) => (rd, r[rs]),
            (0, 0x21 | 0x25) if r[rs] == Value::Constant(0) => (rd, r[rt]),
            (0, _) => (rd, Value::Unknown),
            (0x08 | 0x09, _) => (rt, r[rs].add(immediate(w))),
            (0x0D, _) => match r[rs] {
                Value::Constant(v) => (rt, Value::Constant(v | w & 0xFFFF)),
                _ => (rt, Value::Unknown),
            },
            (0x0F, _) => (rt, Value::Constant(w << 16)),
            (0x23, _) => {
                trace.loads.extend(address);
                let is_script = address.is_some() && address == pointer;
                (
                    rt,
                    if is_script {
                        self.script
                    } else {
                        Value::Unknown
                    },
                )
            }
            (0x2B, _) => {
                trace.stores.extend(address);
                if address.is_some() && address == pointer {
                    self.script = r[rt];
                }
                return;
            }
            (0x0A..=0x0E | 0x18..=0x1B | 0x20..=0x27 | 0x37, _) => (rt, Value::Unknown),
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
}

impl Code<'_> {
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
            if *visits > MAX_VISITS {
                continue;
            }
            let w = self.word(pc)?;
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
                    let returned = (depth < MAX_CALL_DEPTH)
                        .then(|| self.returned_script(w, &state, pointer))
                        .flatten();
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
                    if falls_through {
                        pending.push(if likely { skipped } else { state.clone() });
                    }
                    state.pc = target;
                    pending.push(state);
                }
            }
        }
        Some(trace)
    }

    fn script_pointer(&self, handlers: &[u32]) -> Option<u32> {
        let mut users = BTreeMap::<u32, usize>::new();
        for handler in handlers {
            if let Some(trace) = self.trace(State::new(*handler), None, 0) {
                for address in trace.loads.intersection(&trace.stores) {
                    *users.entry(*address).or_default() += 1;
                }
            }
        }
        let (pointer, count) = users.into_iter().max_by_key(|(_, count)| *count)?;
        (count > handlers.len() / 2).then_some(pointer)
    }
}

/// The numbers of bytes by which each handler can advance the script, where its code tells.
pub(crate) fn command_advances(
    rom: &[u8],
    segments: &[EngineSegment],
    handlers: &[u32],
) -> Vec<BTreeSet<usize>> {
    let code = Code { rom, segments };
    let Some(pointer) = code.script_pointer(handlers) else {
        return vec![BTreeSet::new(); handlers.len()];
    };
    let advances = |handler: &u32| {
        let trace = code.trace(State::new(*handler), Some(pointer), 0);
        let ends = trace.into_iter().flat_map(|t| t.ends).flatten();
        ends.filter(|a| a % 4 == 0 && (1..=MAX_COMMAND_LENGTH).contains(a))
            .map(|a| a as usize)
            .collect()
    };
    handlers.iter().map(advances).collect()
}

pub(crate) fn command_lengths(
    rom: &[u8],
    segments: &[EngineSegment],
    handlers: &[u32],
) -> Vec<Option<usize>> {
    command_advances(rom, segments, handlers)
        .into_iter()
        .map(|advances| advances.first().copied().filter(|_| advances.len() == 1))
        .collect()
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
        command_lengths(&rom, &segments, &table)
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
            0x0C04_0000,
            0x24A5_0002,
            0x5080_0001,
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
            command_advances(&rom, &segments, &[RAM + 8]),
            [BTreeSet::from([8, 12])]
        );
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
