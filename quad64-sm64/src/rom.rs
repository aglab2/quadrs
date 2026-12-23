use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

const ROM_HEADER_SIZE: usize = 0x40;
const VANILLA_ROM_SIZE: usize = 8 * 1024 * 1024;
const COUNTRY_CODE_OFFSET: usize = 0x3E;
const VERSION_OFFSET: usize = 0x3F;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RomFormat {
    Z64,
    V64,
    N64,
}

impl RomFormat {
    pub fn endian_label(&self) -> &'static str {
        match self {
            Self::Z64 => "Big Endian",
            Self::V64 => "Middle Endian",
            Self::N64 => "Little Endian",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RomRegion {
    NorthAmerica,
    Europe,
    Japan,
    JapanShindou,
    IQue,
}

impl RomRegion {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NorthAmerica => "NA",
            Self::Europe => "EU",
            Self::Japan => "JP",
            Self::JapanShindou => "JS",
            Self::IQue => "IQue",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::NorthAmerica => "North America",
            Self::Europe => "Europe",
            Self::Japan => "Japan",
            Self::JapanShindou => "Japan (Shindou edition)",
            Self::IQue => "Chinese (IQue Player)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RomKind {
    Vanilla,
    Extended,
    Decomp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomDescriptor {
    pub format: RomFormat,
    pub region: RomRegion,
    pub kind: RomKind,
    pub data: Vec<u8>,
}

impl RomDescriptor {
    pub fn from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let data = fs::read(path)?;
        Self::from_bytes(data)
    }

    pub fn from_bytes(mut data: Vec<u8>) -> Result<Self> {
        if data.len() < ROM_HEADER_SIZE {
            return Err(Quad64CoreError::InvalidData(format!(
                "ROM too small: {} bytes; minimum {} bytes required",
                data.len(),
                ROM_HEADER_SIZE,
            )));
        }

        let format = detect_format(&data)?;
        normalize_to_big_endian(&mut data, format);
        let region = detect_region(&data)?;
        let kind = detect_kind(&data);

        Ok(Self {
            format,
            region,
            kind,
            data,
        })
    }
}

pub fn detect_format(data: &[u8]) -> Result<RomFormat> {
    if data.len() < 2 {
        return Err(Quad64CoreError::UnsupportedFormat(format!(
            "ROM too small to detect format: {} bytes",
            data.len()
        )));
    }

    match (data[0], data[1]) {
        (0x80, 0x37) => Ok(RomFormat::Z64),
        (0x37, 0x80) => Ok(RomFormat::V64),
        (0x40, 0x12) => Ok(RomFormat::N64),
        (first, second) => Err(Quad64CoreError::UnsupportedFormat(format!(
            "unrecognized ROM magic bytes: 0x{first:02X} 0x{second:02X}"
        ))),
    }
}

pub fn normalize_to_big_endian(data: &mut [u8], format: RomFormat) {
    match format {
        RomFormat::Z64 => {}
        RomFormat::V64 => {
            for chunk in data.as_chunks_mut::<2>().0 {
                chunk.swap(0, 1);
            }
        }
        RomFormat::N64 => {
            for chunk in data.as_chunks_mut::<4>().0 {
                chunk.reverse();
            }
        }
    }
}

pub fn detect_region(data: &[u8]) -> Result<RomRegion> {
    if data.len() < ROM_HEADER_SIZE {
        return Err(Quad64CoreError::InvalidData(format!(
            "ROM too small to inspect region: {} bytes",
            data.len()
        )));
    }

    let country = data[COUNTRY_CODE_OFFSET];
    let version = data[VERSION_OFFSET];

    match country {
        0x45 => Ok(RomRegion::NorthAmerica),
        0x50 => Ok(RomRegion::Europe),
        0x4A if version < 3 => Ok(RomRegion::Japan),
        0x4A => Ok(RomRegion::JapanShindou),
        0x00 => Ok(RomRegion::IQue),
        other => Err(Quad64CoreError::UnsupportedFormat(format!(
            "unsupported ROM region code: 0x{other:02X}"
        ))),
    }
}

pub fn detect_kind(data: &[u8]) -> RomKind {
    if data.len() <= VANILLA_ROM_SIZE {
        RomKind::Vanilla
    } else {
        RomKind::Extended
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn z64_fixture(country: u8, version: u8, size: usize) -> Vec<u8> {
        let mut data = vec![0; size];
        data[0] = 0x80;
        data[1] = 0x37;
        data[COUNTRY_CODE_OFFSET] = country;
        data[VERSION_OFFSET] = version;
        data
    }

    fn v64_fixture(country: u8, version: u8, size: usize) -> Vec<u8> {
        let mut data = z64_fixture(country, version, size);
        for chunk in data.as_chunks_mut::<2>().0 {
            chunk.swap(0, 1);
        }
        data
    }

    fn n64_fixture(country: u8, version: u8, size: usize) -> Vec<u8> {
        let mut data = vec![0; size];
        data[0] = 0x40;
        data[1] = 0x12;
        data[2] = 0x37;
        data[3] = 0x80;
        data[COUNTRY_CODE_OFFSET - 1] = country;
        data[COUNTRY_CODE_OFFSET - 2] = version;
        data
    }

    #[test]
    fn detect_format_for_all_rom_encodings() {
        let z64 = z64_fixture(0x45, 0, 0x40);
        let v64 = v64_fixture(0x45, 0, 0x40);
        let n64 = n64_fixture(0x45, 0, 0x40);

        assert_eq!(detect_format(&z64).unwrap(), RomFormat::Z64);
        assert_eq!(detect_format(&v64).unwrap(), RomFormat::V64);
        assert_eq!(detect_format(&n64).unwrap(), RomFormat::N64);
    }

    #[test]
    fn normalize_to_big_endian_reorders_v64_and_n64_payloads() {
        let mut v64 = v64_fixture(0x50, 0, 64);
        normalize_to_big_endian(&mut v64, RomFormat::V64);
        assert_eq!(v64[0], 0x80);
        assert_eq!(v64[1], 0x37);
        assert_eq!(v64[COUNTRY_CODE_OFFSET], 0x50);
        assert_eq!(v64[VERSION_OFFSET], 0x00);

        let mut n64 = n64_fixture(0x4A, 1, 64);
        normalize_to_big_endian(&mut n64, RomFormat::N64);
        assert_eq!(n64[0], 0x80);
        assert_eq!(n64[1], 0x37);
        assert_eq!(n64[COUNTRY_CODE_OFFSET], 0x4A);
        assert_eq!(n64[VERSION_OFFSET], 0x01);
    }

    #[test]
    fn detect_regions_for_na_eu_jp_js_ique() {
        let na = z64_fixture(0x45, 0, 0x40);
        let eu = z64_fixture(0x50, 0, 0x40);
        let jp = z64_fixture(0x4A, 0, 0x40);
        let js = z64_fixture(0x4A, 3, 0x40);
        let ique = z64_fixture(0x00, 0, 0x40);

        assert_eq!(detect_region(&na).unwrap(), RomRegion::NorthAmerica);
        assert_eq!(detect_region(&eu).unwrap(), RomRegion::Europe);
        assert_eq!(detect_region(&jp).unwrap(), RomRegion::Japan);
        assert_eq!(detect_region(&js).unwrap(), RomRegion::JapanShindou);
        assert_eq!(detect_region(&ique).unwrap(), RomRegion::IQue);
    }

    #[test]
    fn detect_kind_for_vanilla_and_extended_roms() {
        assert_eq!(detect_kind(&vec![0; VANILLA_ROM_SIZE]), RomKind::Vanilla);
        assert_eq!(
            detect_kind(&vec![0; VANILLA_ROM_SIZE + 1]),
            RomKind::Extended
        );
    }

    #[test]
    fn rom_descriptor_from_bytes_normalizes_and_identifies_metadata() {
        let fixture = v64_fixture(0x50, 0, VANILLA_ROM_SIZE + 1024);
        let descriptor = RomDescriptor::from_bytes(fixture).unwrap();

        assert_eq!(descriptor.format, RomFormat::V64);
        assert_eq!(descriptor.region, RomRegion::Europe);
        assert_eq!(descriptor.kind, RomKind::Extended);
        assert_eq!(descriptor.data[0], 0x80);
        assert_eq!(descriptor.data[1], 0x37);
        assert_eq!(descriptor.data[COUNTRY_CODE_OFFSET], 0x50);
    }

    #[test]
    fn rejects_invalid_small_roms() {
        let err = RomDescriptor::from_bytes(vec![0; 0x20]).unwrap_err();
        assert!(matches!(err, Quad64CoreError::InvalidData(_)));
    }
}
