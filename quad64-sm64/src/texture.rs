use quad64_core::{Quad64CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TextureFormat {
    OneBpp,
    Rgba16,
    Rgba32,
    Ci4,
    Ci8,
    Ia4,
    Ia8,
    Ia16,
    I4,
    I8,
}

impl TextureFormat {
    pub const ALL: [TextureFormat; 10] = [
        TextureFormat::OneBpp,
        TextureFormat::Rgba16,
        TextureFormat::Rgba32,
        TextureFormat::Ci4,
        TextureFormat::Ci8,
        TextureFormat::Ia4,
        TextureFormat::Ia8,
        TextureFormat::Ia16,
        TextureFormat::I4,
        TextureFormat::I8,
    ];

    pub fn from_byte(format: u8) -> Self {
        match format {
            0x10 => Self::Rgba16,
            0x18 => Self::Rgba32,
            0x40 => Self::Ci4,
            0x48 => Self::Ci8,
            0x60 => Self::Ia4,
            0x68 => Self::Ia8,
            0x70 => Self::Ia16,
            0x80 | 0x90 => Self::I4,
            0x88 => Self::I8,
            _ => Self::OneBpp,
        }
    }

    pub fn to_byte(self) -> u8 {
        match self {
            Self::OneBpp => 0x00,
            Self::Rgba16 => 0x10,
            Self::Rgba32 => 0x18,
            Self::Ci4 => 0x40,
            Self::Ci8 => 0x48,
            Self::Ia4 => 0x60,
            Self::Ia8 => 0x68,
            Self::Ia16 => 0x70,
            Self::I4 => 0x80,
            Self::I8 => 0x88,
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "rgba32" => Self::Rgba32,
            "ci4" => Self::Ci4,
            "ci8" => Self::Ci8,
            "ia4" => Self::Ia4,
            "ia8" => Self::Ia8,
            "ia16" => Self::Ia16,
            "i4" => Self::I4,
            "i8" => Self::I8,
            "1bpp" => Self::OneBpp,
            _ => Self::Rgba16,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::OneBpp => "1BPP",
            Self::Rgba16 => "RGBA16",
            Self::Rgba32 => "RGBA32",
            Self::Ci4 => "CI4",
            Self::Ci8 => "CI8",
            Self::Ia4 => "IA4",
            Self::Ia8 => "IA8",
            Self::Ia16 => "IA16",
            Self::I4 => "I4",
            Self::I8 => "I8",
        }
    }

    pub fn bits_per_pixel(self) -> usize {
        match self {
            Self::OneBpp => 1,
            Self::Ci4 | Self::Ia4 | Self::I4 => 4,
            Self::Ci8 | Self::Ia8 | Self::I8 => 8,
            Self::Rgba16 | Self::Ia16 => 16,
            Self::Rgba32 => 32,
        }
    }

    pub fn data_size(self, width: usize, height: usize) -> usize {
        self.bits_per_pixel() * width * height / 8
    }

    pub fn is_intensity(self) -> bool {
        matches!(self, Self::I4 | Self::I8)
    }

    pub fn is_ci(self) -> bool {
        matches!(self, Self::Ci4 | Self::Ci8)
    }
}

pub fn bits_for_format_byte(format: u8) -> usize {
    match format {
        0x00 => 1,
        0x40 | 0x60 | 0x80 => 4,
        0x48 | 0x68 | 0x88 => 8,
        0x18 => 32,
        _ => 16,
    }
}

pub fn format_to_string(color_type: u8, byte_size: u8) -> String {
    let color = match color_type & 7 {
        0 => "RGBA",
        1 => "YUV",
        2 => "CI",
        3 => "IA",
        4 => "I",
        _ => "UNKNOWN",
    };
    let size = match byte_size & 3 {
        0 => "4",
        1 => "8",
        2 => "16",
        _ => "32",
    };
    format!("{color}{size}")
}

fn rgba16_to_rgba(pixel: u16, out: &mut [u8]) {
    out[0] = (((pixel >> 11) & 0x1F) * 8) as u8;
    out[1] = (((pixel >> 6) & 0x1F) * 8) as u8;
    out[2] = (((pixel >> 1) & 0x1F) * 8) as u8;
    out[3] = if pixel & 1 != 0 { 0xFF } else { 0x00 };
}

fn grey(out: &mut [u8], intensity: u8, alpha: u8) {
    out.copy_from_slice(&[intensity, intensity, intensity, alpha]);
}

fn palette_entry(palette: &[u16], index: usize) -> Result<u16> {
    palette.get(index).copied().ok_or_else(|| {
        Quad64CoreError::InvalidData(format!(
            "CI palette index {index} out of range (palette has {} entries)",
            palette.len()
        ))
    })
}

pub fn decode_texture(
    format: TextureFormat,
    data: &[u8],
    width: usize,
    height: usize,
    palette: &[u16],
) -> Result<Vec<u8>> {
    let count = width * height;
    let mut px = vec![0u8; count * 4];
    if data.len() < format.data_size(width, height) {
        return Ok(px);
    }
    match format {
        TextureFormat::OneBpp => {
            for (i, byte) in data.iter().enumerate().take(count / 8) {
                for x in 0..8 {
                    let v = if (byte >> (7 - x)) & 1 != 0 { 0xFF } else { 0 };
                    let pos = (i * 8 + x) * 4;
                    grey(&mut px[pos..pos + 4], v, v);
                }
            }
        }
        TextureFormat::Rgba16 => {
            for i in 0..count {
                let pixel = u16::from_be_bytes([data[i * 2], data[i * 2 + 1]]);
                rgba16_to_rgba(pixel, &mut px[i * 4..i * 4 + 4]);
            }
        }
        TextureFormat::Rgba32 => px.copy_from_slice(&data[..count * 4]),
        TextureFormat::Ci4 => {
            for i in 0..count / 2 {
                let hi = palette_entry(palette, (data[i] >> 4) as usize)?;
                let lo = palette_entry(palette, (data[i] & 0xF) as usize)?;
                rgba16_to_rgba(hi, &mut px[i * 8..i * 8 + 4]);
                rgba16_to_rgba(lo, &mut px[i * 8 + 4..i * 8 + 8]);
            }
        }
        TextureFormat::Ci8 => {
            for i in 0..count {
                let pixel = palette_entry(palette, data[i] as usize)?;
                rgba16_to_rgba(pixel, &mut px[i * 4..i * 4 + 4]);
            }
        }
        TextureFormat::Ia4 => {
            for i in 0..count / 2 {
                let b = data[i];
                grey(
                    &mut px[i * 8..i * 8 + 4],
                    (b >> 5) * 32,
                    ((b >> 4) & 1) * 255,
                );
                grey(
                    &mut px[i * 8 + 4..i * 8 + 8],
                    ((b >> 1) & 7) * 32,
                    (b & 1) * 255,
                );
            }
        }
        TextureFormat::Ia8 => {
            for i in 0..count {
                grey(
                    &mut px[i * 4..i * 4 + 4],
                    (data[i] >> 4) * 16,
                    (data[i] & 0xF) * 16,
                );
            }
        }
        TextureFormat::Ia16 => {
            for i in 0..count {
                grey(&mut px[i * 4..i * 4 + 4], data[i * 2], data[i * 2 + 1]);
            }
        }
        TextureFormat::I4 => {
            for i in 0..count / 2 {
                grey(&mut px[i * 8..i * 8 + 4], (data[i] >> 4) * 16, 0xFF);
                grey(&mut px[i * 8 + 4..i * 8 + 8], (data[i] & 0xF) * 16, 0xFF);
            }
        }
        TextureFormat::I8 => {
            for i in 0..count {
                grey(&mut px[i * 4..i * 4 + 4], data[i], 0xFF);
            }
        }
    }
    Ok(px)
}

fn avg(p: &[u8]) -> u32 {
    (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3
}

fn scale(value: u32, divisor: f32, factor: f32) -> u8 {
    ((value as f32 / divisor) * factor) as u8
}

pub fn encode_texture(format: TextureFormat, rgba: &[u8]) -> Result<Vec<u8>> {
    if !rgba.len().is_multiple_of(4) {
        return Err(Quad64CoreError::InvalidData(format!(
            "RGBA buffer length {} is not a multiple of 4",
            rgba.len()
        )));
    }
    let pixels: Vec<&[u8]> = rgba.as_chunks::<4>().0.iter().map(|p| &p[..]).collect();
    let n = pixels.len();
    let out = match format {
        TextureFormat::OneBpp => (0..n / 8)
            .map(|i| {
                (0..8).fold(0u8, |acc, x| {
                    acc | if pixels[i * 8 + x][3] > 0 {
                        1 << (7 - x)
                    } else {
                        0
                    }
                })
            })
            .collect(),
        TextureFormat::Rgba16 => pixels
            .iter()
            .flat_map(|p| {
                let r = p[0] >> 3;
                let g = p[1] >> 3;
                let b = p[2] >> 3;
                let a = (p[3] >= 128) as u8;
                [(r << 3) | (g >> 2), ((g & 3) << 6) | (b << 1) | a]
            })
            .collect(),
        TextureFormat::Rgba32 => rgba.to_vec(),
        TextureFormat::Ia4 => {
            let nibble = |p: &[u8]| (scale(avg(p), 255.0, 8.0) << 1) | (p[3] == 255) as u8;
            (0..n / 2)
                .map(|i| ((nibble(pixels[i * 2]) & 0xF) << 4) | (nibble(pixels[i * 2 + 1]) & 0xF))
                .collect()
        }
        TextureFormat::Ia8 => pixels
            .iter()
            .map(|p| {
                let i = scale(avg(p), 255.0, 16.0);
                let a = scale(p[3] as u32, 255.0, 16.0);
                ((i & 0xF) << 4) | (a & 0xF)
            })
            .collect(),
        TextureFormat::Ia16 => pixels.iter().flat_map(|p| [avg(p) as u8, p[3]]).collect(),
        TextureFormat::I4 => {
            let nibble = |p: &[u8]| scale(avg(p), 255.0, 16.0);
            (0..n / 2)
                .map(|i| ((nibble(pixels[i * 2]) & 0xF) << 4) | (nibble(pixels[i * 2 + 1]) & 0xF))
                .collect()
        }
        TextureFormat::I8 => pixels.iter().map(|p| avg(p) as u8).collect(),
        TextureFormat::Ci4 | TextureFormat::Ci8 => {
            return Err(Quad64CoreError::UnsupportedFormat(format!(
                "{} encoding needs a palette; use encode_ci",
                format.name()
            )));
        }
    };
    Ok(out)
}

pub fn encode_ci(format: TextureFormat, rgba: &[u8], palette: &[u16]) -> Result<Vec<u8>> {
    let max = match format {
        TextureFormat::Ci4 => 16,
        TextureFormat::Ci8 => 256,
        _ => {
            return Err(Quad64CoreError::UnsupportedFormat(format!(
                "{} is not a CI format",
                format.name()
            )));
        }
    };
    if !rgba.len().is_multiple_of(4) {
        return Err(Quad64CoreError::InvalidData(format!(
            "RGBA buffer length {} is not a multiple of 4",
            rgba.len()
        )));
    }
    let colors: Vec<[u8; 4]> = palette
        .iter()
        .take(max)
        .map(|&c| {
            let mut out = [0u8; 4];
            rgba16_to_rgba(c, &mut out);
            out
        })
        .collect();
    let indices = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            colors
                .iter()
                .position(|c| c == p)
                .map(|i| i as u8)
                .ok_or_else(|| {
                    Quad64CoreError::InvalidData(format!("pixel {p:?} is not in the CI palette"))
                })
        })
        .collect::<Result<Vec<u8>>>()?;
    Ok(match format {
        TextureFormat::Ci4 => indices
            .chunks(2)
            .map(|c| (c[0] << 4) | c.get(1).copied().unwrap_or(0))
            .collect(),
        _ => indices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 16;
    const H: usize = 8;

    fn fixture(len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| (i * 37 + (i >> 3) * 11 + 5) as u8)
            .collect()
    }

    fn distinct_palette() -> Vec<u16> {
        (0..256u16).map(|i| (i << 1) | 1).collect()
    }

    #[test]
    fn round_trip_identity_non_ci() {
        for f in TextureFormat::ALL.into_iter().filter(|f| !f.is_ci()) {
            let data = fixture(f.data_size(W, H));
            let rgba = decode_texture(f, &data, W, H, &[]).unwrap();
            assert_eq!(rgba.len(), W * H * 4);
            assert_eq!(encode_texture(f, &rgba).unwrap(), data, "{}", f.name());
        }
    }

    #[test]
    fn round_trip_identity_ci() {
        let pal = distinct_palette();
        for f in [TextureFormat::Ci4, TextureFormat::Ci8] {
            let data = fixture(f.data_size(W, H));
            let rgba = decode_texture(f, &data, W, H, &pal).unwrap();
            assert_eq!(encode_ci(f, &rgba, &pal).unwrap(), data, "{}", f.name());
        }
        assert!(encode_texture(TextureFormat::Ci4, &[0; 64]).is_err());
    }

    #[test]
    fn decode_values() {
        let px = decode_texture(TextureFormat::Rgba16, &[0xF8, 0x01], 1, 1, &[]).unwrap();
        assert_eq!(px, [0xF8, 0, 0, 0xFF]);
        let px = decode_texture(TextureFormat::Ia4, &[0xF1], 2, 1, &[]).unwrap();
        assert_eq!(px, [224, 224, 224, 255, 0, 0, 0, 255]);
        let px = decode_texture(TextureFormat::Ia8, &[0x3C], 1, 1, &[]).unwrap();
        assert_eq!(px, [48, 48, 48, 192]);
        let px = decode_texture(TextureFormat::OneBpp, &[0x80], 8, 1, &[]).unwrap();
        assert_eq!(&px[..8], &[255, 255, 255, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn short_data_is_transparent() {
        for f in TextureFormat::ALL {
            let data = fixture(f.data_size(W, H) - 1);
            let px = decode_texture(f, &data, W, H, &[]).unwrap();
            assert!(px.iter().all(|&b| b == 0), "{}", f.name());
        }
    }

    #[test]
    fn encoder_quirks_match_original() {
        let white = [255u8, 255, 255, 255, 255, 255, 255, 255];
        assert_eq!(encode_texture(TextureFormat::Ia4, &white).unwrap(), [0x11]);
        assert_eq!(
            encode_texture(TextureFormat::Ia8, &white[..4]).unwrap(),
            [0x00]
        );
        assert_eq!(encode_texture(TextureFormat::I4, &white).unwrap(), [0x00]);
    }

    #[test]
    fn ci_palette_out_of_range() {
        assert!(decode_texture(TextureFormat::Ci8, &[5], 1, 1, &[0; 4]).is_err());
    }

    #[test]
    fn format_bytes_and_names() {
        for f in TextureFormat::ALL {
            assert_eq!(TextureFormat::from_byte(f.to_byte()), f);
            assert_eq!(TextureFormat::from_name(f.name()), f);
            assert_eq!(bits_for_format_byte(f.to_byte()), f.bits_per_pixel());
        }
        assert_eq!(TextureFormat::from_byte(0x90), TextureFormat::I4);
        assert_eq!(TextureFormat::from_byte(0x33), TextureFormat::OneBpp);
        assert_eq!(TextureFormat::from_name("bogus"), TextureFormat::Rgba16);
        assert_eq!(format_to_string(3, 1), "IA8");
        assert_eq!(format_to_string(7, 3), "UNKNOWN32");
    }
}
