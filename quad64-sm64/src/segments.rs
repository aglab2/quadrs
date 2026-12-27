use crate::assembly::find_jals_in_function;
use crate::compression::deflate::inflate_headerless;
use crate::compression::find_compressor;
#[cfg(test)]
use crate::decomp::ForkFormat;
use crate::decomp::{DecompLayout, EngineSegment, Headerless, find_ram_loads};
use crate::dialect::{Dialect, HackerSm64, Vanilla};
use crate::fast3d::{DisplayList, Microcode};
use crate::geolayout::LevelContext;
use crate::handlers::{Constants, constants_of_draw_call};
use crate::level::PresetTables;
#[cfg(test)]
use crate::materials::MaterialTables;
use crate::moving_texture::{MovingSurface, MovingTextures};
use crate::render_mode::LayerModes;
use crate::rom::{RomDescriptor, RomRegion};
use crate::unpacked::UnpackedBlocks;
use quad64_core::{Quad64CoreError, Result};
use std::collections::BTreeMap;
use std::ops::{Deref, Range};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub const SEG02_DEFAULT_LOCATION: (u32, u32) = (0x108A40, 0x114750);
pub const MIO0_MAGIC: [u8; 4] = *b"MIO0";
const ENGINE_SEGMENT: u8 = 0x80;
const NULL_SEGMENT: u8 = 0x00;
const BLOCK_HEADER_SIZE: usize = 0x10;
pub const LEVEL_SCRIPT_START: u32 = 0x1500_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentBank {
    pub rom_start: u32,
    pub is_compressed: bool,
    pub data: SegmentData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentData {
    Rom(Range<usize>),
    Unpacked(Arc<Vec<u8>>),
}

impl SegmentBank {
    pub fn bytes<'a>(&'a self, rom: &'a [u8]) -> &'a [u8] {
        match &self.data {
            SegmentData::Rom(range) => rom.get(range.clone()).unwrap_or_default(),
            SegmentData::Unpacked(data) => data,
        }
    }

    pub(crate) fn is_same(&self, other: &Self) -> bool {
        let is_same_data = match (&self.data, &other.data) {
            (SegmentData::Rom(a), SegmentData::Rom(b)) => a == b,
            (SegmentData::Unpacked(a), SegmentData::Unpacked(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        is_same_data
            && (self.rom_start, self.is_compressed) == (other.rom_start, other.is_compressed)
    }

    pub(crate) fn is_in_rom(&self, edited: &Range<usize>) -> bool {
        matches!(&self.data, SegmentData::Rom(r) if r.start < edited.end && edited.start < r.end)
    }
}

/// The banks with the ROM that they were loaded from, to read their data.
#[derive(Debug, Clone, Copy)]
pub struct Segments<'a> {
    rom: &'a [u8],
    banks: &'a SegmentBanks,
}

impl Deref for Segments<'_> {
    type Target = SegmentBanks;

    fn deref(&self) -> &SegmentBanks {
        self.banks
    }
}

impl<'a> Segments<'a> {
    pub fn data(self, segment: u8, area: Option<u8>) -> Option<&'a [u8]> {
        self.banks.bank(segment, area).map(|b| b.bytes(self.rom))
    }

    pub fn read(self, address: u32, len: usize, area: Option<u8>) -> Result<&'a [u8]> {
        let (segment, offset) = split_segmented(address);
        let data = self
            .data(segment, area)
            .ok_or(Quad64CoreError::UnmappedSegment { segment })?;
        let start = offset as usize;
        data.get(start..start + len)
            .ok_or(Quad64CoreError::OutOfBounds { offset: start, len })
    }

    pub fn read_padded(self, address: u32, len: usize, area: Option<u8>) -> Vec<u8> {
        let (segment, offset) = split_segmented(address);
        let mut out = vec![0u8; len];
        if let Some(data) = self.data(segment, area) {
            let start = (offset as usize).min(data.len());
            let src = &data[start..(start + len).min(data.len())];
            out[..src.len()].copy_from_slice(src);
        }
        out
    }

    pub(crate) fn moving_surface(self, function: u32, id: u32) -> Option<MovingSurface> {
        self.moving_textures.surface(self.rom, function, id)
    }

    pub(crate) fn constants_of_draw_call(self, function: u32, number: u32) -> Constants {
        constants_of_draw_call(self.rom, self.moving_textures.engine(), function, number)
    }

    pub(crate) fn layer_material(self, layer: u8, list: &DisplayList) -> Option<u32> {
        self.decomp()?.materials.for_layer(self, layer, list)
    }
}

/// The segments that were asked for, present or not.
#[derive(Debug, Clone, Default)]
struct Reads(Option<Arc<[AtomicU64; 4]>>);

impl PartialEq for Reads {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Reads {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment02Info {
    pub rom_start: u32,
    pub rom_end: u32,
    pub is_mio0: bool,
    pub is_fake_mio0: bool,
    pub uncompressed_offset: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SegmentBanks {
    decomp: Option<Arc<DecompLayout>>,
    fork: Option<&'static HackerSm64>,
    level_context: LevelContext,
    layer_modes: Arc<LayerModes>,
    moving_textures: Arc<MovingTextures>,
    ram: Arc<Vec<(u32, u32)>>,
    unpacked: UnpackedBlocks,
    reads: Reads,
    global: BTreeMap<u8, SegmentBank>,
    per_area: BTreeMap<u8, BTreeMap<u8, SegmentBank>>,
}

pub fn split_segmented(address: u32) -> (u8, u32) {
    ((address >> 24) as u8, address & 0x00FF_FFFF)
}

pub fn seg15_location(rom: &[u8], region: RomRegion) -> Result<(u32, u32)> {
    Ok(match region {
        RomRegion::NorthAmerica => (read_u32(rom, 0x2A622C)?, read_u32(rom, 0x2A6230)?),
        RomRegion::Europe => (0x28CEE0, 0x28D8F0),
        RomRegion::Japan => (0x2AA240, 0x2AAC50),
        RomRegion::JapanShindou => (0x286AC0, 0x2874D0),
        RomRegion::IQue => (0x298AE0, 0x2994F0),
    })
}

pub fn seg02_init_function(region: RomRegion) -> (u32, u32) {
    match region {
        RomRegion::NorthAmerica => (0x80248964, 0x80245000),
        RomRegion::Europe => (0x80244100, 0x80240800),
        RomRegion::Japan => (0x80248934, 0x80245000),
        RomRegion::JapanShindou => (0x8024B958, 0x80248000),
        RomRegion::IQue => (0x8024B968, 0x80248000),
    }
}

pub(crate) fn find_segment_02_load(rom: &[u8], region: RomRegion) -> Result<Option<(u32, u32)>> {
    let (func, ram_to_rom) = seg02_init_function(region);
    let calls = find_jals_in_function(rom, func, ram_to_rom)?;
    let load = calls.iter().rfind(|call| call.args[0] == 0x02);
    Ok(load.map(|call| (call.args[1], call.args[2])))
}

pub fn find_segment_02(rom: &[u8], region: RomRegion) -> Result<Segment02Info> {
    let mut info = Segment02Info {
        rom_start: SEG02_DEFAULT_LOCATION.0,
        rom_end: SEG02_DEFAULT_LOCATION.1,
        is_mio0: false,
        is_fake_mio0: false,
        uncompressed_offset: 0,
    };
    if let Some((a1, a2)) = find_segment_02_load(rom, region)? {
        info.rom_start = a1;
        info.rom_end = a2;
        if read_u32(rom, a1 as usize)?.to_be_bytes() == MIO0_MAGIC {
            info.is_mio0 = true;
            let comp = read_u32(rom, a1 as usize + 0x8)? as i32;
            let uncomp = read_u32(rom, a1 as usize + 0xC)? as i32;
            info.is_fake_mio0 = is_fake_mio0_at(rom, a1, comp, uncomp);
            info.uncompressed_offset = uncomp as u32;
        }
    }
    Ok(info)
}

pub fn is_fake_mio0_at(rom: &[u8], start: u32, comp_offset: i32, uncomp_offset: i32) -> bool {
    if uncomp_offset.wrapping_sub(comp_offset) != 2 {
        return false;
    }
    let at = start.wrapping_add(comp_offset as u32) as usize;
    rom.get(at..at + 2).is_some_and(|h| h == [0, 0])
}

impl SegmentBanks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_rom<'a>(&'a self, rom: &'a [u8]) -> Segments<'a> {
        Segments { rom, banks: self }
    }

    pub fn for_rom(rom: &RomDescriptor) -> Result<Self> {
        Self::for_rom_bytes(&rom.data, rom.region)
    }

    pub fn for_rom_bytes(rom: &[u8], region: RomRegion) -> Result<Self> {
        let mut banks = Self::new();
        banks.layer_modes = Arc::new(LayerModes::find(rom).unwrap_or_default());
        if let Some(layout) = DecompLayout::detect(rom)?.map(Arc::new) {
            banks.set_layout(layout.clone());
            banks.load_raw(rom, 0x15, layout.scripts.0, layout.scripts.1, None)?;
            banks.load_compressed(rom, 0x02, layout.segment_02.0, layout.segment_02.1)?;
            banks.load_engine(rom, &layout.engine)?;
            banks.moving_textures = Arc::new(MovingTextures::find(rom, region, &banks));
            return Ok(banks);
        }
        let (start, end) = seg15_location(rom, region)?;
        banks.load_raw(rom, 0x15, start, end, None)?;
        let seg02 = find_segment_02(rom, region)?;
        if seg02.is_mio0 {
            banks.load_compressed(rom, 0x02, seg02.rom_start, seg02.rom_end)?;
        } else {
            banks.load_raw(rom, 0x02, seg02.rom_start, seg02.rom_end, None)?;
        }
        if region == RomRegion::NorthAmerica {
            banks.load_ram(rom);
        }
        banks.moving_textures = Arc::new(MovingTextures::find(rom, region, &banks));
        Ok(banks)
    }

    #[cfg(test)]
    pub(crate) fn set_decomp_for_tests(&mut self, format: ForkFormat) {
        self.set_layout(Arc::new(DecompLayout {
            scripts: (0, 0),
            script_entry: 0,
            segment_02: (0, 0),
            presets: PresetTables::for_region(RomRegion::NorthAmerica),
            microcode: Microcode::F3dex2,
            format,
            engine: Vec::new(),
            materials: MaterialTables::default(),
            headerless: None,
        }));
    }

    fn set_layout(&mut self, layout: Arc<DecompLayout>) {
        self.fork = Some(HackerSm64::with_format(&layout.format));
        self.decomp = Some(layout);
    }

    pub fn decomp(&self) -> Option<&DecompLayout> {
        self.decomp.as_deref()
    }

    pub fn dialect(&self) -> &'static dyn Dialect {
        match self.fork {
            Some(fork) => fork,
            None => &Vanilla,
        }
    }

    pub(crate) fn has_geo_command(&self, handler: &str) -> bool {
        self.decomp()
            .is_some_and(|d| d.format.geo.has_command(handler))
    }

    pub(crate) fn set_level_context(&mut self, context: LevelContext) {
        self.level_context = context;
    }

    pub(crate) fn level_context(&self) -> &LevelContext {
        &self.level_context
    }

    /// A copy that notes the segments read from it.
    pub(crate) fn tracked(&self) -> Self {
        Self {
            reads: Reads(Some(Arc::default())),
            ..self.clone()
        }
    }

    pub(crate) fn segments_read(&self) -> impl Iterator<Item = u8> {
        (0..=u8::MAX).filter(|segment| {
            self.reads.0.as_ref().is_some_and(|reads| {
                let of_part = reads[usize::from(segment / 64)].load(Ordering::Relaxed);
                of_part >> (segment % 64) & 1 != 0
            })
        })
    }

    pub(crate) fn level_batches(&self) -> Option<u32> {
        self.level_context.batches
    }

    pub(crate) fn render_offset(&self, area: u8) -> [i32; 3] {
        self.level_context
            .render_offsets
            .get(&area)
            .copied()
            .unwrap_or_default()
    }

    pub(crate) fn has_area_banks(&self, area: u8) -> bool {
        self.per_area.get(&area).is_some_and(|m| !m.is_empty())
    }

    pub(crate) fn batch_material(&self, layer: u8, batch: u16) -> Option<u32> {
        self.decomp()?.materials.batch(layer, batch)
    }

    pub(crate) fn coin_material(&self) -> Option<u32> {
        self.decomp()?.materials.alpha.first().copied()
    }

    pub fn moving_textures(&self) -> &MovingTextures {
        &self.moving_textures
    }

    pub fn layer_modes(&self) -> &LayerModes {
        &self.layer_modes
    }

    pub fn microcode(&self) -> Microcode {
        self.decomp().map_or(Microcode::Fast3D, |d| d.microcode)
    }

    pub fn model_id(&self, model: u16) -> u16 {
        self.dialect().model_id(model)
    }

    pub fn preset_tables(&self, region: RomRegion) -> PresetTables {
        self.decomp()
            .map_or_else(|| PresetTables::for_region(region), |d| d.presets)
    }

    pub fn script_entry(&self) -> u32 {
        self.decomp().map_or(LEVEL_SCRIPT_START, |d| d.script_entry)
    }

    pub fn insert(&mut self, segment: u8, bank: SegmentBank, area: Option<u8>) {
        match area {
            Some(a) => {
                self.per_area.entry(a).or_default().insert(segment, bank);
            }
            None => {
                self.global.insert(segment, bank);
            }
        }
    }

    fn load_engine(&mut self, rom: &[u8], parts: &[EngineSegment]) -> Result<()> {
        let mut data = Vec::new();
        for part in parts {
            let bytes = rom.get(part.rom.0 as usize..part.rom.1 as usize).ok_or(
                Quad64CoreError::OutOfBounds {
                    offset: part.rom.0 as usize,
                    len: (part.rom.1 - part.rom.0) as usize,
                },
            )?;
            let start = split_segmented(part.ram).1 as usize;
            if data.len() < start + bytes.len() {
                data.resize(start + bytes.len(), 0);
            }
            data[start..start + bytes.len()].copy_from_slice(bytes);
        }
        if !data.is_empty() {
            let bank = SegmentBank {
                rom_start: 0,
                is_compressed: true,
                data: SegmentData::Unpacked(Arc::new(data)),
            };
            self.insert(ENGINE_SEGMENT, bank, None);
        }
        Ok(())
    }

    /// Hacks copy display lists and scripts to fixed addresses when the game starts.
    fn load_ram(&mut self, rom: &[u8]) {
        let loads = find_ram_loads(rom);
        let offset = |ram: u32| split_segmented(ram).1 as usize;
        let len = |l: &EngineSegment| (l.rom.1 - l.rom.0) as usize;
        let Some(end) = loads.iter().map(|l| offset(l.ram) + len(l)).max() else {
            return;
        };
        let mut data = vec![0; end];
        for load in &loads {
            data[offset(load.ram)..][..len(load)]
                .copy_from_slice(&rom[load.rom.0 as usize..load.rom.1 as usize]);
        }
        let bank = SegmentBank {
            rom_start: 0,
            is_compressed: true,
            data: SegmentData::Unpacked(Arc::new(data)),
        };
        self.insert(NULL_SEGMENT, bank.clone(), None);
        self.insert(ENGINE_SEGMENT, bank, None);
        let range = |l: &EngineSegment| (offset(l.ram) as u32, (offset(l.ram) + len(l)) as u32);
        self.ram = Arc::new(loads.iter().map(range).collect());
    }

    /// Segment 0x00 is the RAM: a pointer there is null unless something was copied to its address.
    pub(crate) fn is_mapped_ram(&self, segment: u8, offset: u32) -> bool {
        segment != NULL_SEGMENT || self.ram.iter().any(|r| (r.0..r.1).contains(&offset))
    }

    pub fn load_raw(
        &mut self,
        rom: &[u8],
        segment: u8,
        start: u32,
        end: u32,
        area: Option<u8>,
    ) -> Result<()> {
        if start > end {
            return Ok(());
        }
        let range = start as usize..end as usize;
        if range.end > rom.len() {
            return Err(Quad64CoreError::OutOfBounds {
                offset: range.start,
                len: range.len(),
            });
        }
        self.insert(
            segment,
            SegmentBank {
                rom_start: start,
                is_compressed: false,
                data: SegmentData::Rom(range),
            },
            area,
        );
        Ok(())
    }

    pub fn load_compressed(&mut self, rom: &[u8], segment: u8, start: u32, end: u32) -> Result<()> {
        let (from, to) = (start as usize, (end as usize).min(rom.len()));
        if start > end || rom.len() < from + BLOCK_HEADER_SIZE {
            return Ok(());
        }
        let Some(compressor) = find_compressor(&rom[from..]) else {
            let headerless = self.decomp.as_ref().and_then(|d| d.headerless);
            if start == end {
                return Ok(());
            }
            match headerless {
                Some(Headerless::Deflate) => {
                    let block = &rom[from..to];
                    let unpacked = self.unpacked.get((start, end)).or_else(|| {
                        let data = Arc::new(inflate_headerless(block)?.0);
                        self.unpacked.keep((start, end), data.clone());
                        Some(data)
                    });
                    if let Some(data) = unpacked {
                        let bank = SegmentBank {
                            rom_start: 0,
                            is_compressed: true,
                            data: SegmentData::Unpacked(data),
                        };
                        self.insert(segment, bank, None);
                        return Ok(());
                    }
                }
                Some(Headerless::Stored) => {
                    return self.load_raw(rom, segment, start, to as u32, None);
                }
                None => {}
            }
            return self.dialect().unknown_compression(segment, start);
        };
        let block = &rom[from..to];
        let stored = compressor.stored_payload(block);
        let data = if let Some(range) = compressor.stored_data(block) {
            SegmentData::Rom(from + range.start..from + range.end)
        } else if stored.is_some() {
            SegmentData::Unpacked(Arc::new(compressor.decode(block)?))
        } else if let Some(data) = self.unpacked.get((start, end)) {
            SegmentData::Unpacked(data)
        } else {
            let data = Arc::new(compressor.decode(block)?);
            self.unpacked.keep((start, end), data.clone());
            SegmentData::Unpacked(data)
        };
        self.insert(
            segment,
            SegmentBank {
                rom_start: stored.map_or(0, |offset| start.wrapping_add(offset)),
                is_compressed: stored.is_none(),
                data,
            },
            None,
        );
        Ok(())
    }

    pub fn unload(&mut self, segment: u8, area: Option<u8>) -> Option<SegmentBank> {
        match area {
            Some(a) => self.per_area.get_mut(&a)?.remove(&segment),
            None => self.global.remove(&segment),
        }
    }

    pub fn clear_level(&mut self) {
        self.global
            .retain(|seg, _| matches!(*seg, NULL_SEGMENT | 0x02 | 0x15 | ENGINE_SEGMENT));
        self.per_area.clear();
        self.level_context = LevelContext::default();
    }

    pub fn bank(&self, segment: u8, area: Option<u8>) -> Option<&SegmentBank> {
        if let Some(reads) = &self.reads.0 {
            reads[usize::from(segment / 64)].fetch_or(1 << (segment % 64), Ordering::Relaxed);
        }
        area.and_then(|a| self.per_area.get(&a))
            .and_then(|m| m.get(&segment))
            .or_else(|| self.global.get(&segment))
    }

    pub fn is_loaded(&self, segment: u8, area: Option<u8>) -> bool {
        self.bank(segment, area).is_some()
    }

    pub fn is_compressed(&self, segment: u8, area: Option<u8>) -> bool {
        self.bank(segment, area).is_some_and(|b| b.is_compressed)
    }

    pub fn segment_start(&self, segment: u8, area: Option<u8>) -> u32 {
        self.bank(segment, area).map_or(0, |b| b.rom_start)
    }

    pub fn resolve_parts(&self, segment: u8, offset: u32, area: Option<u8>) -> Result<u32> {
        let bank = self
            .bank(segment, area)
            .ok_or(Quad64CoreError::UnmappedSegment { segment })?;
        if bank.is_compressed {
            return Err(Quad64CoreError::CompressedSegment { segment });
        }
        Ok(bank.rom_start.wrapping_add(offset))
    }

    pub fn resolve(&self, address: u32, area: Option<u8>) -> Result<u32> {
        let (segment, offset) = split_segmented(address);
        self.resolve_parts(segment, offset, area)
    }

    pub fn global_banks(&self) -> impl Iterator<Item = (u8, &SegmentBank)> {
        self.global.iter().map(|(s, b)| (*s, b))
    }

    pub fn area_banks(&self) -> impl Iterator<Item = (u8, u8, &SegmentBank)> {
        self.per_area
            .iter()
            .flat_map(|(a, m)| m.iter().map(move |(s, b)| (*a, *s, b)))
    }
}

fn read_u32(data: &[u8], o: usize) -> Result<u32> {
    data.get(o..o + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(Quad64CoreError::OutOfBounds { offset: o, len: 4 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compression::mio0::encode_mio0;

    fn rom() -> Vec<u8> {
        (0..0x2000u32).map(|i| i as u8).collect()
    }

    #[test]
    fn load_and_resolve() {
        let rom = rom();
        let mut b = SegmentBanks::new();
        b.load_raw(&rom, 0x07, 0x100, 0x200, None).unwrap();
        assert_eq!(b.resolve(0x0700_0010, None).unwrap(), 0x110);
        assert_eq!(
            b.with_rom(&rom).read(0x0700_0004, 2, None).unwrap(),
            &[4, 5]
        );
        assert_eq!(b.with_rom(&rom).data(0x07, None).unwrap().len(), 0x100);
        assert!(b.unload(0x07, None).is_some());
        assert!(matches!(
            b.resolve(0x0700_0010, None),
            Err(Quad64CoreError::UnmappedSegment { segment: 0x07 })
        ));
    }

    #[test]
    fn unmapped_segment_is_typed_error() {
        let b = SegmentBanks::new();
        assert!(matches!(
            b.resolve(0x0E00_0000, Some(1)),
            Err(Quad64CoreError::UnmappedSegment { segment: 0x0E })
        ));
        assert!(b.with_rom(&[]).read(0x0E00_0000, 4, None).is_err());
        assert_eq!(
            b.with_rom(&[]).read_padded(0x0E00_0000, 4, None),
            vec![0; 4]
        );
    }

    #[test]
    fn start_after_end_is_ignored() {
        let rom = rom();
        let mut b = SegmentBanks::new();
        b.load_raw(&rom, 0x07, 0x200, 0x100, None).unwrap();
        assert!(!b.is_loaded(0x07, None));
    }

    #[test]
    fn area_bank_overrides_global_and_falls_back() {
        let rom = rom();
        let mut b = SegmentBanks::new();
        b.load_raw(&rom, 0x0E, 0x100, 0x200, None).unwrap();
        b.load_raw(&rom, 0x0E, 0x400, 0x500, Some(2)).unwrap();
        assert_eq!(b.resolve(0x0E00_0000, Some(2)).unwrap(), 0x400);
        assert_eq!(b.resolve(0x0E00_0000, Some(1)).unwrap(), 0x100);
        assert_eq!(b.resolve(0x0E00_0000, None).unwrap(), 0x100);
    }

    #[test]
    fn clear_level_keeps_segments_02_and_15() {
        let rom = rom();
        let mut b = SegmentBanks::new();
        for seg in [0x02, 0x15, 0x07, 0x19] {
            b.load_raw(&rom, seg, 0, 0x10, None).unwrap();
        }
        b.load_raw(&rom, 0x0E, 0, 0x10, Some(1)).unwrap();
        b.clear_level();
        let left: Vec<u8> = b.global_banks().map(|(s, _)| s).collect();
        assert_eq!(left, vec![0x02, 0x15]);
        assert_eq!(b.area_banks().count(), 0);
    }

    #[test]
    fn mio0_bank_cannot_be_resolved_but_fake_mio0_can() {
        let payload: Vec<u8> = (0..64u8).collect();
        let enc = encode_mio0(&payload).unwrap();
        let mut rom = vec![0u8; 0x10 + enc.len() + 0x10];
        rom[0x10..0x10 + enc.len()].copy_from_slice(&enc);
        let mut b = SegmentBanks::new();
        b.load_compressed(&rom, 0x08, 0x10, 0x10 + enc.len() as u32)
            .unwrap();
        assert_eq!(
            b.with_rom(&rom).data(0x08, None).unwrap(),
            payload.as_slice()
        );
        assert!(matches!(
            b.resolve(0x0800_0000, None),
            Err(Quad64CoreError::CompressedSegment { segment: 0x08 })
        ));

        let mut fake = vec![0u8; 0x100];
        fake[0x20..0x24].copy_from_slice(b"MIO0");
        fake[0x24..0x28].copy_from_slice(&4u32.to_be_bytes());
        fake[0x28..0x2C].copy_from_slice(&0x12u32.to_be_bytes());
        fake[0x2C..0x30].copy_from_slice(&0x14u32.to_be_bytes());
        fake[0x34..0x38].copy_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);
        fake[0x30] = 0xF0;
        let mut b = SegmentBanks::new();
        b.load_compressed(&fake, 0x08, 0x20, 0x40).unwrap();
        assert!(!b.is_compressed(0x08, None));
        assert_eq!(b.resolve(0x0800_0000, None).unwrap(), 0x34);
        assert_eq!(
            b.with_rom(&fake).data(0x08, None).unwrap(),
            [0xAA, 0xBB, 0xCC, 0xDD]
        );
        fake[0x35] = 0x11;
        assert_eq!(
            b.with_rom(&fake).data(0x08, None).unwrap(),
            [0xAA, 0x11, 0xCC, 0xDD]
        );
    }

    #[test]
    fn non_mio0_data_is_skipped_by_checked_loader() {
        let rom = rom();
        let mut b = SegmentBanks::new();
        b.load_compressed(&rom, 0x08, 0x10, 0x100).unwrap();
        assert!(!b.is_loaded(0x08, None));
    }

    #[test]
    fn seg02_defaults_when_no_load_call_found() {
        let rom = vec![0u8; 0x40_0000];
        let info = find_segment_02(&rom, RomRegion::NorthAmerica).unwrap();
        assert_eq!((info.rom_start, info.rom_end), SEG02_DEFAULT_LOCATION);
        assert!(!info.is_mio0);
    }

    #[test]
    fn seg02_found_from_init_function_and_seg15_loaded() {
        let mut rom = vec![0u8; 0x40_0000];
        let func = (0x80248964u32 - 0x80245000) as usize;
        let words = [
            0x3C05_0010u32,
            0x34A5_0000,
            0x3C06_0010,
            0x34C6_0100,
            0x0C09_E1D0,
            0x2404_0002,
            0x03E0_0008,
            0,
        ];
        for (i, w) in words.iter().enumerate() {
            rom[func + i * 4..func + i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        rom[0x2A622C..0x2A6230].copy_from_slice(&0x0020_0000u32.to_be_bytes());
        rom[0x2A6230..0x2A6234].copy_from_slice(&0x0020_0040u32.to_be_bytes());
        let info = find_segment_02(&rom, RomRegion::NorthAmerica).unwrap();
        assert_eq!((info.rom_start, info.rom_end), (0x100000, 0x100100));
        let b = SegmentBanks::for_rom_bytes(&rom, RomRegion::NorthAmerica).unwrap();
        assert_eq!(b.resolve(0x0200_0010, None).unwrap(), 0x100010);
        assert_eq!(b.resolve(0x1500_0004, None).unwrap(), 0x200004);
        assert_eq!(b.with_rom(&rom).data(0x15, None).unwrap().len(), 0x40);
    }
}
