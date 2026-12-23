use crate::lz4t::is_lz4t;
use crate::segments::MIO0_MAGIC;
use quad64_core::{Quad64CoreError, Result};

const CODE_START: usize = 0x1000;
const SCRIPT_SEGMENT: u8 = 0x15;
const EXECUTE_LENGTH: u8 = 0x18;
const A0: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecompLayout {
    pub scripts: (u32, u32),
    pub script_entry: u32,
    pub segment_02: (u32, u32),
}

fn words(rom: &[u8], start: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
    rom.get(start..)
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .map(move |(i, b)| (start + i * 4, u32::from_be_bytes(*b)))
}

fn word(rom: &[u8], at: usize) -> Option<u32> {
    rom.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn is_range(rom: &[u8], start: u32, end: u32) -> bool {
    start as usize >= CODE_START && start < end && end as usize <= rom.len()
}

pub fn is_compressed(data: &[u8]) -> bool {
    is_lz4t(data) || data.starts_with(&MIO0_MAGIC)
}

fn find_scripts(rom: &[u8]) -> Option<((u32, u32), u32)> {
    let execute = u32::from_be_bytes([0, EXECUTE_LENGTH, 0, SCRIPT_SEGMENT]);
    words(rom, CODE_START)
        .filter(|(_, w)| w & 0xFEFF_FFFF == execute)
        .find_map(|(at, _)| {
            let (start, end, entry) = (word(rom, at + 4)?, word(rom, at + 8)?, word(rom, at + 12)?);
            let offset = entry & 0x00FF_FFFF;
            (is_range(rom, start, end)
                && entry >> 24 == SCRIPT_SEGMENT as u32
                && offset < end - start)
                .then_some(((start, end), entry))
        })
}

fn find_compressed_load(rom: &[u8], segment: u32) -> Option<(u32, u32)> {
    let mut regs = [0u32; 32];
    let mut delay_slot = false;
    for (_, w) in words(rom, CODE_START) {
        let (rs, rt) = ((w >> 21) as usize & 0x1F, (w >> 16) as usize & 0x1F);
        let value = match w >> 26 {
            0x09 => Some(regs[rs].wrapping_add(w as u16 as i16 as u32)),
            0x0D => Some(regs[rs] | (w & 0xFFFF)),
            0x0F => Some(w << 16),
            _ => None,
        };
        if let Some(value) = value.filter(|_| rt != 0) {
            regs[rt] = value;
        }
        let [id, start, end] = [regs[A0], regs[A0 + 1], regs[A0 + 2]];
        if delay_slot
            && id == segment
            && is_range(rom, start, end)
            && is_compressed(&rom[start as usize..end as usize])
        {
            return Some((start, end));
        }
        delay_slot = matches!(w >> 26, 0x02 | 0x03);
    }
    None
}

impl DecompLayout {
    pub fn detect(rom: &[u8]) -> Result<Option<Self>> {
        let Some((scripts, script_entry)) = find_scripts(rom) else {
            return Ok(None);
        };
        let segment_02 = find_compressed_load(rom, 0x02).ok_or_else(|| {
            Quad64CoreError::UnsupportedFormat(
                "a decomp ROM whose segment 0x02 is not compressed with LZ4T or MIO0".into(),
            )
        })?;
        Ok(Some(Self {
            scripts,
            script_entry,
            segment_02,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LUI: u32 = 0x0F << 26;
    const ADDIU: u32 = 0x09 << 26;

    fn put(rom: &mut [u8], at: usize, words: &[u32]) {
        for (i, w) in words.iter().enumerate() {
            rom[at + i * 4..at + i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
    }

    fn fixture() -> Vec<u8> {
        let mut rom = vec![0u8; 0x20000];
        put(
            &mut rom,
            0x1000,
            &[
                LUI | 6 << 16 | 0x0002,
                ADDIU | 6 << 21 | 6 << 16 | 0x9100,
                LUI | 5 << 16 | 0x0002,
                ADDIU | 5 << 21 | 5 << 16 | 0x9000,
                0x02 << 26,
                ADDIU | 4 << 16 | 2,
            ],
        );
        put(
            &mut rom,
            0x2000,
            &[0x0118_0015, 0x3000, 0x3100, 0x1500_0040, 0, 0],
        );
        rom[0x19000..0x19004].copy_from_slice(b"LZ4T");
        rom
    }

    #[test]
    fn finds_scripts_and_segment_02() {
        assert_eq!(
            DecompLayout::detect(&fixture()).unwrap(),
            Some(DecompLayout {
                scripts: (0x3000, 0x3100),
                script_entry: 0x1500_0040,
                segment_02: (0x19000, 0x19100),
            })
        );
    }

    #[test]
    fn rejects_other_roms() {
        let mut rom = fixture();
        put(&mut rom, 0x200C, &[0x1500_0100]);
        assert_eq!(DecompLayout::detect(&rom).unwrap(), None);
        assert_eq!(DecompLayout::detect(&[]).unwrap(), None);
        let mut rom = fixture();
        rom[0x19000] = 0;
        assert!(DecompLayout::detect(&rom).is_err());
    }
}
