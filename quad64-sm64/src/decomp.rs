use crate::behavior::{BEHAVIOR_HANDLER_PREFIX, BehaviorFormat};
use crate::commands::CommandTable;
use crate::compression::{compressor_names, find_compressor};
use crate::fast3d::Microcode;
use crate::geolayout::{BillboardFormat, GeoCommandSet};
use crate::level::{DECOMP_SPECIAL_PRESET_SIZE, PresetTables};
use crate::levelscript::{LEVEL_HANDLER_PREFIX, level_commands, standard_level_commands};
use crate::materials::{MaterialTables, find_material_tables};
use crate::symbols::SymbolMap;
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
const F3DEX3_AUTHORS: &[u8] = b" by Sauraen & Yoshitaka Yasumoto";
const FAST3D_NAME: &[u8] = b"RSP SW Version: 2.0";
const A0: usize = 4;
const CODE_ADDRESSES: std::ops::Range<u32> = 0x8000_0400..0x8080_0000;
const MAX_CODE_END: usize = 0x20_0000;
const MAX_BOOT_END: usize = 0x2_0000;
const BEHAVIOR_HANDLERS: usize = 0x38;
const MIN_GEO_HANDLERS: usize = 0x21;
const BATCH_GEO_HANDLERS: usize = 0x25;
const LEVEL_BATCH_GEO_HANDLERS: usize = 0x30;
const MAX_HANDLER_SPREAD: u32 = 0x2000;
const FIRST_ORIGINAL_NOP: usize = 0x18;
const MAX_HANDLER_GAP: u32 = 0x1000;
const MAX_NOP_SIZE: u32 = 0x20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecompLayout {
    pub scripts: (u32, u32),
    pub script_entry: u32,
    pub segment_02: (u32, u32),
    pub presets: PresetTables,
    pub microcode: Microcode,
    pub format: ForkFormat,
    pub engine: Vec<EngineSegment>,
    pub materials: MaterialTables,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineSegment {
    pub ram: u32,
    pub rom: (u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForkFormat {
    pub billboard: BillboardFormat,
    pub geo: GeoCommandSet,
    pub level: CommandTable,
    pub behavior: BehaviorFormat,
}

pub(crate) fn words(rom: &[u8], start: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
    rom.get(start..)
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .map(move |(i, b)| (start + i * 4, u32::from_be_bytes(*b)))
}

pub(crate) fn word(rom: &[u8], at: usize) -> Option<u32> {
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

fn find_engine_segments(rom: &[u8]) -> Vec<EngineSegment> {
    let boot = &rom[..rom.len().min(MAX_BOOT_END)];
    let mut found = Vec::<EngineSegment>::new();
    let mut regs = [0u32; 32];
    let mut delay_slot = false;
    for (_, w) in words(boot, CODE_START) {
        let [rs, rt, rd] = [21, 16, 11].map(|shift| (w >> shift) as usize & 0x1F);
        let target = match (w >> 26, w & 0x3F) {
            (0x09, _) => Some((rt, regs[rs].wrapping_add(w as u16 as i16 as u32))),
            (0x0D, _) => Some((rt, regs[rs] | (w & 0xFFFF))),
            (0x0F, _) => Some((rt, w << 16)),
            (0, 0x21 | 0x25) if rt == 0 => Some((rd, regs[rs])),
            _ => None,
        };
        if let Some((register, value)) = target.filter(|(register, _)| *register != 0) {
            regs[register] = value;
        }
        let [ram, start, end] = [regs[A0], regs[A0 + 1], regs[A0 + 2]];
        let overlaps = |s: &EngineSegment| start < s.rom.1 && s.rom.0 < end;
        if delay_slot
            && is_code_address(ram)
            && is_range(rom, start, end)
            && end as usize <= MAX_CODE_END
            && !found.iter().any(overlaps)
        {
            found.push(EngineSegment {
                ram,
                rom: (start, end),
            });
        }
        delay_slot = matches!(w >> 26, 0x02 | 0x03);
    }
    found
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

fn find_presets(rom: &[u8]) -> PresetTables {
    let (macro_table, macro_count) = find_macro_presets(rom).unwrap_or_default();
    PresetTables {
        macro_table,
        macro_count,
        special_table: find_special_presets(rom),
    }
}

pub(crate) fn is_code_address(address: u32) -> bool {
    CODE_ADDRESSES.contains(&address) && address & 3 == 0
}

fn handler_tables(rom: &[u8]) -> impl Iterator<Item = Vec<u32>> + '_ {
    let code = &rom[..rom.len().min(MAX_CODE_END)];
    let mut run = Vec::new();
    words(code, CODE_START)
        .map(|(_, w)| w)
        .chain([0])
        .filter_map(move |w| {
            if is_code_address(w) {
                run.push(w);
                return None;
            }
            Some(std::mem::take(&mut run)).filter(|r| r.len() >= MIN_GEO_HANDLERS)
        })
}

fn is_one_file(handlers: &[u32]) -> bool {
    let unique = handlers.iter().collect::<BTreeSet<_>>();
    let (Some(first), Some(last)) = (unique.first(), unique.last()) else {
        return false;
    };
    unique.len() + 1 >= handlers.len() && *last - *first < MAX_HANDLER_SPREAD
}

fn does_nothing(handlers: &[u32], opcode: usize) -> bool {
    let start = handlers[opcode];
    handlers
        .iter()
        .filter(|h| **h > start)
        .min()
        .is_some_and(|end| end - start <= MAX_NOP_SIZE)
}

fn find_behavior_handlers<'a>(tables: &'a [Vec<u32>], geo: &[u32]) -> Option<&'a [u32]> {
    let geo_start = *geo.iter().min()?;
    tables
        .iter()
        .filter_map(|t| t.get(..BEHAVIOR_HANDLERS))
        .find(|t| {
            let end = t.iter().max().copied().unwrap_or_default();
            is_one_file(t) && (1..MAX_HANDLER_GAP).contains(&geo_start.wrapping_sub(end))
        })
}

fn find_geo_handlers(tables: &[Vec<u32>]) -> &[u32] {
    let sizes = MIN_GEO_HANDLERS..=LEVEL_BATCH_GEO_HANDLERS;
    let alone = tables.iter().map(Vec::as_slice);
    let after_behaviors = tables.iter().filter_map(|t| t.get(BEHAVIOR_HANDLERS..));
    alone
        .chain(after_behaviors)
        .find(|t| sizes.contains(&t.len()) && is_one_file(t))
        .unwrap_or_default()
}

fn geo_command_set(handlers: &[u32]) -> GeoCommandSet {
    match handlers.len() {
        LEVEL_BATCH_GEO_HANDLERS => GeoCommandSet::LevelBatches,
        BATCH_GEO_HANDLERS => GeoCommandSet::Batches,
        _ => GeoCommandSet::Standard,
    }
}

fn has_packed_addresses(rom: &[u8]) -> bool {
    const CALL_NATIVE: u32 = 0x0C00_0000;
    const END_LOOP: u32 = 0x0900_0000;
    let pairs = || words(rom, CODE_START).zip(words(rom, CODE_START + 4));
    let wide = pairs()
        .filter(|((_, a), (_, b))| *a == CALL_NATIVE && is_code_address(*b))
        .count();
    let packed = pairs()
        .filter(|((_, a), (_, b))| {
            a & 0xFF00_0000 == CALL_NATIVE
                && is_code_address(0x8000_0000 | (a & 0x00FF_FFFF))
                && *b == END_LOOP
        })
        .count();
    wide <= packed
}

fn guess_behavior_format(is_packed: bool, handlers: Option<&[u32]>) -> BehaviorFormat {
    if !is_packed && handlers.is_some_and(|t| does_nothing(t, FIRST_ORIGINAL_NOP)) {
        BehaviorFormat::without_or_long(is_packed)
    } else {
        BehaviorFormat::standard(is_packed)
    }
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
    if find(F3DEX3_AUTHORS).next().is_some() {
        return Ok(Microcode::F3dex3);
    }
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
        let tables = handler_tables(rom).collect::<Vec<_>>();
        let geo_handlers = find_geo_handlers(&tables);
        let geo = geo_command_set(geo_handlers);
        let symbols = SymbolMap::find(rom);
        let code = &rom[..rom.len().min(MAX_CODE_END)];
        let named = |prefix, first| symbols.as_ref()?.jump_table(code, prefix, first);
        let is_packed = has_packed_addresses(rom);
        Ok(Some(Self {
            scripts,
            script_entry,
            segment_02,
            presets: find_presets(rom),
            microcode: find_microcode(rom)?,
            format: ForkFormat {
                billboard: find_billboard_format(rom),
                geo,
                level: named(LEVEL_HANDLER_PREFIX, "load_and_execute")
                    .map_or_else(standard_level_commands, level_commands),
                behavior: match named(BEHAVIOR_HANDLER_PREFIX, "begin") {
                    Some(handlers) => BehaviorFormat::from_handlers(is_packed, handlers),
                    None => guess_behavior_format(
                        is_packed,
                        find_behavior_handlers(&tables, geo_handlers),
                    ),
                },
            },
            engine: find_engine_segments(rom),
            materials: find_material_tables(rom, geo),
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
                    special_table: Some(0x6000),
                },
                microcode: Microcode::F3dex2,
                format: ForkFormat {
                    billboard: BillboardFormat::Long,
                    geo: GeoCommandSet::Standard,
                    level: standard_level_commands(),
                    behavior: BehaviorFormat::standard(true),
                },
                engine: Vec::new(),
                materials: MaterialTables::default(),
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
        let name = b"F3DEX3_LVP_BrZ_NOC_B by Sauraen & Yoshitaka Yasumoto/Nintendo";
        rom[0x1801..0x1801 + name.len()].copy_from_slice(name);
        let layout = DecompLayout::detect(&rom).unwrap().unwrap();
        assert_eq!(layout.microcode, Microcode::F3dex3);
        let mut rom = fixture();
        rom[0x19000] = 0;
        assert!(DecompLayout::detect(&rom).is_err());
    }

    #[test]
    fn preset_tables_are_optional() {
        let mut rom = fixture();
        rom[0x4000..0x8000].fill(0);
        let layout = DecompLayout::detect(&rom).unwrap().unwrap();
        assert_eq!(layout.presets.macro_count, 0);
        assert_eq!(layout.presets.special_table, None);
    }

    #[test]
    fn engine_segments_are_found_by_their_loads() {
        let mut rom = fixture();
        put(
            &mut rom,
            0x1100,
            &[
                LUI | 4 << 16 | 0x800E,
                ADDIU | 4 << 21 | 4 << 16 | 0x0010,
                LUI | 5 << 16 | 0x0001,
                ADDIU | 5 << 21 | 5 << 16,
                LUI | 6 << 16 | 0x0001,
                0x03 << 26,
                ADDIU | 6 << 21 | 6 << 16 | 0x4000,
            ],
        );
        assert_eq!(
            find_engine_segments(&rom),
            [EngineSegment {
                ram: 0x800E_0010,
                rom: (0x1_0000, 0x1_4000),
            }]
        );
    }
}
