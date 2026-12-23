use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Quad64CoreError {
    #[error("The file could not be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("The ROM or data file contains something Quad64 cannot read: {0}")]
    InvalidData(String),
    #[error("This is not supported: {0}")]
    UnsupportedFormat(String),
    #[error(
        "The ROM is damaged or incomplete: {len} bytes at 0x{offset:X} are outside of the available data"
    )]
    OutOfBounds { offset: usize, len: usize },
    #[error("The ROM refers to segment 0x{segment:02X}, which the level does not load")]
    UnmappedSegment { segment: u8 },
    #[error("Segment 0x{segment:02X} is MIO0-compressed and cannot be edited")]
    CompressedSegment { segment: u8 },
    #[error("The JSON file is not valid: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Quad64CoreError>;

pub struct FileBuffer {
    data: Vec<u8>,
    position: usize,
}

impl FileBuffer {
    pub fn new(data: Vec<u8>) -> Self {
        Self { data, position: 0 }
    }

    pub fn from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let data = fs::read(path)?;
        Ok(Self::new(data))
    }

    pub fn from_reader<R: Read>(mut reader: R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        Ok(Self::new(data))
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.position)
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn seek(&mut self, offset: usize) -> Result<()> {
        if offset > self.data.len() {
            return Err(Quad64CoreError::OutOfBounds {
                offset,
                len: self.data.len(),
            });
        }
        self.position = offset;
        Ok(())
    }

    pub fn read(&mut self, len: usize) -> Result<Vec<u8>> {
        if self.position + len > self.data.len() {
            return Err(Quad64CoreError::OutOfBounds {
                offset: self.position,
                len,
            });
        }

        let chunk = self.data[self.position..self.position + len].to_vec();
        self.position += len;
        Ok(chunk)
    }

    pub fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        self.read(len)
    }

    pub fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_exact(1)?[0])
    }

    pub fn read_u16_le(&mut self) -> Result<u16> {
        let bytes = self.read_exact(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub fn read_u16_be(&mut self) -> Result<u16> {
        let bytes = self.read_exact(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub fn read_u32_le(&mut self) -> Result<u32> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub fn read_u32_be(&mut self) -> Result<u32> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub fn read_u64_le(&mut self) -> Result<u64> {
        let bytes = self.read_exact(8)?;
        Ok(u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    pub fn read_u64_be(&mut self) -> Result<u64> {
        let bytes = self.read_exact(8)?;
        Ok(u64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let end = self.position + bytes.len();
        if end > self.data.len() {
            self.data.resize(end, 0);
        }

        self.data[self.position..end].copy_from_slice(bytes);
        self.position = end;
        Ok(())
    }

    pub fn write_u8(&mut self, value: u8) -> Result<()> {
        self.write(&[value])
    }

    pub fn write_u16_le(&mut self, value: u16) -> Result<()> {
        self.write(&value.to_le_bytes())
    }

    pub fn write_u16_be(&mut self, value: u16) -> Result<()> {
        self.write(&value.to_be_bytes())
    }

    pub fn write_u32_le(&mut self, value: u32) -> Result<()> {
        self.write(&value.to_le_bytes())
    }

    pub fn write_u32_be(&mut self, value: u32) -> Result<()> {
        self.write(&value.to_be_bytes())
    }

    pub fn write_u64_le(&mut self, value: u64) -> Result<()> {
        self.write(&value.to_le_bytes())
    }

    pub fn write_u64_be(&mut self, value: u64) -> Result<()> {
        self.write(&value.to_be_bytes())
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.data
    }
}

pub fn u8_to_be(value: u8) -> u8 {
    value
}

pub fn u8_from_be(value: u8) -> u8 {
    value
}

pub fn u8_to_le(value: u8) -> u8 {
    value
}

pub fn u8_from_le(value: u8) -> u8 {
    value
}

pub fn u16_to_be(value: u16) -> [u8; 2] {
    value.to_be_bytes()
}

pub fn u16_from_be(bytes: [u8; 2]) -> u16 {
    u16::from_be_bytes(bytes)
}

pub fn u16_to_le(value: u16) -> [u8; 2] {
    value.to_le_bytes()
}

pub fn u16_from_le(bytes: [u8; 2]) -> u16 {
    u16::from_le_bytes(bytes)
}

pub fn u32_to_be(value: u32) -> [u8; 4] {
    value.to_be_bytes()
}

pub fn u32_from_be(bytes: [u8; 4]) -> u32 {
    u32::from_be_bytes(bytes)
}

pub fn u32_to_le(value: u32) -> [u8; 4] {
    value.to_le_bytes()
}

pub fn u32_from_le(bytes: [u8; 4]) -> u32 {
    u32::from_le_bytes(bytes)
}

pub fn u64_to_be(value: u64) -> [u8; 8] {
    value.to_be_bytes()
}

pub fn u64_from_be(bytes: [u8; 8]) -> u64 {
    u64::from_be_bytes(bytes)
}

pub fn u64_to_le(value: u64) -> [u8; 8] {
    value.to_le_bytes()
}

pub fn u64_from_le(bytes: [u8; 8]) -> u64 {
    u64::from_le_bytes(bytes)
}

pub fn apply_write_mask(buffer: &mut [u8], offset: usize, mask: u32, value: u32) -> Result<()> {
    if offset + 4 > buffer.len() {
        return Err(Quad64CoreError::OutOfBounds {
            offset,
            len: buffer.len(),
        });
    }

    let word = u32::from_le_bytes([
        buffer[offset],
        buffer[offset + 1],
        buffer[offset + 2],
        buffer[offset + 3],
    ]);
    let patched = (word & !mask) | (value & mask);
    buffer[offset..offset + 4].copy_from_slice(&patched.to_le_bytes());
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct JsonExample {
    pub name: String,
    pub version: u32,
}

pub fn to_json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string_pretty(value).map_err(Quad64CoreError::from)
}

pub fn from_json<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(Quad64CoreError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_buffer_reads_and_writes() {
        let mut buffer = FileBuffer::new(vec![0x10, 0x20, 0x30, 0x40]);

        assert_eq!(buffer.read_u16_be().unwrap(), 0x1020);
        assert_eq!(buffer.position(), 2);

        buffer.seek(0).unwrap();
        buffer.write_u32_le(0x11223344).unwrap();
        assert_eq!(buffer.as_slice()[0..4], [0x44, 0x33, 0x22, 0x11]);
    }

    #[test]
    fn endian_helpers_round_trip() {
        let bytes = u16_to_be(0x1234);
        assert_eq!(bytes, [0x12, 0x34]);
        assert_eq!(u16_from_be(bytes), 0x1234);

        let le = u32_to_le(0x10203040);
        assert_eq!(u32_from_le(le), 0x10203040);
        assert_eq!(
            u64_from_be(u64_to_be(0x0102030405060708)),
            0x0102030405060708
        );
    }

    #[test]
    fn apply_write_mask_preserves_unmasked_bits() {
        let mut buffer = vec![0xFF, 0xFF, 0x00, 0x00];
        apply_write_mask(&mut buffer, 0, 0xFFFF0000, 0x12345678).unwrap();

        let word = u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]);
        assert_eq!(word, 0x1234FFFF);
    }

    #[test]
    fn json_round_trip_works() {
        let value = JsonExample {
            name: "quad64".to_string(),
            version: 1,
        };

        let text = to_json(&value).unwrap();
        let round_trip: JsonExample = from_json(&text).unwrap();
        assert_eq!(round_trip, value);
    }
}
