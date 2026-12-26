use super::Compressor;
use quad64_core::{Quad64CoreError, Result};
use std::ops::Range;

const MIO0_HEADER_SIZE: usize = 0x10;

#[derive(Debug, Clone, Copy)]
pub struct Mio0;

impl Compressor for Mio0 {
    fn name(&self) -> &'static str {
        "MIO0"
    }

    fn detect(&self, data: &[u8]) -> bool {
        data.starts_with(b"MIO0")
    }

    fn decode(&self, block: &[u8]) -> Result<Vec<u8>> {
        decode_mio0(block)
    }

    fn stored_payload(&self, block: &[u8]) -> Option<u32> {
        let header = decode_header(block).ok()?;
        is_fake_mio0(block, header.comp_offset, header.uncomp_offset)
            .then_some(header.uncomp_offset as u32)
    }

    fn stored_data(&self, block: &[u8]) -> Option<Range<usize>> {
        let start = self.stored_payload(block)? as usize;
        let size = decode_header(block).ok()?.dest_size;
        let flags = block.get(MIO0_HEADER_SIZE..)?.get(..size.div_ceil(8))?;
        let (whole, rest) = flags.split_at(size / 8);
        let is_stored = whole.iter().all(|f| *f == 0xFF)
            && rest.iter().all(|f| f.leading_ones() as usize >= size % 8);
        let range = start..start.checked_add(size)?;
        (is_stored && range.end <= block.len()).then_some(range)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mio0Header {
    pub dest_size: usize,
    pub comp_offset: usize,
    pub uncomp_offset: usize,
    pub big_endian: bool,
}

pub fn decode_header(data: &[u8]) -> Result<Mio0Header> {
    if data.len() < MIO0_HEADER_SIZE {
        return Err(Quad64CoreError::InvalidData(format!(
            "MIO0 header too small: {} bytes; at least {} required",
            data.len(),
            MIO0_HEADER_SIZE
        )));
    }

    if data[0..4] == *b"MIO0" {
        return Ok(Mio0Header {
            dest_size: read_u32_be(data, 4) as usize,
            comp_offset: read_u32_be(data, 8) as usize,
            uncomp_offset: read_u32_be(data, 12) as usize,
            big_endian: true,
        });
    }

    Err(Quad64CoreError::InvalidData(
        "not a valid MIO0 header".to_string(),
    ))
}

pub fn encode_header(header: &Mio0Header, buffer: &mut [u8]) {
    buffer[0..4].copy_from_slice(b"MIO0");
    write_u32_be(buffer, header.dest_size as u32, 4);
    write_u32_be(buffer, header.comp_offset as u32, 8);
    write_u32_be(buffer, header.uncomp_offset as u32, 12);
}

pub fn decode_mio0(data: &[u8]) -> Result<Vec<u8>> {
    let header = decode_header(data)?;

    if header.comp_offset + 2 > data.len() || header.uncomp_offset > data.len() {
        return Err(Quad64CoreError::OutOfBounds {
            offset: header.comp_offset,
            len: data.len(),
        });
    }

    let out_of_bounds = |offset| Quad64CoreError::OutOfBounds {
        offset,
        len: data.len(),
    };
    let mut decoded = vec![0_u8; header.dest_size];
    let mut written = 0;
    let mut flags_at = MIO0_HEADER_SIZE;
    let mut comp_at = header.comp_offset;
    let mut uncomp_at = header.uncomp_offset;

    while written < header.dest_size {
        let flags = *data.get(flags_at).ok_or_else(|| out_of_bounds(flags_at))?;
        flags_at += 1;
        if flags == 0xFF
            && let Some(literals) = data.get(uncomp_at..uncomp_at + 8)
            && let Some(to) = decoded.get_mut(written..written + 8)
        {
            to.copy_from_slice(literals);
            written += 8;
            uncomp_at += 8;
            continue;
        }
        for bit in (0..8).rev() {
            if written >= header.dest_size {
                break;
            }
            if flags >> bit & 1 != 0 {
                decoded[written] = *data
                    .get(uncomp_at)
                    .ok_or_else(|| out_of_bounds(uncomp_at))?;
                written += 1;
                uncomp_at += 1;
                continue;
            }
            let Some(&[a, b]) = data.get(comp_at..).and_then(|rest| rest.first_chunk()) else {
                return Err(out_of_bounds(comp_at));
            };
            comp_at += 2;
            let length = usize::from(a >> 4) + 3;
            let distance = (usize::from(a & 0x0F) << 8) + usize::from(b) + 1;
            if distance > written {
                return Err(Quad64CoreError::InvalidData(format!(
                    "MIO0 backreference offset {distance} exceeds written bytes {written}"
                )));
            }
            let end = (written + length).min(header.dest_size);
            let from = written - distance;
            if distance >= length {
                decoded.copy_within(from..from + end - written, written);
            } else {
                for i in written..end {
                    decoded[i] = decoded[i - distance];
                }
            }
            written = end;
        }
    }

    Ok(decoded)
}

pub fn encode_mio0(data: &[u8]) -> Result<Vec<u8>> {
    let mut symbols = Vec::new();
    let mut comp_data = Vec::new();
    let mut uncomp_data = Vec::new();
    let mut pos = 0usize;

    while pos < data.len() {
        if let Some((distance, length)) = best_match(data, pos) {
            let distance_minus_one = distance - 1;
            let length_code = length - 3;
            let code =
                (((length_code & 0x0F) as u8) << 4) | ((distance_minus_one >> 8) & 0x0F) as u8;
            let low = (distance_minus_one & 0xFF) as u8;

            symbols.push(false);
            comp_data.push(code);
            comp_data.push(low);
            pos += length;
        } else {
            symbols.push(true);
            uncomp_data.push(data[pos]);
            pos += 1;
        }
    }

    let bitstream_len = symbols.len().div_ceil(8);
    let comp_offset = MIO0_HEADER_SIZE + bitstream_len;
    let uncomp_offset = comp_offset + comp_data.len();
    let total_len = uncomp_offset + uncomp_data.len();
    let mut output = vec![0_u8; total_len];

    let header = Mio0Header {
        dest_size: data.len(),
        comp_offset,
        uncomp_offset,
        big_endian: true,
    };
    encode_header(&header, &mut output);

    for (index, bit) in symbols.iter().enumerate() {
        if *bit {
            output[MIO0_HEADER_SIZE + (index / 8)] |= 1 << (7 - (index % 8));
        }
    }

    output[header.comp_offset..header.comp_offset + comp_data.len()].copy_from_slice(&comp_data);
    output[header.uncomp_offset..header.uncomp_offset + uncomp_data.len()]
        .copy_from_slice(&uncomp_data);

    Ok(output)
}

pub fn is_fake_mio0(data: &[u8], comp_offset: usize, uncomp_offset: usize) -> bool {
    if uncomp_offset.saturating_sub(comp_offset) != 2 {
        return false;
    }

    let Some(comp_start) = data.get(comp_offset..comp_offset + 2) else {
        return false;
    };

    u16::from_be_bytes([comp_start[0], comp_start[1]]) == 0x0000
}

pub fn decode_segment(data: &[u8]) -> Result<Vec<u8>> {
    let header = decode_header(data)?;
    if is_fake_mio0(data, header.comp_offset, header.uncomp_offset) {
        let start = header.uncomp_offset;
        if start >= data.len() {
            return Err(Quad64CoreError::OutOfBounds {
                offset: start,
                len: data.len(),
            });
        }
        return Ok(data[start..].to_vec());
    }

    decode_mio0(data)
}

fn read_u32_be(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn write_u32_be(buffer: &mut [u8], value: u32, offset: usize) {
    let bytes = value.to_be_bytes();
    buffer[offset..offset + 4].copy_from_slice(&bytes);
}

fn best_match(data: &[u8], pos: usize) -> Option<(usize, usize)> {
    if pos == 0 {
        return None;
    }

    let max_offset = pos.min(4096);
    let mut best_distance = 0usize;
    let mut best_length = 0usize;

    for distance in 1..=max_offset {
        let start = pos.saturating_sub(distance);
        let max_len = (data.len() - pos).min(18);
        let mut length = 0usize;

        while length < max_len && data[start + length] == data[pos + length] {
            length += 1;
        }

        if length >= 3 && length > best_length {
            best_length = length;
            best_distance = distance;
        }
    }

    if best_length >= 3 {
        Some((best_distance, best_length))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_data_is_what_decoding_gives() {
        let block = |flags: u8| {
            let mut block = b"MIO0".to_vec();
            for word in [12u32, 0x12, 0x14] {
                block.extend(word.to_be_bytes());
            }
            block.extend([0xFF, flags, 0, 0]);
            block.extend(1..=12);
            block
        };
        let stored = block(0xF0);
        assert_eq!(Mio0.stored_data(&stored), Some(0x14..0x20));
        assert_eq!(decode_mio0(&stored).unwrap(), stored[0x14..]);
        assert_eq!(Mio0.stored_data(&stored[..0x1F]), None);
        let packed = block(0x70);
        assert_eq!(Mio0.stored_data(&packed), None);
        assert_ne!(decode_mio0(&packed).unwrap(), packed[0x14..]);
    }

    #[test]
    fn decode_header_recognizes_mio0_and_fake_variants() {
        let mut header = [0_u8; 16];
        header[0..4].copy_from_slice(b"MIO0");
        header[4..8].copy_from_slice(&0x00000010u32.to_be_bytes());
        header[8..12].copy_from_slice(&0x00000010u32.to_be_bytes());
        header[12..16].copy_from_slice(&0x00000020u32.to_be_bytes());

        let decoded = decode_header(&header).unwrap();
        assert_eq!(decoded.dest_size, 0x10);
        assert_eq!(decoded.comp_offset, 0x10);
        assert_eq!(decoded.uncomp_offset, 0x20);
    }

    #[test]
    fn decode_mio0_round_trips_simple_literal_payload() {
        let source = b"hello world";
        let encoded = encode_mio0(source).unwrap();
        let decoded = decode_mio0(&encoded).unwrap();
        assert_eq!(decoded, source);
    }

    #[test]
    fn fake_mio0_is_detected_and_returns_raw_data() {
        let mut segment = vec![0_u8; 0x15];
        segment[0..4].copy_from_slice(b"MIO0");
        segment[4..8].copy_from_slice(&10u32.to_be_bytes());
        segment[8..12].copy_from_slice(&0x10u32.to_be_bytes());
        segment[12..16].copy_from_slice(&0x12u32.to_be_bytes());
        segment[0x10..0x12].copy_from_slice(&[0x00, 0x00]);
        segment[0x12..0x15].copy_from_slice(b"RAW");

        assert!(is_fake_mio0(&segment, 0x10, 0x12));
        assert_eq!(decode_segment(&segment).unwrap(), b"RAW".to_vec());
    }

    #[test]
    fn encode_and_decode_preserve_repeated_bytes() {
        let source = vec![b'A'; 64];
        let encoded = encode_mio0(&source).unwrap();
        let decoded = decode_mio0(&encoded).unwrap();
        assert_eq!(decoded, source);
    }
}
