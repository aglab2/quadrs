use super::output::Output;
use super::{Compressor, check_decoded_size, header_words};
use quad64_core::{Quad64CoreError, Result};

const HEADER_SIZE: usize = 0x12;
const UNPACKED_CRC_OFFSET: usize = 0x0C;
const MAX_LEAVES: usize = 16;
const RAW_RUN: usize = 9;
const CRC_TABLE: [u16; 256] = crc_table();

#[derive(Debug, Clone, Copy)]
pub struct Rnc1;

#[derive(Debug, Clone, Copy)]
pub struct Rnc2;

impl Compressor for Rnc1 {
    fn name(&self) -> &'static str {
        "RNC1"
    }

    fn detect(&self, data: &[u8]) -> bool {
        data.starts_with(b"RNC\x01")
    }

    fn decode(&self, block: &[u8]) -> Result<Vec<u8>> {
        decode_rnc1(block)
    }
}

impl Compressor for Rnc2 {
    fn name(&self) -> &'static str {
        "RNC2"
    }

    fn detect(&self, data: &[u8]) -> bool {
        data.starts_with(b"RNC\x02")
    }

    fn decode(&self, block: &[u8]) -> Result<Vec<u8>> {
        decode_rnc2(block)
    }
}

const fn crc_table() -> [u16; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u16;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ (0xA001 * (crc & 1));
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

fn crc(data: &[u8]) -> u16 {
    data.iter()
        .fold(0, |crc, b| (crc >> 8) ^ CRC_TABLE[(crc as u8 ^ b) as usize])
}

struct Input<'a> {
    data: &'a [u8],
    at: usize,
    bits: u32,
    count: u32,
}

impl<'a> Input<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let bytes = self
            .data
            .get(self.at..)
            .and_then(|rest| rest.get(..len))
            .ok_or(Quad64CoreError::OutOfBounds {
                offset: HEADER_SIZE + self.at,
                len,
            })?;
        self.at += len;
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<usize> {
        Ok(self.take(1)?[0] as usize)
    }
}

struct WordBits<'a>(Input<'a>);

impl WordBits<'_> {
    fn peek(&self) -> u32 {
        let byte = |i| self.0.data.get(self.0.at + i).copied().unwrap_or(0) as u32;
        self.0.bits | (byte(0) | byte(1) << 8) << self.0.count
    }

    fn take(&mut self, count: u32) -> Result<usize> {
        let bits = self.peek();
        let input = &mut self.0;
        if count > input.count {
            if input.at >= input.data.len() {
                return Err(Quad64CoreError::OutOfBounds {
                    offset: HEADER_SIZE + input.at,
                    len: 2,
                });
            }
            input.at = (input.at + 2).min(input.data.len());
            input.count += 16;
            input.bits = bits;
        }
        input.bits >>= count;
        input.count -= count;
        Ok((bits & ((1 << count) - 1)) as usize)
    }
}

struct ByteBits<'a>(Input<'a>);

impl ByteBits<'_> {
    fn bit(&mut self) -> Result<bool> {
        if self.0.count == 0 {
            self.0.bits = self.0.byte()? as u32;
            self.0.count = 8;
        }
        self.0.count -= 1;
        Ok(self.0.bits >> self.0.count & 1 != 0)
    }

    fn append(&mut self, value: usize) -> Result<usize> {
        Ok(value << 1 | self.bit()? as usize)
    }

    fn distance(&mut self) -> Result<usize> {
        let mut high = 0;
        if self.bit()? {
            high = self.append(0)?;
            if self.bit()? {
                high = self.append(high)? | 4;
                if !self.bit()? {
                    high = self.append(high)?;
                }
            } else if high == 0 {
                high = self.append(0)? + 2;
            }
        }
        Ok((high << 8 | self.0.byte()?) + 1)
    }
}

#[derive(Clone, Copy, Default)]
struct Leaf {
    code: u32,
    depth: u32,
}

struct Huffman([Leaf; MAX_LEAVES]);

impl Huffman {
    fn read(input: &mut WordBits) -> Result<Self> {
        let mut leaves = [Leaf::default(); MAX_LEAVES];
        let count = input.take(5)?.min(MAX_LEAVES);
        for leaf in &mut leaves[..count] {
            leaf.depth = input.take(4)? as u32;
        }
        let mut next = 0u32;
        for depth in 1..=15 {
            for leaf in leaves.iter_mut().filter(|l| l.depth == depth) {
                leaf.code = next.reverse_bits() & ((1 << depth) - 1);
                next = next.wrapping_add(1 << (32 - depth));
            }
        }
        Ok(Self(leaves))
    }

    fn value(&self, input: &mut WordBits) -> Result<usize> {
        let bits = input.peek();
        let (index, leaf) = self
            .0
            .iter()
            .enumerate()
            .find(|(_, l)| l.depth != 0 && bits & ((1 << l.depth) - 1) == l.code)
            .ok_or_else(|| Quad64CoreError::InvalidData("RNC1 block has an unknown code".into()))?;
        input.take(leaf.depth)?;
        if index < 2 {
            return Ok(index);
        }
        let extra = index - 1;
        Ok(input.take(extra as u32)? | 1 << extra)
    }
}

fn open<'a>(
    data: &'a [u8],
    compressor: &dyn Compressor,
    format: &'static str,
) -> Result<(Input<'a>, Output)> {
    if !compressor.detect(data) || data.len() < HEADER_SIZE {
        return Err(Quad64CoreError::InvalidData(format!(
            "not a valid {format} header"
        )));
    }
    let [dest_size, packed_size] = header_words(data, format)?;
    check_decoded_size(dest_size, format)?;
    let packed = data[HEADER_SIZE..]
        .get(..packed_size)
        .ok_or(Quad64CoreError::OutOfBounds {
            offset: HEADER_SIZE,
            len: packed_size,
        })?;
    let input = Input {
        data: packed,
        at: 0,
        bits: 0,
        count: 0,
    };
    Ok((input, Output::new(dest_size, format)))
}

fn check_key(encrypted: bool, format: &str) -> Result<()> {
    if encrypted {
        return Err(Quad64CoreError::UnsupportedFormat(format!(
            "{format} block protected with a key"
        )));
    }
    Ok(())
}

fn finish(data: &[u8], out: Output, format: &str) -> Result<Vec<u8>> {
    let out = out.finish()?;
    let at = UNPACKED_CRC_OFFSET;
    let want = u16::from_be_bytes([data[at], data[at + 1]]);
    if crc(&out) != want {
        return Err(Quad64CoreError::InvalidData(format!(
            "{format} block has a wrong checksum"
        )));
    }
    Ok(out)
}

pub fn decode_rnc1(data: &[u8]) -> Result<Vec<u8>> {
    let (input, mut out) = open(data, &Rnc1, "RNC1")?;
    let mut input = WordBits(input);
    check_key(input.take(2)? & 2 != 0, "RNC1")?;
    while !out.is_full() {
        let literals = Huffman::read(&mut input)?;
        let distances = Huffman::read(&mut input)?;
        let lengths = Huffman::read(&mut input)?;
        for left in (0..input.take(16)?).rev() {
            let len = literals.value(&mut input)?;
            out.literals(input.0.take(len)?)?;
            if left != 0 {
                let distance = distances.value(&mut input)? + 1;
                out.repeat(distance, lengths.value(&mut input)? + 2)?;
            }
        }
    }
    finish(data, out, "RNC1")
}

fn unpack_rnc2_chunk(input: &mut ByteBits, out: &mut Output) -> Result<()> {
    loop {
        if !input.bit()? {
            out.literals(input.0.take(1)?)?;
            continue;
        }
        let (distance, len) = if !input.bit()? {
            let mut len = input.append(2)?;
            if input.bit()? {
                len = input.append(len - 1)?;
            }
            if len == RAW_RUN {
                let mut run = 0;
                for _ in 0..4 {
                    run = input.append(run)?;
                }
                out.literals(input.0.take(run * 4 + 12)?)?;
                continue;
            }
            (input.distance()?, len)
        } else if !input.bit()? {
            (input.0.byte()? + 1, 2)
        } else if !input.bit()? {
            (input.distance()?, 3)
        } else {
            match input.0.byte()? {
                0 => {
                    input.bit()?;
                    return Ok(());
                }
                len => (input.distance()?, len + 8),
            }
        };
        out.repeat(distance, len)?;
    }
}

pub fn decode_rnc2(data: &[u8]) -> Result<Vec<u8>> {
    let (input, mut out) = open(data, &Rnc2, "RNC2")?;
    let mut input = ByteBits(input);
    input.bit()?;
    check_key(input.bit()?, "RNC2")?;
    while !out.is_full() {
        unpack_rnc2_chunk(&mut input, &mut out)?;
    }
    finish(data, out, "RNC2")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(method: u8, text: &[u8], packed: &[u8]) -> Vec<u8> {
        let mut out = vec![b'R', b'N', b'C', method];
        out.extend((text.len() as u32).to_be_bytes());
        out.extend((packed.len() as u32).to_be_bytes());
        out.extend(crc(text).to_be_bytes());
        out.extend([0; 4]);
        out.extend(packed);
        out
    }

    fn rnc2() -> Vec<u8> {
        block(2, b"ababab", &[0b0000_1000, b'a', b'b', 0b0111_1000, 1, 0])
    }

    fn words(fields: &[(u32, u32)]) -> Vec<u8> {
        let bits: Vec<u32> = fields
            .iter()
            .flat_map(|(value, count)| (0..*count).map(move |i| value >> i & 1))
            .collect();
        bits.chunks(16)
            .flat_map(|word| {
                let word = word.iter().rev().fold(0, |v, bit| v << 1 | *bit as u16);
                word.to_le_bytes()
            })
            .collect()
    }

    fn rnc1() -> Vec<u8> {
        let mut packed = words(&[
            (0, 2),
            (3, 5),
            (1, 4),
            (0, 4),
            (1, 4),
            (2, 5),
            (0, 4),
            (1, 4),
            (4, 5),
            (0, 12),
            (1, 4),
            (2, 16),
            (1, 1),
            (0, 1),
            (0, 1),
            (0, 1),
            (0, 2),
            (0, 1),
        ]);
        packed.splice(10..10, *b"ab");
        block(1, b"abababab", &packed)
    }

    #[test]
    fn checksum_matches_known_value() {
        assert_eq!(crc(b"123456789"), 0xBB3D);
    }

    #[test]
    fn unpacks_method_2() {
        assert_eq!(decode_rnc2(&rnc2()).unwrap(), b"ababab");
    }

    #[test]
    fn unpacks_method_1() {
        assert_eq!(decode_rnc1(&rnc1()).unwrap(), b"abababab");
    }

    #[test]
    fn damaged_blocks_are_errors() {
        for (good, keyed) in [(rnc1(), 0x02), (rnc2(), 0x40)] {
            let decode = |data: &[u8]| crate::find_compressor(data).unwrap().decode(data);
            assert!(decode(&good).is_ok());
            for len in 4..good.len() {
                assert!(decode(&good[..len]).is_err(), "{len}");
            }
            for at in [4, 7, 8, 11, 12, 13] {
                let mut bad = good.clone();
                bad[at] ^= 1;
                assert!(decode(&bad).is_err(), "{at}");
            }
            let mut bad = good.clone();
            bad[HEADER_SIZE] |= keyed;
            assert!(matches!(
                decode(&bad),
                Err(Quad64CoreError::UnsupportedFormat(_))
            ));
        }
    }
}
