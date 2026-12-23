use crate::compression::{Compressor, check_decoded_size, header_words};
use quad64_core::{Quad64CoreError, Result};

const COMMANDS_OFFSET: usize = 0x10;
const LONG_MATCH_BASE: usize = 18;

#[derive(Debug, Clone, Copy)]
pub struct Yay0;

impl Compressor for Yay0 {
    fn name(&self) -> &'static str {
        "Yay0"
    }

    fn detect(&self, data: &[u8]) -> bool {
        data.starts_with(b"Yay0")
    }

    fn decode(&self, block: &[u8]) -> Result<Vec<u8>> {
        decode_yay0(block)
    }
}

struct Stream<'a> {
    data: &'a [u8],
    at: usize,
}

impl Stream<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let bytes = self
            .data
            .get(self.at..)
            .and_then(|rest| rest.first_chunk::<N>())
            .ok_or(Quad64CoreError::OutOfBounds {
                offset: self.at,
                len: N,
            })?;
        self.at += N;
        Ok(*bytes)
    }
}

pub fn decode_yay0(data: &[u8]) -> Result<Vec<u8>> {
    if !Yay0.detect(data) {
        return Err(Quad64CoreError::InvalidData(
            "not a valid Yay0 header".into(),
        ));
    }
    let [dest_size, links_at, bytes_at] = header_words(data, "Yay0")?;
    check_decoded_size(dest_size, "Yay0")?;
    let stream = |at| Stream { data, at };
    let (mut commands, mut links, mut bytes) =
        (stream(COMMANDS_OFFSET), stream(links_at), stream(bytes_at));
    let mut out = Vec::with_capacity(dest_size);
    let (mut bits, mut left) = (0u32, 0);
    while out.len() < dest_size {
        if left == 0 {
            (bits, left) = (u32::from_be_bytes(commands.take()?), 32);
        }
        let literal = bits >> 31 != 0;
        bits <<= 1;
        left -= 1;
        if literal {
            out.extend(bytes.take::<1>()?);
            continue;
        }
        let link = u16::from_be_bytes(links.take()?) as usize;
        let len = match link >> 12 {
            0 => bytes.take::<1>()?[0] as usize + LONG_MATCH_BASE,
            len => len + 2,
        };
        let distance = (link & 0xFFF) + 1;
        if distance > out.len() || out.len() + len > dest_size {
            return Err(Quad64CoreError::InvalidData(format!(
                "Yay0 match of {len} bytes at distance {distance} does not fit after {} of {dest_size} bytes",
                out.len()
            )));
        }
        let from = out.len() - distance;
        for i in from..from + len {
            out.push(out[i]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(size: u32, commands: u32, links: &[u16], bytes: &[u8]) -> Vec<u8> {
        let mut out = b"Yay0".to_vec();
        out.extend(size.to_be_bytes());
        out.extend(0x14u32.to_be_bytes());
        out.extend((0x14 + links.len() as u32 * 2).to_be_bytes());
        out.extend(commands.to_be_bytes());
        out.extend(links.iter().flat_map(|l| l.to_be_bytes()));
        out.extend(bytes);
        out
    }

    #[test]
    fn literals_short_and_long_matches() {
        let packed = block(26, 0xD000_0000, &[0x2001, 0x0000], b"abz\x01");
        let mut want = b"abababz".to_vec();
        want.extend([b'z'; 19]);
        assert_eq!(decode_yay0(&packed).unwrap(), want);
    }

    #[test]
    fn damaged_blocks_are_errors() {
        let good = block(6, 0xC000_0000, &[0x2001], b"ab");
        assert_eq!(decode_yay0(&good).unwrap(), b"ababab");
        for len in 0..good.len() {
            assert!(decode_yay0(&good[..len]).is_err(), "{len}");
        }
        for (at, value) in [(0, b'y'), (4, 0xFF), (7, 5), (11, 0xF0), (21, 2)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert!(decode_yay0(&bad).is_err(), "{at}");
        }
    }
}
