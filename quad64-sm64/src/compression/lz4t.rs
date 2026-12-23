use crate::compression::{Compressor, check_decoded_size};
use quad64_core::{Quad64CoreError, Result};

const LZ4T_HEADER_SIZE: usize = 0x10;
const FIRST_NIBBLES_OFFSET: usize = 0x0C;
const LONG_LITERAL_BASE: usize = 22;

#[derive(Debug, Clone, Copy)]
pub struct Lz4t;

impl Compressor for Lz4t {
    fn name(&self) -> &'static str {
        "LZ4T"
    }

    fn detect(&self, data: &[u8]) -> bool {
        is_lz4t(data)
    }

    fn decode(&self, block: &[u8]) -> Result<Vec<u8>> {
        decode_lz4t(block)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lz4tHeader {
    pub dest_size: usize,
    pub short_offsets: bool,
    pub min_match: usize,
}

pub fn is_lz4t(data: &[u8]) -> bool {
    matches!(data, [b'L', b'Z', b'0'..=b'9', b'T' | b'U', ..])
}

pub fn decode_lz4t_header(data: &[u8]) -> Result<Lz4tHeader> {
    if data.len() < LZ4T_HEADER_SIZE || !is_lz4t(data) {
        return Err(Quad64CoreError::InvalidData(
            "not a valid LZ4T header".into(),
        ));
    }
    let dest_size = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
    check_decoded_size(dest_size, "LZ4T")?;
    Ok(Lz4tHeader {
        dest_size,
        short_offsets: data[8] != 0,
        min_match: data[9] as usize,
    })
}

struct Input<'a> {
    data: &'a [u8],
    at: usize,
    nibbles: u32,
}

impl<'a> Input<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let bytes = self
            .at
            .checked_add(len)
            .and_then(|end| self.data.get(self.at..end))
            .ok_or(Quad64CoreError::OutOfBounds {
                offset: self.at,
                len,
            })?;
        self.at += len;
        Ok(bytes)
    }

    fn nibble(&mut self) -> Result<Option<usize>> {
        if self.nibbles == 0 {
            let b = self.take(4)?;
            self.nibbles = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            if self.nibbles == 0 {
                return Ok(None);
            }
        }
        Ok(Some((self.nibbles >> 28) as usize))
    }

    fn length(&mut self) -> Result<usize> {
        let mut len = 0usize;
        for shift in (0..usize::BITS).step_by(7).take(4) {
            let b = self.take(1)?[0];
            len |= ((b & 0x7F) as usize) << shift;
            if b & 0x80 == 0 {
                return Ok(len);
            }
        }
        Err(Quad64CoreError::InvalidData(
            "LZ4T length is too long".into(),
        ))
    }
}

pub fn decode_lz4t(data: &[u8]) -> Result<Vec<u8>> {
    let header = decode_lz4t_header(data)?;
    let n = FIRST_NIBBLES_OFFSET;
    let mut input = Input {
        data,
        at: LZ4T_HEADER_SIZE,
        nibbles: u32::from_be_bytes([data[n], data[n + 1], data[n + 2], data[n + 3]]),
    };
    let mut out = Vec::with_capacity(header.dest_size);
    let overflow = || {
        Quad64CoreError::InvalidData(format!(
            "LZ4T block unpacks to more than {} bytes",
            header.dest_size
        ))
    };
    while let Some(nibble) = input.nibble()? {
        let (mut code, mut limit) = (nibble, 7);
        if nibble & 8 != 0 {
            let short = nibble & 7;
            let len = match short {
                0 => input.length()? + LONG_LITERAL_BASE,
                len => len,
            };
            if out.len() + len > header.dest_size {
                return Err(overflow());
            }
            out.extend_from_slice(input.take(len)?);
            input.nibbles <<= 4;
            if short == 7 {
                continue;
            }
            match input.nibble()? {
                Some(next) => (code, limit) = (next, 15),
                None => break,
            }
        }
        let packed = input.take(2)?;
        let packed = u16::from_be_bytes([packed[0], packed[1]]);
        let distance = if header.short_offsets {
            input.nibbles = (input.nibbles & 0x0FFF_FFFF) | ((packed as u32 & 0xF000) << 16);
            (packed & 0x0FFF) as usize + 1
        } else {
            input.nibbles <<= 4;
            packed as usize + 1
        };
        let mut len = header.min_match + code;
        if code == limit {
            len += input.length()?;
        }
        if distance > out.len() {
            return Err(Quad64CoreError::InvalidData(format!(
                "LZ4T match distance {distance} exceeds {} written bytes",
                out.len()
            )));
        }
        if out.len() + len > header.dest_size {
            return Err(overflow());
        }
        let from = out.len() - distance;
        for i in from..from + len {
            out.push(out[i]);
        }
    }
    if out.len() != header.dest_size {
        return Err(Quad64CoreError::InvalidData(format!(
            "LZ4T block unpacks to {} bytes instead of {}",
            out.len(),
            header.dest_size
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(size: u32, short_offsets: bool, min_match: u8, nibbles: u32, body: &[u8]) -> Vec<u8> {
        let mut out = vec![b'L', b'Z', b'1' + min_match];
        out.push(if short_offsets { b'U' } else { b'T' });
        out.extend(size.to_be_bytes());
        out.extend([if short_offsets { 0xF } else { 0 }, min_match, 0, 0]);
        out.extend(nibbles.to_be_bytes());
        out.extend(body);
        out
    }

    #[test]
    fn literals_and_overlapping_match() {
        let packed = block(12, false, 3, 0xA700_0000, &[b'a', b'b', 0, 1, 0, 0, 0, 0]);
        assert_eq!(decode_lz4t(&packed).unwrap(), b"abababababab");
    }

    #[test]
    fn extended_match_after_literal() {
        let mut body = vec![b'x', 0, 0, 0x81, 0x01];
        body.extend([0; 4]);
        let packed = block(1 + 3 + 15 + 129, false, 3, 0x9F00_0000, &body);
        assert_eq!(decode_lz4t(&packed).unwrap(), vec![b'x'; 148]);
    }

    #[test]
    fn long_literal_run() {
        let text: Vec<u8> = (0..30).collect();
        let mut body = vec![8];
        body.extend(&text);
        body.extend([0; 4]);
        assert_eq!(
            decode_lz4t(&block(30, false, 3, 0x8000_0000, &body)).unwrap(),
            text
        );
    }

    #[test]
    fn short_offsets_carry_the_next_nibble() {
        let mut body = vec![b'q', 0x90, 0x00, b'z'];
        body.extend([0; 4]);
        let packed = block(6, true, 3, 0x9100_0000, &body);
        assert_eq!(decode_lz4t(&packed).unwrap(), b"qqqqqz");
    }

    #[test]
    fn damaged_blocks_are_errors() {
        let good = block(12, false, 3, 0xA700_0000, &[b'a', b'b', 0, 1, 0, 0, 0, 0]);
        for len in 0..good.len() {
            assert!(decode_lz4t(&good[..len]).is_err(), "{len}");
        }
        for (at, value) in [(3, b'0'), (4, 0xFF), (7, 11), (7, 13), (18, 9)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert!(decode_lz4t(&bad).is_err(), "{at}");
        }
    }
}
