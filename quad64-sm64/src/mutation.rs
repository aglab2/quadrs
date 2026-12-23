use crate::level::{Area, Level, MacroObject, Object3D, ObjectData, ObjectFlags, SpecialObject};
use crate::rom::{RomFormat, normalize_to_big_endian};
use crate::warps::{AreaWarps, InstantWarp, PaintingWarp, Warp};
use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};
use std::io::{Seek, SeekFrom, Write};
use std::ops::Range;

const MACRO_ROTATION_UNIT: f32 = 2.8125;
const SPECIAL_ROTATION_UNIT: f32 = 1.40625;
const ACT_BITS: u8 = 0x3F;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomPatch {
    pub address: u32,
    pub bytes: Vec<u8>,
}

impl RomPatch {
    pub fn range(&self) -> Range<usize> {
        let start = self.address as usize;
        start..start + self.bytes.len()
    }

    pub fn apply(&self, rom: &mut [u8]) -> Result<()> {
        let range = self.range();
        let len = self.bytes.len();
        rom.get_mut(range.clone())
            .ok_or(Quad64CoreError::OutOfBounds {
                offset: range.start,
                len,
            })?
            .copy_from_slice(&self.bytes);
        Ok(())
    }
}

pub trait RomWrite {
    fn rom_address(&self) -> Option<u32>;

    fn patch_verbatim(&self) -> Option<RomPatch>;

    fn patch(&self, _rom: &[u8]) -> Option<RomPatch> {
        self.patch_verbatim()
    }

    fn write_rom(&self, rom: &mut [u8]) -> Result<bool> {
        match self.patch(rom) {
            Some(p) => p.apply(rom).map(|_| true),
            None => Ok(false),
        }
    }
}

fn at(address: Option<u32>, offset: u32, bytes: Vec<u8>) -> Option<RomPatch> {
    address.map(|a| RomPatch {
        address: a.wrapping_add(offset),
        bytes,
    })
}

fn rom_be16(rom: &[u8], at: usize) -> Option<u16> {
    rom.get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn put16(out: &mut Vec<u8>, v: i16) {
    out.extend_from_slice(&v.to_be_bytes());
}

pub fn encode_macro_rotation(y_rot: i16) -> u16 {
    ((y_rot as f32 / MACRO_ROTATION_UNIT) as i32 as u16) & 0x7F
}

pub fn decode_macro_rotation(raw: u16) -> i16 {
    ((raw >> 9) as f64 * MACRO_ROTATION_UNIT as f64) as i16
}

pub fn encode_special_rotation(y_rot: i16) -> i16 {
    (y_rot as f32 / SPECIAL_ROTATION_UNIT) as i32 as i16
}

pub fn decode_special_rotation(raw: u16) -> i16 {
    (raw as f64 * SPECIAL_ROTATION_UNIT as f64) as i32 as i16
}

impl ObjectData {
    pub fn set_all_acts(&mut self, all_acts: bool) {
        self.all_acts = all_acts;
        if all_acts {
            self.acts = [true, true, true, true, true, false];
        }
    }
}

impl Object3D {
    fn encode(&self, act_byte: u8) -> Vec<u8> {
        let d = &self.data;
        let wide = self.has_wide_model();
        let mut out = vec![act_byte, if wide { 0 } else { d.model_id as u8 }];
        d.position
            .iter()
            .chain(&d.rotation)
            .for_each(|v| put16(&mut out, *v));
        out.extend_from_slice(&d.behavior_params);
        out.extend_from_slice(&d.behavior.to_be_bytes());
        if wide {
            out.extend_from_slice(&(d.model_id as u32).to_be_bytes());
        }
        out
    }

    pub fn write_to(&self, rom: &mut [u8]) -> Result<bool> {
        self.write_rom(rom)
    }
}

impl RomWrite for Object3D {
    fn rom_address(&self) -> Option<u32> {
        self.address
    }

    fn patch_verbatim(&self) -> Option<RomPatch> {
        at(self.address, 2, self.encode(self.data.act_mask()))
    }

    fn patch(&self, rom: &[u8]) -> Option<RomPatch> {
        let a = self.address?;
        let high = rom.get(a as usize + 2).map_or(0, |b| b & !ACT_BITS);
        at(Some(a), 2, self.encode(high | self.data.act_mask()))
    }
}

impl MacroObject {
    fn encode(&self, rotation: u16) -> Vec<u8> {
        let d = &self.data;
        let first = (rotation << 9) | (self.preset_id & 0x1FF);
        let mut out = first.to_be_bytes().to_vec();
        d.position.iter().for_each(|v| put16(&mut out, *v));
        out.extend_from_slice(&d.behavior_params[..2]);
        out
    }

    pub fn write_to(&self, rom: &mut [u8]) -> Result<bool> {
        self.write_rom(rom)
    }
}

impl RomWrite for MacroObject {
    fn rom_address(&self) -> Option<u32> {
        self.address
    }

    fn patch_verbatim(&self) -> Option<RomPatch> {
        at(
            self.address,
            0,
            self.encode(encode_macro_rotation(self.data.rotation[1])),
        )
    }

    fn patch(&self, rom: &[u8]) -> Option<RomPatch> {
        let a = self.address?;
        let rotation = match rom_be16(rom, a as usize) {
            Some(raw) if decode_macro_rotation(raw) == self.data.rotation[1] => raw >> 9,
            _ => encode_macro_rotation(self.data.rotation[1]),
        };
        at(Some(a), 0, self.encode(rotation))
    }
}

impl SpecialObject {
    fn encode(&self, rotation: i16) -> Vec<u8> {
        let d = &self.data;
        let hidden = self.hidden_flags();
        let mut out = self.preset_id.to_be_bytes().to_vec();
        d.position.iter().for_each(|v| put16(&mut out, *v));
        if !hidden.contains(ObjectFlags::ROTATION_Y) {
            put16(&mut out, rotation);
            if !hidden.contains(ObjectFlags::BPARAM_1) {
                out.extend_from_slice(&d.behavior_params[..2]);
            }
        }
        out
    }

    pub fn write_to(&self, rom: &mut [u8]) -> Result<bool> {
        self.write_rom(rom)
    }
}

impl RomWrite for SpecialObject {
    fn rom_address(&self) -> Option<u32> {
        self.address
    }

    fn patch_verbatim(&self) -> Option<RomPatch> {
        at(
            self.address,
            0,
            self.encode(encode_special_rotation(self.data.rotation[1])),
        )
    }

    fn patch(&self, rom: &[u8]) -> Option<RomPatch> {
        let a = self.address?;
        let rotation = match rom_be16(rom, a as usize + 8) {
            Some(raw) if decode_special_rotation(raw) == self.data.rotation[1] => raw as i16,
            _ => encode_special_rotation(self.data.rotation[1]),
        };
        at(Some(a), 0, self.encode(rotation))
    }
}

macro_rules! warp_write {
    ($ty:ty, $len:expr) => {
        impl RomWrite for $ty {
            fn rom_address(&self) -> Option<u32> {
                self.rom_address
            }

            fn patch_verbatim(&self) -> Option<RomPatch> {
                let mut cmd = [0u8; $len];
                self.encode_into(&mut cmd);
                at(self.rom_address, 2, cmd[2..].to_vec())
            }
        }
    };
}

warp_write!(Warp, 6);
warp_write!(PaintingWarp, 6);

impl RomWrite for InstantWarp {
    fn rom_address(&self) -> Option<u32> {
        self.rom_address
    }

    fn patch_verbatim(&self) -> Option<RomPatch> {
        let mut cmd = vec![0u8; self.encoded_len()];
        self.encode_into(&mut cmd);
        at(self.rom_address, 2, cmd.split_off(2))
    }
}

impl Area {
    pub fn write_objects_to(&self, rom: &mut [u8]) -> Result<()> {
        self.objects
            .iter()
            .try_for_each(|o| o.write_rom(rom).map(drop))?;
        self.macro_objects
            .iter()
            .try_for_each(|o| o.write_rom(rom).map(drop))?;
        self.special_objects
            .iter()
            .try_for_each(|o| o.write_rom(rom).map(drop))
    }
}

impl Level {
    pub fn write_objects_to(&self, rom: &mut [u8]) -> Result<()> {
        self.areas.iter().try_for_each(|a| a.write_objects_to(rom))
    }
}

impl AreaWarps {
    pub fn patches(&self) -> Vec<RomPatch> {
        self.warps
            .iter()
            .filter_map(RomWrite::patch_verbatim)
            .chain(
                self.painting_warps
                    .iter()
                    .filter_map(RomWrite::patch_verbatim),
            )
            .chain(
                self.instant_warps
                    .iter()
                    .filter_map(RomWrite::patch_verbatim),
            )
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomBuffer {
    data: Vec<u8>,
    dirty: Vec<Range<usize>>,
}

impl RomBuffer {
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            dirty: Vec::new(),
        }
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn into_inner(self) -> Vec<u8> {
        self.data
    }

    pub fn apply(&mut self, patch: &RomPatch) -> Result<()> {
        patch.apply(&mut self.data)?;
        self.mark_dirty(patch.range());
        Ok(())
    }

    fn mark_dirty(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let first = self.dirty.partition_point(|r| r.end < range.start);
        let last = self.dirty.partition_point(|r| r.start <= range.end);
        let merged = self.dirty[first..last]
            .iter()
            .fold(range, |m, r| m.start.min(r.start)..m.end.max(r.end));
        self.dirty.splice(first..last, [merged]);
    }

    pub fn write(&mut self, item: &impl RomWrite) -> Result<bool> {
        match item.patch(&self.data) {
            Some(p) => self.apply(&p).map(|_| true),
            None => Ok(false),
        }
    }

    pub fn write_verbatim(&mut self, item: &impl RomWrite) -> Result<bool> {
        match item.patch_verbatim() {
            Some(p) => self.apply(&p).map(|_| true),
            None => Ok(false),
        }
    }

    pub fn is_dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    pub fn dirty_ranges(&self) -> &[Range<usize>] {
        &self.dirty
    }

    pub fn clear_write_mask(&mut self) {
        self.dirty.clear();
    }

    pub fn encoded(&self, format: RomFormat) -> Vec<u8> {
        let mut out = self.data.clone();
        normalize_to_big_endian(&mut out, format);
        out
    }

    pub fn write_dirty_to<W: Write + Seek>(
        &mut self,
        out: &mut W,
        format: RomFormat,
    ) -> Result<()> {
        let swizzle = match format {
            RomFormat::Z64 => 0,
            RomFormat::V64 => 1,
            RomFormat::N64 => 3,
        };
        for range in &self.dirty {
            for i in range.clone() {
                out.seek(SeekFrom::Start((i ^ swizzle) as u64))?;
                out.write_all(&[self.data[i]])?;
            }
        }
        self.clear_write_mask();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn data(model_id: u16, position: [i16; 3], rotation: [i16; 3], bp: [u8; 4]) -> ObjectData {
        ObjectData {
            model_id,
            behavior: 0x1300_4868,
            behavior_params: bp,
            position,
            rotation,
            ..ObjectData::default()
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn regular_object_patch_matches_cmd24_layout() {
        let mut d = data(0x36, [1456, 768, 446], [0, 326, -1], [0, 3, 0, 0]);
        d.set_act_mask(0x1F);
        let o = Object3D {
            address: Some(0x10),
            length: 0x18,
            data: d,
        };
        let mut rom = vec![0xEEu8; 0x30];
        rom[0x12] = 0xDF;
        assert!(o.write_to(&mut rom).unwrap());
        assert_eq!(
            rom[0x10..0x28],
            hex("EEEE DF36 05B0 0300 01BE 0000 0146 FFFF 00030000 13004868")[..]
        );
        assert_eq!(
            o.patch_verbatim().unwrap().bytes[0],
            0x1F,
            "verbatim drops act bits 6-7 like the original"
        );
        assert_eq!(rom[0x28..], [0xEE; 8]);
    }

    #[test]
    fn read_only_objects_and_warps_never_write() {
        let mut rom = vec![0u8; 64];
        let o = Object3D {
            address: None,
            length: 0x18,
            data: data(1, [1, 2, 3], [4, 5, 6], [7; 4]),
        };
        let w = InstantWarp {
            trigger_id: 1,
            to_area: 2,
            teleport: [3, 4, 5],
            wide: false,
            rom_address: None,
        };
        assert!(!o.write_to(&mut rom).unwrap());
        assert!(!w.write_rom(&mut rom).unwrap());
        assert_eq!(rom, vec![0u8; 64]);
    }

    #[test]
    fn out_of_bounds_is_an_error() {
        let o = MacroObject {
            address: Some(60),
            preset_id: 0x20,
            data: data(1, [1, 2, 3], [0, 0, 0], [0; 4]),
        };
        assert!(o.write_to(&mut [0u8; 64]).is_err());
    }

    #[test]
    fn macro_rotation_and_preset_packing() {
        let mut o = MacroObject {
            address: Some(0),
            preset_id: 0x120,
            data: data(0x33, [1, 2, -3], [0, 45, 0], [0x44, 0x05, 0xAA, 0xBB]),
        };
        assert_eq!(
            o.patch_verbatim().unwrap().bytes,
            hex("2120 0001 0002 FFFD 4405")
        );
        o.data.rotation[1] = -5;
        assert_eq!(o.patch_verbatim().unwrap().bytes[..2], hex("FF20")[..]);
        o.data.rotation[1] = 360;
        assert_eq!(o.patch_verbatim().unwrap().bytes[..2], hex("0120")[..]);
    }

    #[test]
    fn unmodified_lossy_rotations_are_preserved() {
        let mut rom = hex("0320 0001 0002 0003 4405");
        let m = MacroObject {
            address: Some(0),
            preset_id: 0x120,
            data: data(
                0,
                [1, 2, 3],
                [0, decode_macro_rotation(0x0320), 0],
                [0x44, 0x05, 0, 0],
            ),
        };
        assert_eq!(m.data.rotation[1], 2);
        assert_eq!(m.patch_verbatim().unwrap().bytes[..2], hex("0120")[..]);
        let before = rom.clone();
        m.write_to(&mut rom).unwrap();
        assert_eq!(rom, before);

        let mut rom = hex("0065 FFFF 0002 0003 0001 1122");
        let s = SpecialObject {
            address: Some(0),
            preset_id: 0x65,
            length: 10,
            data: data(
                0,
                [-1, 2, 3],
                [0, decode_special_rotation(1), 0],
                [0x11, 0x22, 0, 0],
            ),
        };
        assert_eq!(s.data.rotation[1], 1);
        assert_eq!(
            s.patch_verbatim().unwrap().bytes,
            hex("0065 FFFF 0002 0003 0000")
        );
        let before = rom.clone();
        s.write_to(&mut rom).unwrap();
        assert_eq!(rom, before);
    }

    #[test]
    fn special_object_write_length_follows_hidden_flags() {
        let mk = |preset_id: u16, length: u8| SpecialObject {
            address: Some(0),
            preset_id,
            length,
            data: data(0, [1, 2, 3], [0, 90, 0], [0xAA, 0xBB, 0, 0]),
        };
        assert_eq!(
            mk(0x79, 8).patch_verbatim().unwrap().bytes,
            hex("0079 0001 0002 0003")
        );
        assert_eq!(
            mk(0x65, 10).patch_verbatim().unwrap().bytes,
            hex("0065 0001 0002 0003 0040")
        );
        assert_eq!(
            mk(0x64, 12).patch_verbatim().unwrap().bytes,
            hex("0064 0001 0002 0003 0040 AABB")
        );
    }

    #[test]
    fn warps_patch_only_their_fields() {
        let w = PaintingWarp {
            from_id: 1,
            to_level: 2,
            to_area: 3,
            to_warp_id: 4,
            rom_address: Some(4),
        };
        let mut rom = vec![0xEEu8; 12];
        assert!(w.write_rom(&mut rom).unwrap());
        assert_eq!(rom, hex("EEEEEEEE EEEE 01020304 EEEE"));
        let i = InstantWarp {
            trigger_id: 0x10,
            to_area: 2,
            teleport: [-1, 0x100, 3],
            wide: false,
            rom_address: Some(0),
        };
        assert_eq!(
            i.patch_verbatim().unwrap(),
            RomPatch {
                address: 2,
                bytes: hex("1002 FFFF 0100 0003")
            }
        );
    }

    #[test]
    fn set_all_acts_mirrors_original_ui() {
        let mut d = ObjectData::default();
        d.set_all_acts(true);
        assert_eq!(d.act_mask(), 0x1F);
        d.set_all_acts(false);
        assert!(!d.all_acts);
        assert_eq!(d.act_mask(), 0x1F);
    }

    #[test]
    fn rom_buffer_tracks_dirty_bytes_and_saves_in_file_endianness() {
        let mut buf = RomBuffer::new((0u8..16).collect());
        let w = Warp {
            from_id: 0xA0,
            to_level: 0xA1,
            to_area: 0xA2,
            to_warp_id: 0xA3,
            rom_address: Some(4),
        };
        assert!(!buf.is_dirty());
        assert!(buf.write(&w).unwrap());
        assert_eq!(buf.dirty_ranges(), std::slice::from_ref(&(6..10)));

        let mut original = (0u8..16).collect::<Vec<_>>();
        normalize_to_big_endian(&mut original, RomFormat::V64);
        let mut file = Cursor::new(original);
        buf.write_dirty_to(&mut file, RomFormat::V64).unwrap();
        assert!(!buf.is_dirty());
        let mut back = file.into_inner();
        normalize_to_big_endian(&mut back, RomFormat::V64);
        assert_eq!(back, buf.data());
        assert_eq!(buf.encoded(RomFormat::Z64), buf.data());
    }

    #[test]
    fn dirty_ranges_match_a_per_byte_mask() {
        const SIZE: usize = 64;
        let mut seed = 1u32;
        let mut next = |limit: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % limit
        };
        for _ in 0..200 {
            let mut buf = RomBuffer::new(vec![0; SIZE]);
            let mut mask = [false; SIZE];
            for _ in 0..12 {
                let len = next(6);
                let start = next(SIZE - len + 1);
                buf.apply(&RomPatch {
                    address: start as u32,
                    bytes: vec![1; len],
                })
                .unwrap();
                mask[start..start + len].fill(true);
                let expected: Vec<_> = mask
                    .chunk_by(|a, b| a == b)
                    .scan(0, |at, run| {
                        let start = *at;
                        *at += run.len();
                        Some((run[0], start..*at))
                    })
                    .filter_map(|(dirty, range)| dirty.then_some(range))
                    .collect();
                assert_eq!(buf.dirty_ranges(), expected);
                assert_eq!(buf.is_dirty(), mask.contains(&true));
            }
        }
    }
}
