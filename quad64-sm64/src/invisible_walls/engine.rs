use super::surface::to_s16;

const VANILLA_BOUNDARY: f64 = 8192.0;
const VANILLA_WALL_THRESHOLD: f64 = 0.01;
const FRAME_WALL_THRESHOLD: f64 = 0.05;

const MAIN_CODE: CodeBlock = CodeBlock::new(0x1000, 0x8024_6000, 0xF_4580);
const ENGINE_CODE: CodeBlock = CodeBlock::new(0xF_5580, 0x8037_8800, 0x1_3490);
const EXTENSION_CODE: CodeBlock = CodeBlock::new(0x120_0000, 0x8040_0000, 0x20_0000);
const RAM_END: u32 = 0x8080_0000;

const DMA_READ: u32 = 0x8027_8504;
const DMA_ARGUMENT_WINDOW: usize = 6;
const MAX_DMA_SIZE: u32 = 0x20_0000;

const WALL_CALLS: u32 = 0x8038_0F98;
const WALL_CALLS_RANGE: u32 = 0x400;
const CAMERA_WALL_CALL: u32 = 0x8038_100C;
const VANILLA_WALL_ROUTINE: u32 = 0x8038_0690;
const FRAME_ROUTINE: [u32; 13] = [
    0x27BD_FF20,
    0xAFBF_0054,
    0xAFB3_0050,
    0xAFB2_004C,
    0xAFB1_0048,
    0xAFB0_0044,
    0xF7BE_0038,
    0xF7BC_0030,
    0xF7BA_0028,
    0xF7B8_0020,
    0xF7B6_0018,
    0xF7B4_0010,
    0xC4AA_0010,
];
const WALL_THRESHOLDS: u32 = 0x8038_BBB0;
const MOVED_WALL_THRESHOLDS: u32 = 0x8038_2F30;
const CEILING_FROM_LIST: u32 = 0x8038_1038;
const FLOOR_FROM_LIST: u32 = 0x8038_156C;
const FLOOR_BOUND_CHECKS: [u32; 4] = [0x8038_1978, 0x8038_1984, 0x8038_199C, 0x8038_19A8];
const MAX_LIST_ROUTINE: u32 = 0x600;
const LUI_MINUS_78: u32 = 0x3C01_C29C;
const JR_RA: u32 = 0x03E0_0008;
const SINE_TABLE: u32 = 0x8038_6000;
const SINE_TABLE_LENGTH: u32 = 0x1400;
const COORDINATES_PER_SURFACE: u32 = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceChoice {
    FirstInList,
    Extreme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallRoutine {
    Vanilla,
    Frame,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionEngine {
    pub recognized: bool,
    pub wall_threshold: f64,
    pub walls: WallRoutine,
    pub floors: SurfaceChoice,
    pub ceilings: SurfaceChoice,
    pub shift: u32,
    pub boundary: Option<f64>,
}

impl Default for CollisionEngine {
    fn default() -> Self {
        Self {
            recognized: false,
            wall_threshold: VANILLA_WALL_THRESHOLD,
            walls: WallRoutine::Vanilla,
            floors: SurfaceChoice::FirstInList,
            ceilings: SurfaceChoice::FirstInList,
            shift: 0,
            boundary: None,
        }
    }
}

impl CollisionEngine {
    pub fn scale(&self) -> f64 {
        f64::from(1u32 << self.shift)
    }
}

#[derive(Debug, Clone, Copy)]
struct CodeBlock {
    rom: usize,
    ram: u32,
    size: u32,
}

impl CodeBlock {
    const fn new(rom: usize, ram: u32, size: u32) -> Self {
        Self { rom, ram, size }
    }
}

#[derive(Debug, Clone, Copy)]
struct Instruction(u32);

impl Instruction {
    fn opcode(self) -> u32 {
        self.0 >> 26
    }

    fn rs(self) -> u32 {
        self.0 >> 21 & 31
    }

    fn rt(self) -> u32 {
        self.0 >> 16 & 31
    }

    fn immediate(self) -> i32 {
        i32::from(self.0 as i16)
    }

    fn call_target(self) -> Option<u32> {
        (self.opcode() == 3).then_some(0x8000_0000 | (self.0 & 0x03FF_FFFF) << 2)
    }
}

pub struct GameCode<'a> {
    rom: &'a [u8],
    blocks: Vec<CodeBlock>,
}

impl<'a> GameCode<'a> {
    pub fn new(rom: &'a [u8]) -> Self {
        let mut code = Self {
            rom,
            blocks: vec![MAIN_CODE, ENGINE_CODE, EXTENSION_CODE],
        };
        let loads = [MAIN_CODE, EXTENSION_CODE]
            .iter()
            .flat_map(|b| code.fixed_loads(*b))
            .collect::<Vec<_>>();
        code.blocks.extend(loads);
        code
    }

    fn fixed_loads(&self, block: CodeBlock) -> Vec<CodeBlock> {
        let end = self.rom.len().min(block.rom + block.size as usize);
        let words: Vec<Instruction> = self
            .rom
            .get(block.rom..end)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|w| Instruction(u32::from_be_bytes(*w)))
            .collect();
        (DMA_ARGUMENT_WINDOW..words.len().saturating_sub(1))
            .filter(|i| words[*i].call_target() == Some(DMA_READ))
            .filter_map(|i| {
                let mut arguments = [None::<u32>; 3];
                let before = &words[i - DMA_ARGUMENT_WINDOW..i];
                for word in before.iter().chain([&words[i + 1]]) {
                    let Some(value) = (word.rt() as usize)
                        .checked_sub(4)
                        .and_then(|a| arguments.get_mut(a))
                    else {
                        continue;
                    };
                    let same = word.rs() == word.rt();
                    *value = match (word.opcode(), *value) {
                        (0x0F, _) => Some(word.0 << 16),
                        (0x09, Some(v)) if same => Some(v.wrapping_add_signed(word.immediate())),
                        (0x0D, Some(v)) if same => Some(v | word.0 & 0xFFFF),
                        _ => None,
                    };
                }
                let [Some(ram), Some(start), Some(end)] = arguments else {
                    return None;
                };
                let size = end.checked_sub(start).filter(|s| *s > 0)?;
                let fits = ram >> 24 == 0x80
                    && end as usize <= self.rom.len()
                    && size <= MAX_DMA_SIZE
                    && ram.checked_add(size).is_some_and(|e| e <= RAM_END);
                fits.then_some(CodeBlock::new(start as usize, ram, size))
            })
            .collect()
    }

    pub fn data(&self, address: u32) -> Option<&'a [u8]> {
        self.blocks.iter().rev().find_map(|b| {
            let offset = address.checked_sub(b.ram).filter(|o| *o < b.size)?;
            let end = self.rom.len().min(b.rom + b.size as usize);
            self.rom.get(b.rom + offset as usize..end)
        })
    }

    fn bytes<const N: usize>(&self, address: u32) -> [u8; N] {
        self.data(address)
            .and_then(|d| d.first_chunk())
            .copied()
            .unwrap_or([0; N])
    }

    fn instruction(&self, address: u32) -> Instruction {
        Instruction(u32::from_be_bytes(self.bytes(address)))
    }

    pub fn sines(&self) -> Vec<f32> {
        let sine = |i: u32| (f64::from(i) * 2.0 * std::f64::consts::PI / 4096.0).sin();
        let stored: Vec<f32> = (0..SINE_TABLE_LENGTH)
            .map(|i| f32::from_be_bytes(self.bytes(SINE_TABLE + i * 4)))
            .collect();
        let is_table = stored
            .iter()
            .zip(0..)
            .all(|(v, i)| (f64::from(*v) - sine(i)).abs() < 1e-6);
        if is_table {
            stored
        } else {
            (0..SINE_TABLE_LENGTH).map(|i| sine(i) as f32).collect()
        }
    }

    pub fn collision_engine(&self) -> CollisionEngine {
        let walls = self.wall_routine();
        let threshold = self.wall_threshold();
        let floors = self.surface_choice(FLOOR_FROM_LIST);
        let shift = self.vertex_shift();
        let limit = self.floor_limit();
        let default = CollisionEngine::default();
        let frame_threshold = threshold == Some(FRAME_WALL_THRESHOLD);
        CollisionEngine {
            recognized: walls.is_some() || threshold.is_some() || floors.is_some(),
            wall_threshold: threshold.unwrap_or(default.wall_threshold),
            walls: walls.unwrap_or(if frame_threshold {
                WallRoutine::Frame
            } else {
                WallRoutine::Vanilla
            }),
            floors: floors.unwrap_or(if frame_threshold {
                SurfaceChoice::Extreme
            } else {
                SurfaceChoice::FirstInList
            }),
            ceilings: self
                .surface_choice(CEILING_FROM_LIST)
                .unwrap_or(default.ceilings),
            shift,
            boundary: limit
                .filter(|l| shift > 0 || *l == VANILLA_BOUNDARY)
                .map(|l| l / f64::from(1u32 << shift)),
        }
    }

    fn wall_routine(&self) -> Option<WallRoutine> {
        let calls = (WALL_CALLS - WALL_CALLS_RANGE..WALL_CALLS + WALL_CALLS_RANGE)
            .step_by(4)
            .filter(|a| *a != CAMERA_WALL_CALL)
            .filter_map(|a| self.instruction(a).call_target());
        let (mut vanilla, mut frame) = (false, false);
        for target in calls {
            if target == VANILLA_WALL_ROUTINE {
                vanilla = true;
            } else if target >= EXTENSION_CODE.ram {
                frame |= (target..)
                    .step_by(4)
                    .zip(FRAME_ROUTINE)
                    .all(|(a, w)| self.instruction(a).0 == w);
            }
        }
        match (vanilla, frame) {
            (true, false) => Some(WallRoutine::Vanilla),
            (false, true) => Some(WallRoutine::Frame),
            _ => None,
        }
    }

    fn wall_threshold(&self) -> Option<f64> {
        let pair = |at: u32| [at, at + 8].map(|a| f64::from_be_bytes(self.bytes(a)));
        let [main, moved] = [WALL_THRESHOLDS, MOVED_WALL_THRESHOLDS].map(pair);
        let symmetric = |t: f64| [t, -t];
        if [main, moved].contains(&symmetric(FRAME_WALL_THRESHOLD)) {
            Some(FRAME_WALL_THRESHOLD)
        } else if moved == [1e-4, -0.01] {
            None
        } else {
            (main == symmetric(VANILLA_WALL_THRESHOLD)).then_some(VANILLA_WALL_THRESHOLD)
        }
    }

    fn floor_limit(&self) -> Option<f64> {
        let checks = FLOOR_BOUND_CHECKS.map(|a| self.instruction(a));
        if checks.iter().any(|c| c.opcode() != 0x0A || c.rt() != 1) {
            return None;
        }
        let [low_x, high_x, low_z, high_z] = checks.map(Instruction::immediate);
        if (low_x, high_x) != (low_z, high_z) {
            return None;
        }
        if (low_x, high_x) == (-0x8000, 0x7FFF) {
            return Some(32768.0);
        }
        (high_x > 0 && low_x == 1 - high_x).then_some(f64::from(high_x))
    }

    fn surface_choice(&self, start: u32) -> Option<SurfaceChoice> {
        if self.instruction(start).0 >> 16 != 0x27BD {
            return None;
        }
        let routine: Vec<Instruction> = (start + 4..start + MAX_LIST_ROUTINE)
            .step_by(4)
            .map(|a| self.instruction(a))
            .take_while(|i| i.0 != JR_RA)
            .collect();
        let buffer = routine.iter().position(|i| i.0 == LUI_MINUS_78)?;
        let back = routine
            .iter()
            .rposition(|i| i.opcode() == 5 && i.immediate() < 0)
            .filter(|b| *b >= buffer)?;
        let inside = || (buffer..back).map(|i| (i, routine[i]));
        let leaves = inside().any(|(i, word)| {
            word.0 >> 16 == 0x1000 && i as i64 + 1 + i64::from(word.immediate()) > back as i64
        });
        let comparisons = inside()
            .filter(|(_, word)| word.0 & 0xFFE0_003F == 0x4600_003C)
            .count();
        if leaves {
            Some(SurfaceChoice::FirstInList)
        } else {
            (comparisons >= 2).then_some(SurfaceChoice::Extreme)
        }
    }

    fn vertex_shift(&self) -> u32 {
        let shift = |address: u32| {
            let word = self.instruction(address).0;
            let same_register = word >> 11 & 31 == word >> 16 & 31;
            (word & 0xFFE0_003F == 3 && same_register).then_some(word >> 6 & 31)
        };
        (ENGINE_CODE.ram..ENGINE_CODE.ram + ENGINE_CODE.size)
            .step_by(4)
            .find_map(|a| {
                let first = shift(a).filter(|k| (1..=4).contains(k))?;
                (1..COORDINATES_PER_SURFACE)
                    .all(|i| shift(a + i * 4) == Some(first))
                    .then_some(first)
            })
            .unwrap_or(0)
    }
}

pub(super) fn column_of(coordinate: f64, scale: f64) -> i32 {
    ((coordinate * scale).trunc() / scale).floor() as i32
}

pub(super) fn world_to_collision(world: f64, scale: f64) -> f64 {
    (f64::from(to_s16(world)) / scale).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom_with(words: &[(u32, u32)]) -> Vec<u8> {
        let mut rom = vec![0; 0x10_9000];
        for (address, word) in words {
            let at = (address - ENGINE_CODE.ram) as usize + ENGINE_CODE.rom;
            rom[at..at + 4].copy_from_slice(&word.to_be_bytes());
        }
        rom
    }

    #[test]
    fn unknown_code_is_treated_as_retail() {
        for rom in [Vec::new(), vec![0; 0x10_9000]] {
            let engine = GameCode::new(&rom).collision_engine();
            assert_eq!(engine, CollisionEngine::default());
        }
    }

    #[test]
    fn extended_boundaries_are_scaled_down() {
        let sra = |register: u32| register << 16 | register << 11 | 2 << 6 | 3;
        let mut words: Vec<_> = (0..9).map(|i| (0x8038_2CA8 + i * 4, sra(8 + i))).collect();
        let slti = 0x2841_0000;
        let limits = [0x8000, 0x7FFF, 0x8000, 0x7FFF];
        words.extend(FLOOR_BOUND_CHECKS.into_iter().zip(limits.map(|l| slti | l)));
        let engine = GameCode::new(&rom_with(&words)).collision_engine();
        assert_eq!((engine.shift, engine.boundary), (2, Some(8192.0)));
        words.pop();
        let engine = GameCode::new(&rom_with(&words)).collision_engine();
        assert_eq!((engine.shift, engine.boundary), (2, None));
    }

    #[test]
    fn blocks_copied_to_a_fixed_address_are_readable() {
        let call = 0x0C00_0000 | (DMA_READ & 0x0FFF_FFFF) >> 2;
        let code = [
            0x3C04_805F,
            0x3C05_0010,
            0,
            0,
            0,
            0x24A5_0010,
            call,
            0x3C06_0011,
        ];
        let mut rom = vec![0; 0x20_0000];
        for (i, word) in code.iter().enumerate() {
            rom[0x2000 + i * 4..][..4].copy_from_slice(&u32::to_be_bytes(*word));
        }
        rom[0x10_0010] = 0xAB;
        let code = GameCode::new(&rom);
        let data = code.data(0x805F_0000).unwrap();
        assert_eq!((data[0], data.len()), (0xAB, 0xFFF0));
        assert!(code.data(0x805F_FFF0).is_none());
    }

    #[test]
    fn columns_round_down_only_on_scaled_engines() {
        assert_eq!([-1.5, 1.5].map(|c| column_of(c, 1.0)), [-1, 1]);
        assert_eq!([-1.5, 1.5].map(|c| column_of(c, 4.0)), [-2, 1]);
        assert_eq!(world_to_collision(-1.0, 4.0), -1.0);
    }
}
