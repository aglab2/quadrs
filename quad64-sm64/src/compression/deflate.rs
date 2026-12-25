use super::{Compressor, MAX_DECODED_SIZE, check_decoded_size, header_words};
use miniz_oxide::inflate::core::inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
use miniz_oxide::inflate::core::{DecompressorOxide, decompress};
use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_with_limit};
use quad64_core::{Quad64CoreError, Result};

const HEADER_SIZE: usize = 0x10;
const MAX_PADDING: usize = 0x40;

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

/// Without a header only the end tells that this is a stream: it must come right before the end of the block.
pub fn decode_headerless_deflate(block: &[u8]) -> Option<Vec<u8>> {
    let (out, read) = inflate_headerless(block)?;
    (block.len() > MAX_PADDING && block.len() - read <= MAX_PADDING).then_some(out)
}

pub(crate) fn inflate_headerless(block: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut state = DecompressorOxide::new();
    let mut out = vec![0; block.len().max(1) * 4];
    let (mut read, mut written) = (0, 0);
    loop {
        let rest = &block[read..];
        let flags = TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        let (status, used, added) = decompress(&mut state, rest, &mut out, written, flags);
        read += used;
        written += added;
        match status {
            TINFLStatus::Done => break,
            TINFLStatus::HasMoreOutput if out.len() < MAX_DECODED_SIZE => {
                out.resize(out.len() * 2, 0);
            }
            _ => return None,
        }
    }
    out.truncate(written);
    Some((out, read))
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
    fn streams_without_header_fill_their_block() {
        let text: Vec<u8> = (0..4000u32).map(|i| ((i * i) >> 5) as u8).collect();
        let mut packed = compress_to_vec(&text, 9);
        packed.extend([0; 12]);
        assert_eq!(decode_headerless_deflate(&packed).unwrap(), text);
        assert!(decode_headerless_deflate(&packed[..packed.len() - 13]).is_none());
        packed.extend([0; MAX_PADDING]);
        assert!(decode_headerless_deflate(&packed).is_none());
        assert!(decode_headerless_deflate(&[]).is_none());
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

    #[test]
    fn short_streams_are_read_but_do_not_identify_the_format() {
        let packed = compress_to_vec(b"stub", 9);
        assert_eq!(decode_headerless_deflate(&packed), None);
        let unpacked = (b"stub".to_vec(), packed.len());
        assert_eq!(inflate_headerless(&packed), Some(unpacked));
    }
}
