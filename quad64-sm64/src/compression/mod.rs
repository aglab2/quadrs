pub mod deflate;
pub mod lz4t;
pub mod mio0;
mod output;
pub mod rnc;
pub mod yay0;

use deflate::Deflate;
use lz4t::Lz4t;
use mio0::Mio0;
use quad64_core::{Quad64CoreError, Result};
use rnc::{Rnc1, Rnc2};
use std::fmt::Debug;
use std::ops::Range;
use yay0::Yay0;

pub const MAX_DECODED_SIZE: usize = 64 * 1024 * 1024;

pub trait Compressor: Debug + Sync {
    fn name(&self) -> &'static str;

    fn detect(&self, data: &[u8]) -> bool;

    fn decode(&self, block: &[u8]) -> Result<Vec<u8>>;

    /// Offset of the payload inside `block` when it is stored as is and can be edited in place.
    fn stored_payload(&self, _block: &[u8]) -> Option<u32> {
        None
    }

    fn stored_data(&self, _block: &[u8]) -> Option<Range<usize>> {
        None
    }
}

pub static COMPRESSORS: &[&dyn Compressor] = &[&Mio0, &Lz4t, &Yay0, &Deflate, &Rnc1, &Rnc2];

pub fn find_compressor(data: &[u8]) -> Option<&'static dyn Compressor> {
    COMPRESSORS.iter().copied().find(|c| c.detect(data))
}

pub fn compressor_names() -> String {
    let names: Vec<_> = COMPRESSORS.iter().map(|c| c.name()).collect();
    names.join(", ")
}

pub(crate) fn header_words<const N: usize>(block: &[u8], format: &str) -> Result<[usize; N]> {
    let words = block.as_chunks::<4>().0;
    let words = words.get(1..=N).ok_or_else(|| {
        Quad64CoreError::InvalidData(format!("{format} header too small: {} bytes", block.len()))
    })?;
    Ok(std::array::from_fn(|i| {
        u32::from_be_bytes(words[i]) as usize
    }))
}

pub(crate) fn check_decoded_size(size: usize, format: &str) -> Result<()> {
    if size > MAX_DECODED_SIZE {
        return Err(Quad64CoreError::InvalidData(format!(
            "{format} block claims to unpack to {size} bytes"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_magic_selects_its_own_compressor() {
        for (magic, name) in [
            (b"MIO0", "MIO0"),
            (b"LZ4T", "LZ4T"),
            (b"LZ3U", "LZ4T"),
            (b"Yay0", "Yay0"),
            (b"LDFT", "DEFLATE"),
            (b"RNC\x01", "RNC1"),
            (b"RNC\x02", "RNC2"),
        ] {
            assert_eq!(find_compressor(magic).unwrap().name(), name);
            let matches = COMPRESSORS.iter().filter(|c| c.detect(magic)).count();
            assert_eq!(matches, 1, "{name}");
        }
        for other in [&b"RNC\x03"[..], b"RNC", b"MIO", b"", &[0; 16]] {
            assert!(find_compressor(other).is_none());
        }
    }

    #[test]
    fn truncated_blocks_are_errors() {
        for (compressor, magic) in COMPRESSORS
            .iter()
            .zip([b"MIO0", b"LZ4T", b"Yay0", b"LDFT", b"RNC\x01", b"RNC\x02"])
        {
            let mut block = magic.to_vec();
            block.extend(16u32.to_be_bytes());
            block.extend([0, 0, 0, 0x10, 0, 0, 0, 0x10]);
            for len in 0..=block.len() {
                assert!(compressor.decode(&block[..len]).is_err(), "{len}");
            }
        }
    }
}
