use crate::compression::{Compressor, check_decoded_size, header_words};
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use quad64_core::{Quad64CoreError, Result};

const HEADER_SIZE: usize = 0x10;

#[derive(Debug, Clone, Copy)]
pub struct Deflate;

impl Compressor for Deflate {
    fn name(&self) -> &'static str {
        "DEFLATE"
    }

    fn detect(&self, data: &[u8]) -> bool {
        data.starts_with(b"LDFT")
    }

    fn decode(&self, block: &[u8]) -> Result<Vec<u8>> {
        decode_deflate(block)
    }
}

pub fn decode_deflate(data: &[u8]) -> Result<Vec<u8>> {
    if !Deflate.detect(data) {
        return Err(Quad64CoreError::InvalidData(
            "not a valid DEFLATE header".into(),
        ));
    }
    let [dest_size, packed_size] = header_words(data, "DEFLATE")?;
    check_decoded_size(dest_size, "DEFLATE")?;
    let packed = data
        .get(HEADER_SIZE..)
        .and_then(|body| body.get(..packed_size))
        .ok_or(Quad64CoreError::OutOfBounds {
            offset: HEADER_SIZE,
            len: packed_size,
        })?;
    let out = decompress_to_vec_with_limit(packed, dest_size)
        .map_err(|e| Quad64CoreError::InvalidData(format!("DEFLATE block: {e}")))?;
    if out.len() != dest_size {
        return Err(Quad64CoreError::InvalidData(format!(
            "DEFLATE block unpacks to {} bytes instead of {dest_size}",
            out.len()
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec;

    fn block(text: &[u8]) -> Vec<u8> {
        let packed = compress_to_vec(text, 9);
        let mut out = b"LDFT".to_vec();
        out.extend((text.len() as u32).to_be_bytes());
        out.extend((packed.len() as u32).to_be_bytes());
        out.extend([0; 4]);
        out.extend(packed);
        out
    }

    #[test]
    fn unpacks_and_ignores_padding() {
        let text = b"hello hello hello hello";
        let mut packed = block(text);
        packed.extend([0xFF; 7]);
        assert_eq!(decode_deflate(&packed).unwrap(), text);
    }

    #[test]
    fn damaged_blocks_are_errors() {
        let good = block(b"hello hello hello hello");
        for len in 0..good.len() {
            assert!(decode_deflate(&good[..len]).is_err(), "{len}");
        }
        for (at, value) in [(0, b'l'), (4, 0xFF), (7, 22), (7, 24), (11, 1)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert!(decode_deflate(&bad).is_err(), "{at}");
        }
    }
}
