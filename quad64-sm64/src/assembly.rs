use quad64_core::{Quad64CoreError, Result};

const MAX_FUNCTION_WORDS: usize = 0x8000;
const R0: u8 = 0;
const A0: u8 = 4;
const A3: u8 = 7;
const RA: u8 = 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct JalCall {
    pub target: u32,
    pub args: [u32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Lui,
    Addiu,
    Ori,
    Jal,
    Jr,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Instruction {
    op: Op,
    rs: u8,
    rt: u8,
    imm: i16,
    target: u32,
}

fn decode(word: u32, regs: &mut [i64; 32]) -> Instruction {
    let mut inst = Instruction {
        op: Op::Other,
        rs: R0,
        rt: R0,
        imm: 0,
        target: 0,
    };
    if word == 0 {
        return inst;
    }
    let rs = ((word >> 21) & 0x1F) as u8;
    let rt = ((word >> 16) & 0x1F) as u8;
    let imm = word as u16 as i16;
    match word >> 26 {
        0x00 if word & 0x3F == 0x08 => {
            inst.op = Op::Jr;
            inst.rs = rs;
        }
        0x03 => {
            inst.op = Op::Jal;
            inst.target = 0x8000_0000u32.wrapping_add((word & 0x03FF_FFFF) << 2);
        }
        0x09 => {
            inst = Instruction {
                op: Op::Addiu,
                rs,
                rt,
                imm,
                target: 0,
            };
            regs[rt as usize] = regs[rs as usize].wrapping_add(imm as i64);
        }
        0x0D => {
            inst = Instruction {
                op: Op::Ori,
                rs,
                rt,
                imm,
                target: 0,
            };
            regs[rt as usize] = regs[rs as usize] | imm as i64;
        }
        0x0F => {
            inst = Instruction {
                op: Op::Lui,
                rs: R0,
                rt,
                imm,
                target: 0,
            };
            regs[rt as usize] = (imm as i64) << 16;
        }
        _ => {}
    }
    inst
}

fn read_function(
    rom: &[u8],
    ram_func: u32,
    ram_to_rom: u32,
) -> Result<(Vec<Instruction>, [i64; 32])> {
    let mut regs = [0i64; 32];
    let mut out = Vec::new();
    let mut offset = ram_func.wrapping_sub(ram_to_rom) as usize;
    let mut remaining = MAX_FUNCTION_WORDS;
    while remaining > 0 {
        let word = rom
            .get(offset..offset + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or(Quad64CoreError::OutOfBounds { offset, len: 4 })?;
        let inst = decode(word, &mut regs);
        offset += 4;
        remaining -= 1;
        if inst.op == Op::Jr && inst.rs == RA {
            remaining = 1;
        }
        out.push(inst);
    }
    Ok((out, regs))
}

pub fn find_jals_in_function(rom: &[u8], ram_func: u32, ram_to_rom: u32) -> Result<Vec<JalCall>> {
    let (insts, regs) = read_function(rom, ram_func, ram_to_rom)?;
    let mut args = [0u32; 4];
    let mut target = 0u32;
    let mut pending = false;
    let mut calls = Vec::new();
    for inst in insts {
        let emit = pending;
        let arg = (A0..=A3)
            .contains(&inst.rt)
            .then(|| (inst.rt - A0) as usize);
        let imm_sext = inst.imm as i32 as u32;
        match (inst.op, arg) {
            (Op::Lui, Some(a)) => args[a] = imm_sext << 16,
            (Op::Addiu, Some(a)) => {
                args[a] = if inst.rs == inst.rt {
                    args[a].wrapping_add(imm_sext)
                } else if inst.rs == R0 {
                    imm_sext
                } else {
                    (inst.imm as i64).wrapping_add(regs[inst.rs as usize]) as u32
                }
            }
            (Op::Ori, Some(a)) => {
                args[a] = if inst.rs == inst.rt {
                    args[a] | inst.imm as u16 as u32
                } else if inst.rs == R0 {
                    imm_sext
                } else {
                    imm_sext | regs[inst.rs as usize] as u32
                }
            }
            (Op::Jal, _) => {
                target = inst.target;
                pending = true;
            }
            _ => {}
        }
        if emit {
            calls.push(JalCall { target, args });
            pending = false;
        }
    }
    Ok(calls)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom_with(words: &[u32]) -> Vec<u8> {
        let mut rom = vec![0u8; 0x100];
        for (i, w) in words.iter().enumerate() {
            rom[0x10 + i * 4..0x14 + i * 4].copy_from_slice(&w.to_be_bytes());
        }
        rom
    }

    #[test]
    fn tracks_argument_registers_through_delay_slot() {
        let rom = rom_with(&[
            0x3C05_0010,
            0x24A5_8A40,
            0x3C06_0011,
            0x34C6_4750,
            0x0C09_E1D0,
            0x2404_0002,
            0x03E0_0008,
            0x0000_0000,
        ]);
        let calls = find_jals_in_function(&rom, 0x8000_0010, 0x8000_0000).unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].target, 0x8027_8740);
        assert_eq!(calls[0].args, [2, 0x000F_8A40, 0x0011_4750, 0]);
    }

    #[test]
    fn ori_from_zero_register_sign_extends() {
        let rom = rom_with(&[0x3404_8000, 0x0C00_0000, 0x0000_0000, 0x03E0_0008, 0]);
        let calls = find_jals_in_function(&rom, 0x10, 0).unwrap();
        assert_eq!(calls[0].args[0], 0xFFFF_8000);
    }

    #[test]
    fn other_source_register_uses_final_register_state() {
        let rom = rom_with(&[
            0x3C08_1234,
            0x2504_0010,
            0x0C00_0000,
            0x0000_0000,
            0x3C08_5678,
            0x03E0_0008,
            0,
        ]);
        let calls = find_jals_in_function(&rom, 0x10, 0).unwrap();
        assert_eq!(calls[0].args[0], 0x5678_0010);
    }

    #[test]
    fn reading_past_rom_end_is_an_error() {
        assert!(find_jals_in_function(&[0u8; 8], 0, 0).is_err());
    }
}
