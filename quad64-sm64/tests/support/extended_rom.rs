use quad64_sm64::decode_mio0;
use std::collections::BTreeMap;

const ALIGNMENT: usize = 4 * 1024 * 1024;

fn word(rom: &[u8], at: usize) -> usize {
    u32::from_be_bytes([rom[at], rom[at + 1], rom[at + 2], rom[at + 3]]) as usize
}

fn fake_mio0(raw: &[u8]) -> Vec<u8> {
    let compressed = 0x10 + raw.len().div_ceil(32) * 4;
    let mut out = b"MIO0".to_vec();
    for w in [raw.len(), compressed, compressed + 2] {
        out.extend((w as u32).to_be_bytes());
    }
    out.resize(compressed, 0xFF);
    out.extend([0, 0]);
    out.extend(raw);
    out.resize(out.len().next_multiple_of(16), 0);
    out
}

pub fn extended_rom(us: &[u8]) -> Vec<u8> {
    let mut rom = us.to_vec();
    let mut moved: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for at in (0..us.len().saturating_sub(11)).step_by(4) {
        if !matches!(us[at..at + 4], [0x18 | 0x1A, 0x0C, 0, 0..=0x20]) {
            continue;
        }
        let (start, end) = (word(us, at + 4), word(us, at + 8));
        if start >= end || end > us.len() || us[start..end].get(..4) != Some(b"MIO0") {
            continue;
        }
        let (from, to) = match moved.get(&start) {
            Some(&range) => range,
            None => {
                let Ok(raw) = decode_mio0(&us[start..end]) else {
                    continue;
                };
                let from = rom.len();
                rom.extend(fake_mio0(&raw));
                moved.insert(start, (from, rom.len()));
                (from, rom.len())
            }
        };
        rom[at + 4..at + 8].copy_from_slice(&(from as u32).to_be_bytes());
        rom[at + 8..at + 12].copy_from_slice(&(to as u32).to_be_bytes());
    }
    rom.resize(rom.len().next_multiple_of(ALIGNMENT), 0);
    rom
}

pub fn test_image(width: usize, height: usize) -> Vec<u8> {
    (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, i / width);
            if (x + y).is_multiple_of(5) {
                [0; 4]
            } else {
                [x * 7 + y * 3, x * 5 + y * 11, x * 13 + y, 255].map(|c| c as u8)
            }
        })
        .collect()
}
