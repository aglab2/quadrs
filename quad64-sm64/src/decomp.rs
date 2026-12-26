use crate::behavior::{BEHAVIOR_HANDLER_PREFIX, BehaviorFormat, LIT_BEHAVIOR_HANDLERS};
use crate::compression::deflate::decode_headerless_deflate;
use crate::compression::{compressor_names, find_compressor};
use crate::fast3d::Microcode;
use crate::geolayout::{GEO_HANDLER_PREFIX, GeoFormat};
use crate::handlers::{
    CommandLengths, Operand, fixed_lengths, has_small_constant, lengths_by_params, operands,
};
use crate::level::{
    DECOMP_SPECIAL_PRESET_SIZE, FIVE_ACTS, PresetTables, SHORT_SPECIAL_PRESET_SIZE,
};
use crate::levelscript::{LEVEL_HANDLER_PREFIX, LevelFormat, MusicLayout};
use crate::materials::{MaterialTables, find_material_tables};
use crate::rom::detect_region;
use crate::segments::{find_segment_02_load, seg15_location};
use crate::symbols::SymbolMap;
use quad64_core::{Quad64CoreError, Result};
use std::collections::BTreeSet;

const CODE_START: usize = 0x1000;
const SCRIPT_SEGMENT: u8 = 0x15;
const EXECUTE_LENGTH: u8 = 0x18;
const SHORT_EXECUTE_LENGTH: u8 = 0x10;
const BEHAVIOR_SEGMENT: u8 = 0x13;
const MAX_MACRO_PRESETS: usize = 0x1FF - 0x1E;
const MIN_MACRO_PRESETS: usize = 300;
const MIN_SPECIAL_PRESETS: usize = 32;
const MAX_SPECIAL_PRESETS: usize = 0xFF;
const MAX_MODEL_ID: u16 = 0x0FFF;
const MICROCODE_NAME: &[u8] = b"RSP Gfx ucode ";
const F3DEX3_AUTHORS: &[u8] = b" by Sauraen & Yoshitaka Yasumoto";
const FAST3D_NAME: &[u8] = b"RSP SW Version: 2.0";
const A0: usize = 4;
const CODE_ADDRESSES: std::ops::Range<u32> = 0x8000_0400..0x8080_0000;
const MAX_CODE_END: usize = 0x20_0000;
const MAX_BOOT_END: usize = 0x2_0000;
const BEHAVIOR_HANDLERS: usize = 0x38;
const LEVEL_HANDLERS: usize = 0x3C;
const ROM_RANGE_HANDLERS: [usize; 3] = [0x00, 0x01, 0x16];
const SET_MUSIC: usize = 0x36;
const PLACE_OBJECT: usize = 0x24;
const MIN_GEO_HANDLERS: usize = 0x21;
const MAX_GEO_HANDLERS: usize = 0x30;
const MIN_LIST_ENDS: usize = 8;
const JAL_DMA_READ: u32 = 0x0C09_E141;
const MAX_ARGUMENT_SETUP: usize = 10;
const HACK_ADDRESSES: std::ops::Range<u32> = 0x8036_0000..0x8080_0000;
const RETAIL_CODE: [std::ops::Range<usize>; 2] = [0x1000..0x10_8000, 0x120_0000..0x121_0000];
const ENTRY_POINT: usize = 0x08;
const SLL_2: u32 = 0x0000_0080;
const ADDU: u32 = 0x0000_0021;
const JALR: u32 = 0x0000_0009;
const MAX_TABLE_SETUP: usize = 60;
const MAX_DISPATCHED: usize = 0x48;
const GEO_LENGTHS: [(usize, usize); 4] = [(0x04, 4), (0x05, 4), (0x15, 8), (0x16, 8)];
const BEHAVIOR_LENGTHS: [(usize, usize); 4] = [(0x00, 4), (0x01, 4), (0x06, 4), (0x1C, 12)];
const JR_RA: u32 = 0x03E0_0008;
const ANCHORS: usize = 4;
const MIN_LOCATED_HANDLERS: usize = 16;
const ENGINE_MARGIN: u32 = 0x2_0000;
const MAX_HANDLER_SPREAD: u32 = 0x2000;
const MAX_HANDLER_GAP: u32 = 0x3000;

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
    pub headerless: Option<Headerless>,
}

/// How blocks that do not start with the magic of a compressor are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Headerless {
    Deflate,
    Stored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineSegment {
    pub ram: u32,
    pub rom: (u32, u32),
}

struct DispatchedHandlers {
    engine: Vec<EngineSegment>,
    geo: Vec<u32>,
    behavior: Vec<u32>,
    level: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForkFormat {
    pub geo: GeoFormat,
    pub level: LevelFormat,
    pub behavior: BehaviorFormat,
    pub special_preset_size: usize,
    pub five_acts_are_all: bool,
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

fn find_scripts(rom: &[u8], execute_length: u8) -> Option<((u32, u32), u32)> {
    let execute = u32::from_be_bytes([0, execute_length, 0, SCRIPT_SEGMENT]);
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

/// Decomp ROMs can have code that loads segment 0x02 at the same place, but not the location of the scripts.
fn is_retail_engine(rom: &[u8]) -> bool {
    let find = |region| {
        let load = find_segment_02_load(rom, region)?;
        Ok(load.zip(Some(seg15_location(rom, region)?)))
    };
    detect_region(rom)
        .and_then(find)
        .is_ok_and(|found| found.is_some_and(|(_, (start, end))| is_range(rom, start, end)))
}

pub(crate) fn find_compressed_load(rom: &[u8], segment: u32) -> Option<(u32, u32)> {
    find_load(rom, segment, |block| find_compressor(block).is_some())
}

fn find_segment_02(rom: &[u8]) -> Option<((u32, u32), Option<Headerless>)> {
    let find = |headerless, is_block: fn(&[u8]) -> bool| {
        Some((find_load(rom, 0x02, is_block)?, headerless))
    };
    find(None, |b| find_compressor(b).is_some())
        .or_else(|| {
            find(Some(Headerless::Deflate), |b| {
                decode_headerless_deflate(b).is_some()
            })
        })
        .or_else(|| find(Some(Headerless::Stored), is_uncompressed))
}

fn find_load(rom: &[u8], segment: u32, is_block: impl Fn(&[u8]) -> bool) -> Option<(u32, u32)> {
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
            && is_block(&rom[start as usize..end as usize])
        {
            return Some((start, end));
        }
        delay_slot = matches!(w >> 26, 0x02 | 0x03);
    }
    None
}

fn find_engine_segments(rom: &[u8], code_end: usize) -> Vec<EngineSegment> {
    let boot = &rom[..rom.len().min(code_end)];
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

fn function_starts(code: &[u8]) -> BTreeSet<u32> {
    let mut starts = BTreeSet::new();
    let mut after_return = None;
    for (at, w) in words(code, CODE_START) {
        after_return = match after_return {
            _ if w == JR_RA || w >> 26 == 0x02 => Some(0),
            Some(0) => Some(1),
            Some(_) if w == 0 => after_return,
            Some(_) => {
                starts.insert(at as u32);
                None
            }
            None => None,
        };
    }
    starts
}

fn rom_address(engine: &[EngineSegment], ram: u32) -> Option<u32> {
    let segment = engine
        .iter()
        .find(|s| (s.ram..s.ram + (s.rom.1 - s.rom.0)).contains(&ram))?;
    Some(ram - segment.ram + segment.rom.0)
}

/// Finds code whose load is hidden: only in one place of the ROM functions start at the addresses of the handlers.
fn locate_handlers(
    rom: &[u8],
    engine: &[EngineSegment],
    handlers: &[u32],
) -> Option<EngineSegment> {
    let handlers: BTreeSet<u32> = handlers.iter().copied().collect();
    let code = &rom[..rom.len().min(MAX_CODE_END)];
    let starts = function_starts(code);
    let is_mapped = |ram: &u32| rom_address(engine, *ram).is_some_and(|at| starts.contains(&at));
    let are_enough = |hits: usize| hits * 4 > handlers.len() * 3;
    let mapped = handlers.iter().filter(|h| is_mapped(h)).count();
    if handlers.len() < MIN_LOCATED_HANDLERS || are_enough(mapped) {
        return None;
    }
    let (first, last) = (*handlers.first()?, *handlers.last()?);
    let hits = |start: u32| {
        let places = handlers.iter().map(|h| start + (h - first));
        places.filter(|at| starts.contains(at)).count()
    };
    let anchors = handlers.iter().take(ANCHORS);
    let places: BTreeSet<u32> = anchors
        .flat_map(|h| starts.iter().filter_map(move |s| s.checked_sub(h - first)))
        .filter(|start| *start >= CODE_START as u32)
        .collect();
    let start = places.into_iter().find(|start| are_enough(hits(*start)))?;
    let before = ENGINE_MARGIN.min(start - CODE_START as u32);
    let end = (start + (last - first) + ENGINE_MARGIN).min(code.len() as u32);
    Some(EngineSegment {
        ram: first - before,
        rom: (start - before, end),
    })
}

/// Constant arguments of the calls of `dma_read` in retail ROMs. Only what is loaded past the code of the game
/// itself was put there by a hack.
pub(crate) fn find_ram_loads(rom: &[u8]) -> Vec<EngineSegment> {
    let mut found = Vec::new();
    for code in RETAIL_CODE {
        let code = code.start.min(rom.len())..code.end.min(rom.len());
        let words: Vec<u32> = words(&rom[..code.end], code.start).map(|w| w.1).collect();
        for call in words
            .iter()
            .enumerate()
            .filter_map(|(i, w)| (*w == JAL_DMA_READ).then_some(i))
        {
            let mut regs = [None; 32];
            let before = &words[call.saturating_sub(MAX_ARGUMENT_SETUP)..call];
            for w in before.iter().chain(words.get(call + 1)) {
                let [rs, rt] = [21, 16].map(|shift| (w >> shift) as usize & 0x1F);
                let source = if rs == 0 { Some(0) } else { regs[rs] };
                match w >> 26 {
                    0x09 => regs[rt] = source.map(|v: u32| v.wrapping_add(*w as i16 as u32)),
                    0x0D => regs[rt] = source.map(|v| v | (w & 0xFFFF)),
                    0x0F => regs[rt] = Some(w << 16),
                    _ => {}
                }
            }
            let [Some(ram), Some(start), Some(end)] = [regs[A0], regs[A0 + 1], regs[A0 + 2]] else {
                continue;
            };
            let fits = |ram_end| ram_end <= HACK_ADDRESSES.end;
            if HACK_ADDRESSES.contains(&ram)
                && is_range(rom, start, end)
                && ram.checked_add(end - start).is_some_and(fits)
            {
                found.push(EngineSegment {
                    ram,
                    rom: (start, end),
                });
            }
        }
    }
    found
}

fn is_uncompressed(block: &[u8]) -> bool {
    let is_list_end = |c: &&[u8; 8]| matches!(**c, [0xB8 | 0xDF, 0, 0, 0, 0, 0, 0, 0]);
    let ends = block.as_chunks::<8>().0.iter().filter(is_list_end);
    find_compressor(block).is_none() && ends.count() >= MIN_LIST_ENDS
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

fn is_special_preset(e: &[u8; DECOMP_SPECIAL_PRESET_SIZE]) -> bool {
    e[1] <= 4
        && [e[3], e[6], e[7]] == [0; 3]
        && u16::from_be_bytes([e[4], e[5]]) <= MAX_MODEL_ID
        && (e[8] == BEHAVIOR_SEGMENT || e[8..] == [0; 4])
}

fn is_short_special_preset(e: &[u8; SHORT_SPECIAL_PRESET_SIZE]) -> bool {
    e[1] <= 4 && (e[4] == BEHAVIOR_SEGMENT || e[4..] == [0; 4])
}

fn find_special_presets<const SIZE: usize>(
    rom: &[u8],
    is_entry: impl Fn(&[u8; SIZE]) -> bool,
) -> Option<u32> {
    words(rom, 0)
        .filter(|(_, w)| (w >> 16) & 0xFF <= 4)
        .find_map(|(at, _)| {
            let entries = rom[at..].as_chunks::<SIZE>().0;
            let count = entries
                .iter()
                .take(MAX_SPECIAL_PRESETS)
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

fn find_presets(rom: &[u8]) -> (PresetTables, usize) {
    let (macro_table, macro_count) = find_macro_presets(rom).unwrap_or_default();
    let (special_table, special_preset_size) =
        if let Some(table) = find_special_presets(rom, is_special_preset) {
            (Some(table), DECOMP_SPECIAL_PRESET_SIZE)
        } else if let Some(table) = find_special_presets(rom, is_short_special_preset) {
            (Some(table), SHORT_SPECIAL_PRESET_SIZE)
        } else {
            (None, DECOMP_SPECIAL_PRESET_SIZE)
        };
    let tables = PresetTables {
        macro_table,
        macro_count,
        special_table,
    };
    (tables, special_preset_size)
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

/// Tables that code uses to call the handler of the byte at a pointer. Commands that were removed have no handler.
fn dispatched_tables(rom: &[u8], engine: &[EngineSegment]) -> Vec<Vec<u32>> {
    let code = &rom[..rom.len().min(MAX_CODE_END)];
    let words: Vec<u32> = words(code, 0).map(|(_, w)| w).collect();
    let fields = |w: u32| [21, 16, 11].map(|shift| w >> shift & 0x1F);
    let mut starts = BTreeSet::new();
    for (at, call) in words.windows(4).enumerate() {
        let [shift, add, load, jump] = [call[0], call[1], call[2], call[3]];
        let [index, pointer] = [fields(shift)[2], fields(load)[1]];
        let is_dispatch = shift & 0xFFE0_07FF == SLL_2
            && add & 0xFC00_07FF == ADDU
            && load >> 26 == 0x23
            && jump & 0xFC1F_003F == JALR
            && fields(jump)[0] == pointer;
        let [a, b, _] = fields(add);
        let base = if a == index { b } else { a };
        if !is_dispatch {
            continue;
        }
        let before = &words[at.saturating_sub(MAX_TABLE_SETUP)..at];
        let find = |before: &[u32], op: u32| {
            before
                .iter()
                .rposition(|w| w >> 26 == op && fields(*w)[1] == base)
        };
        let Some(low) = find(before, 0x09) else {
            continue;
        };
        let Some(high) = find(&before[..low], 0x0F) else {
            continue;
        };
        let table = (before[high] << 16).wrapping_add(before[low] as u16 as i16 as u32);
        starts.extend(rom_address(engine, table).map(|at| at as usize / 4));
    }
    let ends = starts.iter().copied().skip(1).chain([words.len()]);
    std::iter::zip(starts.iter().copied(), ends)
        .map(|(start, end)| {
            let handlers = words[start..end].iter().copied();
            let mut table: Vec<u32> = handlers
                .take(MAX_DISPATCHED)
                .take_while(|w| *w == 0 || is_code_address(*w))
                .collect();
            let end = table
                .iter()
                .rposition(|w| *w != 0)
                .map_or(0, |last| last + 1);
            table.truncate(end);
            table
        })
        .collect()
}

fn find_dispatched_handlers(rom: &[u8]) -> Option<DispatchedHandlers> {
    let engine = whole_engine(rom)?;
    let tables = dispatched_tables(rom, &engine);
    let starts_with = |table: &[u32], lengths: &[(usize, usize)]| {
        let found = fixed_lengths(rom, &engine, table);
        lengths
            .iter()
            .all(|(opcode, length)| found.get(*opcode) == Some(&Some(*length)))
    };
    let geo = tables
        .iter()
        .map(|t| &t[..t.len().min(MAX_GEO_HANDLERS)])
        .find(|t| starts_with(t, &GEO_LENGTHS))?;
    let behavior = tables
        .iter()
        .filter(|t| t.len() >= BEHAVIOR_HANDLERS)
        .find(|t| starts_with(t, &BEHAVIOR_LENGTHS))
        .map(|t| {
            let added = &fixed_lengths(rom, &engine, t)[BEHAVIOR_HANDLERS..];
            let added = added.iter().take_while(|l| l.is_some()).count();
            t[..BEHAVIOR_HANDLERS + added].to_vec()
        });
    let level = tables
        .iter()
        .filter(|t| t.len() >= LEVEL_HANDLERS)
        .find(|t| is_level_table(rom, &engine, t));
    Some(DispatchedHandlers {
        geo: geo.to_vec(),
        behavior: behavior.unwrap_or_default(),
        level: level.cloned().unwrap_or_default(),
        engine,
    })
}

/// The console itself loads the first code.
pub(crate) fn boot_segment(rom: &[u8]) -> Option<EngineSegment> {
    let ram = word(rom, ENTRY_POINT).filter(|ram| is_code_address(*ram))?;
    let end = rom.len().min(MAX_CODE_END) as u32;
    (end > CODE_START as u32).then_some(EngineSegment {
        ram,
        rom: (CODE_START as u32, end),
    })
}

/// What the console loads ends where the first part loaded by that code starts.
fn whole_engine(rom: &[u8]) -> Option<Vec<EngineSegment>> {
    let boot = boot_segment(rom)?;
    let mut engine = find_engine_segments(rom, MAX_CODE_END);
    let is_beside = |s: &EngineSegment| s.ram.wrapping_sub(s.rom.0) != boot.ram - boot.rom.0;
    engine.retain(is_beside);
    let loaded = engine.iter().map(|s| s.rom.0).min();
    engine.push(EngineSegment {
        rom: (boot.rom.0, loaded.unwrap_or(boot.rom.1)),
        ..boot
    });
    Some(engine)
}

fn is_one_file(handlers: &[u32]) -> bool {
    let unique = handlers.iter().collect::<BTreeSet<_>>();
    let (Some(first), Some(last)) = (unique.first(), unique.last()) else {
        return false;
    };
    unique.len() + 1 >= handlers.len() && *last - *first < MAX_HANDLER_SPREAD
}

fn find_behavior_handlers<'a>(
    rom: &[u8],
    engine: &[EngineSegment],
    tables: &'a [Vec<u32>],
    geo: &[u32],
) -> Option<&'a [u32]> {
    let geo_start = *geo.iter().min()?;
    let before_geo = tables
        .iter()
        .filter_map(|t| match t.len() {
            ..BEHAVIOR_HANDLERS => None,
            LIT_BEHAVIOR_HANDLERS => Some(&t[..]),
            _ => Some(&t[..BEHAVIOR_HANDLERS]),
        })
        .find(|t| {
            let end = t.iter().max().copied().unwrap_or_default();
            is_one_file(t) && (1..MAX_HANDLER_GAP).contains(&geo_start.wrapping_sub(end))
        });
    let alone = || {
        let ends = [BEHAVIOR_HANDLERS, LIT_BEHAVIOR_HANDLERS];
        let ends = ends.map(|n| {
            tables
                .iter()
                .filter_map(move |t| t.get(t.len().checked_sub(n)?..))
        });
        let known = |t: &&[u32]| {
            let lengths = fixed_lengths(rom, engine, t);
            lengths.iter().flatten().count()
        };
        ends.into_iter()
            .flatten()
            .filter(|t| is_one_file(t) && t[0].abs_diff(geo_start) < ENGINE_MARGIN)
            .max_by_key(known)
            .filter(|t| known(t) > BEHAVIOR_HANDLERS / 2)
    };
    before_geo.or_else(alone)
}

fn find_geo_handlers(tables: &[Vec<u32>]) -> impl Iterator<Item = &[u32]> {
    let sizes = MIN_GEO_HANDLERS..=MAX_GEO_HANDLERS;
    let alone = tables.iter().map(Vec::as_slice);
    let after_behaviors = tables.iter().filter_map(|t| t.get(BEHAVIOR_HANDLERS..));
    alone
        .chain(after_behaviors)
        .filter(move |t| sizes.contains(&t.len()) && is_one_file(t))
}

/// Among the handlers of level commands, those that run a script or load code read a ROM range and an address.
fn is_level_table(rom: &[u8], engine: &[EngineSegment], handlers: &[u32]) -> bool {
    let operands = operands(rom, engine, handlers);
    ROM_RANGE_HANDLERS.iter().all(|opcode| {
        [4, 8, 12].iter().all(|offset| {
            operands[*opcode].contains(&Operand {
                offset: *offset,
                size: 4,
            })
        })
    })
}

fn find_level_handlers<'a>(
    rom: &[u8],
    engine: &[EngineSegment],
    tables: &'a [Vec<u32>],
) -> Option<&'a [u32]> {
    tables
        .iter()
        .flat_map(|t| t.windows(LEVEL_HANDLERS))
        .filter(|t| is_one_file(t))
        .find(|t| is_level_table(rom, engine, t))
}

fn find_music_layout(
    rom: &[u8],
    engine: &[EngineSegment],
    handlers: &[u32],
) -> Option<MusicLayout> {
    let operands = operands(rom, engine, handlers);
    let reads_half = |offset| operands.get(SET_MUSIC)?.get(&Operand { offset, size: 2 });
    match (reads_half(4), reads_half(6)) {
        (Some(_), None) => Some(MusicLayout::Sequence),
        (None, Some(_)) => Some(MusicLayout::ReverbAndSequence),
        _ => None,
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
        Some(name) if version(name) == Some(b'1') && name.starts_with(b"F3DEX") => {
            Ok(Microcode::F3dex)
        }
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

impl DecompLayout {
    pub fn detect(rom: &[u8]) -> Result<Option<Self>> {
        let is_decomp = || !is_retail_engine(rom) && find_segment_02(rom).is_some();
        let retail_length = || find_scripts(rom, SHORT_EXECUTE_LENGTH).filter(|_| is_decomp());
        let Some((scripts, script_entry)) =
            find_scripts(rom, EXECUTE_LENGTH).or_else(retail_length)
        else {
            return Ok(None);
        };
        let (segment_02, headerless) = find_segment_02(rom).ok_or_else(|| {
            Quad64CoreError::UnsupportedFormat(format!(
                "a decomp ROM whose segment 0x02 is not compressed with any of {}",
                compressor_names()
            ))
        })?;
        let tables = handler_tables(rom).collect::<Vec<_>>();
        let symbols = SymbolMap::find(rom);
        let code = &rom[..rom.len().min(MAX_CODE_END)];
        let named = |prefix, first| symbols.as_ref()?.jump_table(code, prefix, first);
        let mut engine = find_engine_segments(rom, MAX_BOOT_END);
        let mut locate = |addresses: &[u32]| {
            if let Some(located) = locate_handlers(rom, &engine, addresses) {
                engine.insert(0, located);
            }
            lengths_by_params(rom, &engine, addresses)
        };
        let mut dispatched = None;
        let (geo_handlers, geo) = match named(GEO_HANDLER_PREFIX, "branch_and_link") {
            Some(handlers) => {
                let (addresses, names): (Vec<_>, Vec<_>) = handlers.into_iter().unzip();
                let lengths = locate(&addresses);
                (addresses, GeoFormat::from_handlers(names, lengths))
            }
            None => {
                let candidates = find_geo_handlers(&tables).map(|t| (t.to_vec(), locate(t)));
                let (addresses, lengths) = candidates
                    .reduce(|best, next| {
                        let is_read = best.1.iter().any(|l| !l.is_empty());
                        if is_read { best } else { next }
                    })
                    .unwrap_or_default();
                if lengths.iter().all(CommandLengths::is_empty) {
                    dispatched = find_dispatched_handlers(rom);
                }
                if let Some(found) = &dispatched {
                    engine.clone_from(&found.engine);
                    let lengths = lengths_by_params(rom, &engine, &found.geo);
                    (found.geo.clone(), GeoFormat::from_lengths(lengths))
                } else {
                    (addresses, GeoFormat::from_lengths(lengths))
                }
            }
        };
        let behavior = match named(BEHAVIOR_HANDLER_PREFIX, "begin") {
            Some(handlers) => {
                let (addresses, names): (Vec<_>, Vec<_>) = handlers.into_iter().unzip();
                BehaviorFormat::from_handlers(names, fixed_lengths(rom, &engine, &addresses))
            }
            None => {
                let handlers = match &dispatched {
                    Some(found) => &found.behavior,
                    None => find_behavior_handlers(rom, &engine, &tables, &geo_handlers)
                        .unwrap_or_default(),
                };
                BehaviorFormat::from_lengths(fixed_lengths(rom, &engine, handlers))
            }
        };
        let materials = find_material_tables(rom, geo.has_command("node_batch_display_list"));
        let (presets, special_preset_size) = find_presets(rom);
        let (level, level_handlers) = match named(LEVEL_HANDLER_PREFIX, "load_and_execute") {
            Some(handlers) => {
                let (addresses, names): (Vec<_>, Vec<_>) = handlers.into_iter().unzip();
                let music = find_music_layout(rom, &engine, &addresses);
                (LevelFormat::from_handlers(names, music), addresses)
            }
            None => {
                let handlers = match &dispatched {
                    Some(found) => &found.level,
                    None => find_level_handlers(rom, &engine, &tables).unwrap_or_default(),
                };
                let music = find_music_layout(rom, &engine, handlers);
                (LevelFormat::hackersm64(music), handlers.to_vec())
            }
        };
        let five_acts_are_all = level_handlers
            .get(PLACE_OBJECT)
            .is_some_and(|h| has_small_constant(rom, &engine, *h, u32::from(FIVE_ACTS)));
        Ok(Some(Self {
            scripts,
            script_entry,
            segment_02,
            presets,
            microcode: find_microcode(rom)?,
            format: ForkFormat {
                geo,
                level,
                behavior,
                special_preset_size,
                five_acts_are_all,
            },
            engine,
            materials,
            headerless,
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
                    geo: GeoFormat::from_lengths(Vec::new()),
                    level: LevelFormat::hackersm64(None),
                    behavior: BehaviorFormat::from_lengths(Vec::new()),
                    special_preset_size: DECOMP_SPECIAL_PRESET_SIZE,
                    five_acts_are_all: false,
                },
                engine: Vec::new(),
                materials: MaterialTables::default(),
                headerless: None,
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
    fn executes_of_retail_length_need_another_engine() {
        let mut rom = fixture();
        rom.resize(0x80_0000, 0);
        rom[0x3E] = b'E';
        put(&mut rom, 0x2000, &[0x0110_0015]);
        rom[0x6000..0x7000].fill(0);
        for i in 0..40u32 {
            let at = 0x6000 + i as usize * SHORT_SPECIAL_PRESET_SIZE;
            put(&mut rom, at, &[i << 24 | 0x74, 0x1300_4204]);
        }
        put(
            &mut rom,
            0x6000 + 40 * SHORT_SPECIAL_PRESET_SIZE,
            &[0xFF00_0000],
        );
        let layout = DecompLayout::detect(&rom).unwrap().unwrap();
        assert_eq!(layout.scripts, (0x3000, 0x3100));
        assert_eq!(layout.format.level, LevelFormat::hackersm64(None));
        assert_eq!(layout.format.special_preset_size, SHORT_SPECIAL_PRESET_SIZE);
        assert_eq!(layout.presets.special_table, Some(0x6000));

        let retail_loader = 0x3964;
        put(
            &mut rom,
            retail_loader,
            &[ADDIU | 4 << 16 | 2, 0x03 << 26, 0, 0x03E0_0008, 0],
        );
        assert!(DecompLayout::detect(&rom).unwrap().is_some());

        rom.resize(0x2A_6234, 0);
        put(&mut rom, 0x2A_622C, &[0x3000, 0x3100]);
        assert_eq!(DecompLayout::detect(&rom).unwrap(), None);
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
            find_engine_segments(&rom, MAX_BOOT_END),
            [EngineSegment {
                ram: 0x800E_0010,
                rom: (0x1_0000, 0x1_4000),
            }]
        );
    }

    #[test]
    fn ram_loads_of_hacks_are_found_by_their_constants() {
        let load = |ram: u32| {
            [
                0x3C04_0000 | ram >> 16,
                0x3C05_0002,
                0x24A5_8000,
                0x3C06_0002,
                JAL_DMA_READ,
                0x24C6_8010,
            ]
        };
        let mut rom = vec![0; 0x2_0000];
        put(&mut rom, 0x2000, &load(0x8040_0000));
        put(&mut rom, 0x3000, &load(0x8024_0000));
        let want = EngineSegment {
            ram: 0x8040_0000,
            rom: (0x1_8000, 0x1_8010),
        };
        assert_eq!(find_ram_loads(&rom), [want]);
        put(&mut rom, 0x2004, &[0]);
        assert_eq!(find_ram_loads(&rom), []);
    }

    #[test]
    fn handlers_are_located_by_the_starts_of_functions() {
        let mut rom = vec![0xFF; 0x1_0000];
        let starts: Vec<u32> = (0..20).map(|i| 0x4000 + i * (i + 3) * 8).collect();
        for start in &starts {
            put(&mut rom, *start as usize - 8, &[JR_RA, 0]);
        }
        let handlers: Vec<u32> = starts.iter().map(|s| s + 0x8020_0000).collect();
        let found = locate_handlers(&rom, &[], &handlers).unwrap();
        assert_eq!(found.ram - found.rom.0, 0x8020_0000);
        assert_eq!(locate_handlers(&rom, &[found], &handlers), None);
        assert_eq!(locate_handlers(&rom, &[], &handlers[..8]), None);
    }

    #[test]
    fn dispatched_tables_may_lack_handlers() {
        let mut rom = vec![0; 0x4000];
        put(&mut rom, ENTRY_POINT, &[0x8020_0000]);
        let dispatch = |table: u32| {
            [
                LUI | 2 << 16 | 0x8020,
                ADDIU | 2 << 21 | 2 << 16 | table,
                4 << 16 | 3 << 11 | SLL_2,
                3 << 21 | 2 << 16 | 3 << 11 | ADDU,
                0x23 << 26 | 3 << 21 | 3 << 16,
                3 << 21 | 31 << 11 | JALR,
            ]
        };
        put(&mut rom, 0x1100, &dispatch(0x1000));
        put(&mut rom, 0x1200, &dispatch(0x1010));
        put(&mut rom, 0x2000, &[0x8020_0400, 0, 0x8020_0500, 0]);
        put(&mut rom, 0x2010, &[0, 0x8020_0600, 0x1234_5678]);
        let engine = whole_engine(&rom).unwrap();
        assert_eq!(engine[0].ram, 0x8020_0000);
        assert_eq!(
            dispatched_tables(&rom, &engine),
            [vec![0x8020_0400, 0, 0x8020_0500], vec![0, 0x8020_0600]]
        );
    }
}
