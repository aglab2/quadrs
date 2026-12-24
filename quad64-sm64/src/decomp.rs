use crate::compression::{compressor_names, find_compressor};
use crate::fast3d::Microcode;
use crate::geolayout::BillboardFormat;
use crate::level::{DECOMP_SPECIAL_PRESET_SIZE, PresetTables};
use quad64_core::{Quad64CoreError, Result};
use std::collections::BTreeSet;

const CODE_START: usize = 0x1000;
const SCRIPT_SEGMENT: u8 = 0x15;
const EXECUTE_LENGTH: u8 = 0x18;
const BEHAVIOR_SEGMENT: u8 = 0x13;
const MAX_MACRO_PRESETS: usize = 0x1FF - 0x1E;
const MIN_MACRO_PRESETS: usize = 300;
const MIN_SPECIAL_PRESETS: usize = 32;
const MAX_MODEL_ID: u16 = 0x0FFF;
const MICROCODE_NAME: &[u8] = b"RSP Gfx ucode ";
const FAST3D_NAME: &[u8] = b"RSP SW Version: 2.0";
const A0: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecompLayout {
    pub scripts: (u32, u32),
    pub script_entry: u32,
    pub segment_02: (u32, u32),
    pub presets: PresetTables,
    pub microcode: Microcode,
    pub billboard: BillboardFormat,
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
            && find_compressor(&rom[start as usize..end as usize]).is_some()
        {
            return Some((start, end));
        }
        delay_slot = matches!(w >> 26, 0x02 | 0x03);
    }
    None
}

fn is_macro_preset(e: &[u8; 8]) -> bool {
    e[0] == BEHAVIOR_SEGMENT && e[3] & 3 == 0 && u16::from_be_bytes([e[4], e[5]]) <= MAX_MODEL_ID
}

fn find_macro_presets(rom: &[u8]) -> Option<(u32, usize)> {
    let run = |phase: usize| {
        let entries = rom.get(phase..).unwrap_or_default().as_chunks::<8>().0;
        let mut best = (0, 0);
        let mut start = 0;
        for (i, entry) in entries.iter().enumerate() {
            if !is_macro_preset(entry) {
                start = i + 1;
            } else if i + 1 - start > best.1 {
                best = (phase + start * 8, i + 1 - start);
            }
        }
        best
    };
    let (at, count) = [run(0), run(4)].into_iter().max_by_key(|(_, n)| *n)?;
    (count >= MIN_MACRO_PRESETS).then_some((at as u32, count.min(MAX_MACRO_PRESETS)))
}

fn find_special_presets(rom: &[u8]) -> Option<u32> {
    let is_entry = |e: &[u8; DECOMP_SPECIAL_PRESET_SIZE]| {
        e[1] <= 4
            && [e[3], e[6], e[7]] == [0; 3]
            && u16::from_be_bytes([e[4], e[5]]) <= MAX_MODEL_ID
            && (e[8] == BEHAVIOR_SEGMENT || e[8..] == [0; 4])
    };
    words(rom, 0)
        .filter(|(_, w)| w & 0xFF == 0 && (w >> 16) & 0xFF <= 4)
        .find_map(|(at, _)| {
            let entries = rom[at..].as_chunks::<DECOMP_SPECIAL_PRESET_SIZE>().0;
            let count = entries
                .iter()
                .take_while(|e| e[0] != 0xFF && is_entry(e))
                .count();
            let unique = || {
                entries[..count]
                    .iter()
                    .map(|e| e[0])
                    .collect::<BTreeSet<_>>()
                    .len()
                    == count
            };
            (count >= MIN_SPECIAL_PRESETS && entries.get(count)?[0] == 0xFF && unique())
                .then_some(at as u32)
        })
}

fn find_presets(rom: &[u8]) -> Option<PresetTables> {
    let (macro_table, macro_count) = find_macro_presets(rom)?;
    Some(PresetTables {
        macro_table,
        macro_count,
        special_table: find_special_presets(rom)?,
    })
}

fn find_microcode(rom: &[u8]) -> Result<Microcode> {
    let find = |text: &'static [u8]| {
        rom.windows(text.len())
            .enumerate()
            .filter(move |(_, w)| *w == text)
            .map(move |(at, _)| &rom[at + text.len()..rom.len().min(at + text.len() + 40)])
    };
    let version = |name: &[u8]| {
        name.windows(3)
            .find(|w| w[0] == b' ' && w[1].is_ascii_digit() && w[2] == b'.')
            .map(|w| w[1])
    };
    let mut names = find(MICROCODE_NAME).filter(|n| n.starts_with(b"F3D") || n.starts_with(b"L3D"));
    match names.next() {
        Some(name) if version(name) == Some(b'2') => Ok(Microcode::F3dex2),
        Some(name) => {
            let text = name
                .iter()
                .take_while(|b| b.is_ascii_graphic() || **b == b' ');
            Err(Quad64CoreError::UnsupportedFormat(format!(
                "microcode {}",
                text.map(|b| *b as char).collect::<String>()
            )))
        }
        None if find(FAST3D_NAME).next().is_some() => Ok(Microcode::Fast3D),
        None => Err(Quad64CoreError::UnsupportedFormat(
            "a decomp ROM without a known graphics microcode".into(),
        )),
    }
}

fn find_billboard_format(rom: &[u8]) -> BillboardFormat {
    const BILLBOARD: [u32; 2] = [0x1400_0000, 0];
    const OPEN_NODE: u32 = 0x0400_0000;
    let words = rom.as_chunks::<4>().0;
    let at = |i: usize| words.get(i).map(|b| u32::from_be_bytes(*b));
    let (mut short, mut long) = (0, 0);
    for i in 0..words.len() {
        if [at(i), at(i + 1)] != BILLBOARD.map(Some) {
            continue;
        }
        if at(i + 2) == Some(OPEN_NODE) {
            short += 1;
        } else if [at(i + 2), at(i + 3), at(i + 4)] == [Some(0), Some(0), Some(OPEN_NODE)] {
            long += 1;
        }
    }
    if short > long {
        BillboardFormat::Short
    } else {
        BillboardFormat::Long
    }
}

impl DecompLayout {
    pub fn detect(rom: &[u8]) -> Result<Option<Self>> {
        let Some((scripts, script_entry)) = find_scripts(rom) else {
            return Ok(None);
        };
        let segment_02 = find_compressed_load(rom, 0x02).ok_or_else(|| {
            Quad64CoreError::UnsupportedFormat(format!(
                "a decomp ROM whose segment 0x02 is not compressed with any of {}",
                compressor_names()
            ))
        })?;
        let presets = find_presets(rom).ok_or_else(|| {
            Quad64CoreError::UnsupportedFormat(
                "a decomp ROM without macro and special object preset tables".into(),
            )
        })?;
        Ok(Some(Self {
            scripts,
            script_entry,
            segment_02,
            presets,
            microcode: find_microcode(rom)?,
            billboard: find_billboard_format(rom),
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
        let name = b"RSP Gfx ucode F3DZEX.NoN  fifo 2.08I Yoshitaka";
        rom[0x1801..0x1801 + name.len()].copy_from_slice(name);
        for i in 0..366 {
            put(&mut rom, 0x4000 + i * 8, &[0x1300_0100, 0x0074_0000]);
        }
        for i in 0..40u32 {
            let at = 0x6000 + i as usize * DECOMP_SPECIAL_PRESET_SIZE;
            put(&mut rom, at, &[i << 24, 0x0074_0000, 0x1300_4204]);
        }
        put(
            &mut rom,
            0x6000 + 40 * DECOMP_SPECIAL_PRESET_SIZE,
            &[0xFF00_0000, 0, 0],
        );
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
                presets: PresetTables {
                    macro_table: 0x4000,
                    macro_count: 366,
                    special_table: 0x6000,
                },
                microcode: Microcode::F3dex2,
                billboard: BillboardFormat::Long,
            })
        );
    }

    #[test]
    fn tells_billboard_formats_apart() {
        let mut rom = vec![0u8; 0x100];
        put(&mut rom, 0x40, &[0x1400_0000, 0, 0x0400_0000]);
        assert_eq!(find_billboard_format(&rom), BillboardFormat::Short);
        let mut rom = vec![0u8; 0x100];
        put(&mut rom, 0x40, &[0x1400_0000, 0, 0, 0, 0x0400_0000]);
        assert_eq!(find_billboard_format(&rom), BillboardFormat::Long);
    }

    #[test]
    fn rejects_other_roms() {
        let mut rom = fixture();
        put(&mut rom, 0x200C, &[0x1500_0100]);
        assert_eq!(DecompLayout::detect(&rom).unwrap(), None);
        assert_eq!(DecompLayout::detect(&[]).unwrap(), None);
        let mut rom = fixture();
        rom[0x1801..0x1840].fill(0);
        assert!(DecompLayout::detect(&rom).is_err());
        rom[0x1801..0x1801 + FAST3D_NAME.len()].copy_from_slice(FAST3D_NAME);
        let layout = DecompLayout::detect(&rom).unwrap().unwrap();
        assert_eq!(layout.microcode, Microcode::Fast3D);
        let mut rom = fixture();
        rom[0x19000] = 0;
        assert!(DecompLayout::detect(&rom).is_err());
    }
}
