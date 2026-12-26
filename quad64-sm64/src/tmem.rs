use crate::fast3d::TextureWrap;
use crate::texture::{TextureFormat, decode_texture};
use std::hash::{DefaultHasher, Hasher};

const SIZE: usize = 0x1000;
const HALF: usize = SIZE / 2;
const WORD: usize = 8;
const WORDS: usize = SIZE / WORD;
const PALETTE_START: usize = WORDS / 2;
const PALETTE_COLORS: usize = 256;
const DXT_ONE_LINE: usize = 0x800;
const ODD_LINE_SWAP: usize = 4;
const TMEM_MASK: u16 = 0x1FF;
const LINE_SHIFT: u16 = 9;
const SIZE_32_BITS: u8 = 3;
const MIRROR: u8 = 1;
const CLAMP: u8 = 2;
const MAX_MASK: u8 = 10;
const SOLID_COLOR_SIZE: [u16; 2] = [16, 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct Tile {
    format: u8,
    line: u16,
    tmem: u16,
    palette: u8,
    masks: [u8; 2],
    shifts: [u8; 2],
    flags: [u8; 2],
    start: [u16; 2],
    size: [u16; 2],
}

fn texel_bits(size: u8) -> usize {
    4 << size
}

impl Tile {
    pub fn set(&mut self, format: u8, line_tmem: u16, params: u32) {
        let nibble = |shift: u32| (params >> shift) as u8 & 0xF;
        *self = Self {
            format,
            line: line_tmem >> LINE_SHIFT & TMEM_MASK,
            tmem: line_tmem & TMEM_MASK,
            palette: nibble(20),
            masks: [nibble(4), nibble(14)],
            shifts: [nibble(0), nibble(10)],
            flags: [nibble(8) & 3, nibble(18) & 3],
            start: self.start,
            size: self.size,
        };
    }

    pub fn set_size(&mut self, start: [u16; 2], end: [u16; 2]) {
        self.start = start;
        self.size = [0, 1].map(|i| (end[i] >> 2).saturating_sub(start[i] >> 2) + 1);
    }

    /// Old level importers give the 16x2 textures of solid colors masks for more than they load.
    pub fn shrink_masks_of_solid_colors(&mut self, end: [u16; 2]) {
        if end.map(|v| (v >> 2) + 1) == SOLID_COLOR_SIZE {
            for (mask, size) in self.masks.iter_mut().zip(SOLID_COLOR_SIZE) {
                *mask = (*mask).min(size.trailing_zeros() as u8);
            }
        }
    }

    fn limited_size(&self) -> [usize; 2] {
        [0, 1].map(|i| {
            let size = usize::from(self.size[i]);
            match self.masks[i] {
                0 => size,
                mask => size.min(1 << mask.min(MAX_MASK)),
            }
        })
    }

    fn period(&self) -> [usize; 2] {
        let limited = self.limited_size();
        [0, 1].map(|i| {
            if self.is_clamped(i) {
                limited[i]
            } else {
                1 << self.masks[i].min(MAX_MASK)
            }
        })
    }

    fn size_code(&self) -> u8 {
        (self.format >> 3) & 3
    }

    fn is_32_bits(&self) -> bool {
        self.size_code() == SIZE_32_BITS
    }

    fn is_ci(&self) -> bool {
        TextureFormat::from_byte(self.format).is_ci()
    }

    #[cfg(test)]
    fn coordinates(&self, uv: [f32; 2]) -> [f32; 2] {
        let scale = self.coordinate_scale();
        let offset = self.coordinate_offset();
        [0, 1].map(|i| uv[i] * scale[i] - offset[i])
    }

    pub fn coordinate_scale(&self) -> [f32; 2] {
        self.shifts.map(|shift| match i32::from(shift) {
            shift @ 0..=10 => 2f32.powi(-shift),
            shift => 2f32.powi(16 - shift),
        })
    }

    pub fn coordinate_offset(&self) -> [f32; 2] {
        self.start.map(|start| f32::from(start) * 8.0)
    }

    // A tile without a mask cannot wrap.
    fn is_clamped(&self, axis: usize) -> bool {
        self.flags[axis] & CLAMP != 0 || self.masks[axis] == 0
    }

    fn wrap(&self, axis: usize) -> TextureWrap {
        if self.is_clamped(axis) {
            TextureWrap::ClampToEdge
        } else if self.flags[axis] & MIRROR != 0 {
            TextureWrap::MirroredRepeat
        } else {
            TextureWrap::Repeat
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Image {
    pub address: u32,
    pub format: u8,
    pub width: usize,
}

impl Image {
    fn is_32_bits(&self) -> bool {
        (self.format >> 3) & 3 == SIZE_32_BITS
    }

    fn byte_offset(&self, x: usize, y: usize) -> usize {
        (y * self.width + x) * texel_bits((self.format >> 3) & 3) / 8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Source {
    address: Option<u32>,
    is_swapped: bool,
}

impl Source {
    fn bits(self) -> u64 {
        let address = self.address.map_or(0, |a| 1 << 32 | u64::from(a));
        address | u64::from(self.is_swapped) << 33
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextureKey {
    tile: Tile,
    size: [usize; 2],
    contents: u64,
    has_ia_palette: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Texture {
    pub address: u32,
    pub format: u8,
    pub size: [usize; 2],
    pub stored_size: [usize; 2],
    pub tile_size: [u16; 2],
    pub is_partial: bool,
    pub rgba: Vec<u8>,
    pub wrap: [TextureWrap; 2],
    pub is_mirrored: [bool; 2],
}

#[derive(Debug, Clone)]
pub(crate) struct Tmem {
    bytes: [u8; SIZE],
    sources: [Source; WORDS],
}

impl Default for Tmem {
    fn default() -> Self {
        Self {
            bytes: [0; SIZE],
            sources: [Source::default(); WORDS],
        }
    }
}

fn copy<const N: usize>(data: &[u8], at: usize) -> [u8; N] {
    let mut out = [0; N];
    if let Some(rest) = data.get(at..) {
        let count = rest.len().min(N);
        out[..count].copy_from_slice(&rest[..count]);
    }
    out
}

fn swapped(word: [u8; WORD], is_swapped: bool) -> [u8; WORD] {
    let bits = u64::from_ne_bytes(word);
    let bits = if is_swapped {
        bits.rotate_left(32)
    } else {
        bits
    };
    bits.to_ne_bytes()
}

impl Tmem {
    fn write_word(&mut self, word: usize, value: [u8; WORD], source: Source) {
        let word = word % WORDS;
        let value = swapped(value, source.is_swapped);
        self.bytes[word * WORD..][..WORD].copy_from_slice(&value);
        self.sources[word] = source;
    }

    fn load_word(&mut self, word: usize, image: &Image, data: &[u8], at: usize, is_swapped: bool) {
        let source = Source {
            address: Some(image.address.wrapping_add(at as u32)),
            is_swapped,
        };
        if !image.is_32_bits() {
            self.write_word(word, copy(data, at), source);
            return;
        }
        let texels: [u8; 2 * WORD] = copy(data, at);
        let half = |first: usize| {
            let mut out = [0; WORD];
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = texels[i / 2 * 4 + first + i % 2];
            }
            out
        };
        let word = word % PALETTE_START;
        self.write_word(word, half(0), source);
        self.write_word(word + PALETTE_START, half(2), source);
    }

    pub fn load_block(
        &mut self,
        tile: &Tile,
        image: &Image,
        data: &[u8],
        [x, y]: [u16; 2],
        last: u16,
        dxt: u16,
    ) {
        let start = image.byte_offset(x.into(), y.into());
        let texels = usize::from(last.saturating_sub(x)) + 1;
        let step = if image.is_32_bits() { 2 * WORD } else { WORD };
        let length = image_bytes(image, texels);
        for word in 0..length.div_ceil(step) {
            let line = word * (step / WORD) * usize::from(dxt) / DXT_ONE_LINE;
            let at = start + word * step;
            let to = usize::from(tile.tmem) + word;
            self.load_word(to, image, data, at, line % 2 == 1);
        }
    }

    pub fn load_tile(
        &mut self,
        tile: &Tile,
        image: &Image,
        data: &[u8],
        start: [u16; 2],
        end: [u16; 2],
    ) {
        let [x, y] = start.map(|v| usize::from(v >> 2));
        let [width, height] =
            [0, 1].map(|i| usize::from((end[i] >> 2).saturating_sub(start[i] >> 2)) + 1);
        let step = if image.is_32_bits() { 2 * WORD } else { WORD };
        for row in 0..height {
            for word in 0..image_bytes(image, width).div_ceil(step) {
                let to = usize::from(tile.tmem) + row * usize::from(tile.line) + word;
                let at = image.byte_offset(x, y + row) + word * step;
                self.load_word(to, image, data, at, row % 2 == 1);
            }
        }
    }

    pub fn load_palette(&mut self, tile: &Tile, address: u32, colors: &[[u8; 2]]) {
        for (i, [high, low]) in colors.iter().copied().enumerate() {
            let source = Source {
                address: Some(address.wrapping_add(i as u32 * 2)),
                is_swapped: false,
            };
            let value = [high, low, high, low, high, low, high, low];
            self.write_word(usize::from(tile.tmem) + i, value, source);
        }
    }

    fn palette_words(tile: &Tile) -> impl Iterator<Item = usize> {
        let (first, count) = match TextureFormat::from_byte(tile.format) {
            TextureFormat::Ci4 => (usize::from(tile.palette) * 16, 16),
            TextureFormat::Ci8 => (0, PALETTE_COLORS),
            _ => (0, 0),
        };
        (first..first + count).map(|color| PALETTE_START + color)
    }

    fn row_bytes(tile: &Tile, width: usize) -> usize {
        (width * texel_bits(tile.size_code())).div_ceil(8)
    }

    fn row_words(
        tile: &Tile,
        [width, height]: [usize; 2],
    ) -> impl Iterator<Item = (usize, usize, bool)> {
        let step = if tile.is_32_bits() { 2 * WORD } else { WORD };
        let count = Self::row_bytes(tile, width).div_ceil(step);
        let limit = if tile.is_32_bits() || tile.is_ci() {
            PALETTE_START
        } else {
            WORDS
        };
        let (tmem, line) = (usize::from(tile.tmem), usize::from(tile.line));
        let row_bytes = Self::row_bytes(tile, width);
        (0..height).flat_map(move |row| {
            (0..count).map(move |word| {
                let at = (tmem + row * line + word) % limit;
                (at, row * row_bytes + word * step, row % 2 == 1)
            })
        })
    }

    fn address(&self, tile: &Tile) -> Option<u32> {
        self.sources[usize::from(tile.tmem)].address
    }

    fn is_contiguous(&self, tile: &Tile, size: [usize; 2]) -> bool {
        let Some(address) = self.address(tile) else {
            return false;
        };
        Self::row_words(tile, size).all(|(word, offset, is_swapped)| {
            self.sources[word]
                == Source {
                    address: Some(address.wrapping_add(offset as u32)),
                    is_swapped,
                }
        })
    }

    /// The part of the texture that is one image in the ROM. Hacks load less than their masks say.
    fn stored_size(&self, tile: &Tile) -> [usize; 2] {
        let period = tile.period();
        if self.is_contiguous(tile, period) {
            period
        } else {
            tile.limited_size()
        }
    }

    pub fn key(&self, tile: &Tile, has_ia_palette: bool) -> Option<TextureKey> {
        self.address(tile)?;
        if tile.size == [0; 2] {
            return None;
        }
        let size = tile.period();
        let mut hasher = DefaultHasher::new();
        for (word, ..) in Self::row_words(tile, size).take(WORDS) {
            hasher.write_u64(self.sources[word].bits());
            if tile.is_32_bits() {
                hasher.write_u64(self.sources[word + PALETTE_START].bits());
            }
        }
        for word in Self::palette_words(tile) {
            hasher.write_u64(self.sources[word].bits());
        }
        Some(TextureKey {
            tile: Tile {
                tmem: 0,
                shifts: [0; 2],
                start: [0; 2],
                ..*tile
            },
            size,
            contents: hasher.finish(),
            has_ia_palette: has_ia_palette && tile.is_ci(),
        })
    }

    fn texels(&self, tile: &Tile, [width, height]: [usize; 2]) -> Vec<u8> {
        let bits = texel_bits(tile.size_code());
        let start = |row: usize| (usize::from(tile.tmem) + row * usize::from(tile.line)) * WORD;
        let swap = |row: usize| if row % 2 == 1 { ODD_LINE_SWAP } else { 0 };
        let limit = if tile.is_ci() { HALF } else { SIZE };
        let coordinates = (0..height).flat_map(|row| (0..width).map(move |x| (row, x)));
        if bits == 32 {
            return coordinates
                .flat_map(|(row, x)| {
                    let at = ((start(row) + x * 2) ^ swap(row)) % HALF;
                    [at, at + 1, at + HALF, at + HALF + 1].map(|at| self.bytes[at])
                })
                .collect();
        }
        if (width * bits).is_multiple_of(8) {
            let row_bytes = width * bits / 8;
            let mut out = Vec::with_capacity(row_bytes * height + WORD);
            for row in 0..height {
                let first = start(row);
                for at in (first..first + row_bytes).step_by(WORD) {
                    let word = copy(&self.bytes, at % limit);
                    out.extend_from_slice(&swapped(word, row % 2 == 1));
                }
                out.truncate((row + 1) * row_bytes);
            }
            return out;
        }
        let nibbles: Vec<u8> = coordinates
            .map(|(row, x)| {
                let byte = self.bytes[((start(row) + x / 2) ^ swap(row)) % limit];
                if x % 2 == 0 { byte >> 4 } else { byte & 0xF }
            })
            .collect();
        nibbles
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or_default())
            .collect()
    }

    fn decode(&self, tile: &Tile, size: [usize; 2], has_ia_palette: bool) -> Vec<u8> {
        let [width, height] = size;
        let data = self.texels(tile, size);
        let format = TextureFormat::from_byte(tile.format);
        let palette: Vec<u16> = Self::palette_words(tile)
            .map(|word| u16::from_be_bytes([self.bytes[word * WORD], self.bytes[word * WORD + 1]]))
            .collect();
        let decoded = if format.is_ci() && has_ia_palette {
            let indices: Vec<u8> = match format {
                TextureFormat::Ci4 => data.iter().flat_map(|b| [b >> 4, b & 0xF]).collect(),
                _ => data,
            };
            let colors: Vec<u8> = indices
                .iter()
                .take(width * height)
                .flat_map(|i| palette[usize::from(*i)].to_be_bytes())
                .collect();
            decode_texture(TextureFormat::Ia16, &colors, width, height, &[])
        } else {
            decode_texture(format, &data, width, height, &palette)
        };
        let mut rgba = decoded.unwrap_or_else(|_| vec![0; width * height * 4]);
        if format.is_intensity() {
            for texel in rgba.as_chunks_mut::<4>().0 {
                texel[3] = texel[0];
            }
        }
        rgba
    }

    pub fn texture(&self, tile: &Tile, has_ia_palette: bool) -> Option<Texture> {
        let address = self.address(tile)?;
        let size = tile.period();
        let stored_size = self.stored_size(tile);
        Some(Texture {
            address,
            format: tile.format,
            size,
            stored_size,
            tile_size: tile.size,
            is_partial: !self.is_contiguous(tile, stored_size),
            rgba: self.decode(tile, size, has_ia_palette),
            wrap: [0, 1].map(|axis| tile.wrap(axis)),
            is_mirrored: tile.flags.map(|flags| flags & MIRROR != 0),
        })
    }
}

fn image_bytes(image: &Image, texels: usize) -> usize {
    (texels * texel_bits((image.format >> 3) & 3)).div_ceil(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: u32 = 0x0700_0000;

    fn tile(format: u8, line: u16, tmem: u16, params: u32, [w, h]: [u16; 2]) -> Tile {
        let mut tile = Tile::default();
        tile.set(format, line << LINE_SHIFT | tmem, params);
        tile.set_size([0; 2], [(w - 1) << 2, (h - 1) << 2]);
        tile
    }

    fn image(format: u8, width: usize) -> Image {
        Image {
            address: ADDRESS,
            format,
            width,
        }
    }

    fn numbered(count: usize) -> Vec<u8> {
        (0..count).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn blocks_are_read_back_whether_lines_are_swapped_by_dxt_or_in_the_rom() {
        let data = numbered(16 * 4);
        let render = tile(0x88, 2, 0, 0, [16, 4]);
        let mut tmem = Tmem::default();
        tmem.load_block(&render, &image(0x90, 1), &data, [0; 2], 31, 0x400);
        assert_eq!(tmem.texels(&render, [16, 4]), data);
        assert!(!tmem.texture(&render, false).unwrap().is_partial);

        let mut swapped = data.clone();
        for row in [1, 3] {
            for word in swapped[row * 16..][..16].chunks_mut(8) {
                word.rotate_left(4);
            }
        }
        let mut tmem = Tmem::default();
        tmem.load_block(&render, &image(0x90, 1), &swapped, [0; 2], 31, 0);
        assert_eq!(tmem.texels(&render, [16, 4]), data);
        assert!(tmem.texture(&render, false).unwrap().is_partial);
    }

    #[test]
    fn textures_in_the_middle_of_a_block_know_their_address() {
        let data = numbered(256);
        let whole = tile(0x88, 1, 0, 0, [8, 8]);
        let mut tmem = Tmem::default();
        tmem.load_block(&whole, &image(0x90, 1), &data, [0; 2], 127, 0x800);
        let second = tile(0x88, 1, 16, 0, [8, 8]);
        let texture = tmem.texture(&second, false).unwrap();
        assert_eq!(texture.address, ADDRESS + 128);
        assert_eq!(tmem.texels(&second, [8, 8]), data[128..192]);
        assert_ne!(tmem.key(&whole, false), tmem.key(&second, false));
    }

    #[test]
    fn intensity_is_also_the_alpha() {
        for (format, data, want) in [(0x80, 0x3C, [0x30, 0xC0]), (0x88, 0x3C, [0x3C, 0x3C])] {
            let render = tile(format, 1, 0, 0, [16, 1]);
            let mut tmem = Tmem::default();
            tmem.load_block(&render, &image(0x90, 1), &[data; 16], [0; 2], 7, 0x800);
            let rgba = tmem.texture(&render, false).unwrap().rgba;
            assert_eq!(rgba[..8], [[want[0]; 4], [want[1]; 4]].concat());
        }
    }

    #[test]
    fn later_loads_overwrite_earlier_ones() {
        let render = tile(0x88, 1, 0, 0, [8, 8]);
        let mut tmem = Tmem::default();
        tmem.load_block(&render, &image(0x90, 1), &[1; 64], [0; 2], 31, 0x800);
        let before = tmem.key(&render, false);
        let middle = tile(0x88, 1, 4, 0, [8, 8]);
        tmem.load_block(&middle, &image(0x90, 1), &[2; 8], [0; 2], 3, 0x800);
        assert_ne!(tmem.key(&render, false), before);
        let texels = tmem.texels(&render, [8, 8]);
        assert_eq!((texels[31], texels[32], texels[40]), (1, 2, 1));
        assert!(tmem.texture(&render, false).unwrap().is_partial);
    }

    #[test]
    fn rgba32_is_split_between_the_halves() {
        let data = numbered(4 * 4 * 4);
        let render = tile(0x18, 1, 0, 0, [4, 4]);
        let mut tmem = Tmem::default();
        tmem.load_block(&render, &image(0x18, 1), &data, [0; 2], 15, 0x400);
        assert_eq!(tmem.bytes[..4], [0, 1, 4, 5]);
        assert_eq!(tmem.bytes[HALF..HALF + 4], [2, 3, 6, 7]);
        let texture = tmem.texture(&render, false).unwrap();
        assert_eq!(texture.rgba, data);
        assert!(!texture.is_partial);
    }

    #[test]
    fn ci4_tiles_use_the_palette_they_name() {
        let mut tmem = Tmem::default();
        let colors = |value: u16| [value.to_be_bytes(); 16];
        for (palette, value) in [(0u16, 0xF801u16), (1, 0x07C1)] {
            let load = tile(0, 0, 256 + palette * 16, 0, [1, 1]);
            tmem.load_palette(&load, ADDRESS + 0x100, &colors(value));
        }
        let texel = |params, is_ia| {
            let render = tile(0x40, 1, 0, params, [16, 1]);
            let mut tmem = tmem.clone();
            tmem.load_block(&render, &image(0x50, 1), &[0; 8], [0; 2], 3, 0x800);
            tmem.texture(&render, is_ia).unwrap().rgba[..4].to_vec()
        };
        assert_eq!(texel(0, false), [0xF8, 0, 0, 0xFF]);
        assert_eq!(texel(1 << 20, false), [0, 0xF8, 0, 0xFF]);
        assert_eq!(texel(0, true), [0xF8, 0xF8, 0xF8, 0x01]);
    }

    #[test]
    fn parts_of_an_image_are_loaded_row_by_row() {
        let data = numbered(16 * 16);
        let mut render = tile(0x88, 1, 0, 0, [8, 4]);
        let (start, end) = ([5 << 2, 2 << 2], [12 << 2, 5 << 2]);
        let mut tmem = Tmem::default();
        tmem.load_tile(&render, &image(0x88, 16), &data, start, end);
        render.set_size(start, end);
        let texture = tmem.texture(&render, false).unwrap();
        assert_eq!(texture.address, ADDRESS + 2 * 16 + 5);
        assert!(texture.is_partial);
        let texels = tmem.texels(&render, [8, 4]);
        assert_eq!((texels[0], texels[8], texels[31]), (37, 53, 92));
        assert_eq!(render.coordinates([5.0 * 32.0, 96.0]), [0.0, 32.0]);
    }

    #[test]
    fn rows_that_were_not_loaded_show_what_earlier_loads_left() {
        let masks = 4 << 4 | 7 << 14;
        let mut render = tile(0x10, 4, 0, masks, [16, 2]);
        let mut tmem = Tmem::default();
        let earlier = Image {
            address: ADDRESS + 0x1000,
            ..image(0x10, 1)
        };
        tmem.load_block(&render, &earlier, &[1; 4096], [0; 2], 2047, 0x200);
        tmem.load_block(&render, &image(0x10, 1), &[2; 64], [0; 2], 31, 0x200);
        let texture = tmem.texture(&render, false).unwrap();
        assert_eq!(texture.size, [16, 128]);
        assert_eq!(texture.stored_size, [16, 2]);
        assert!(!texture.is_partial);
        let texels = tmem.texels(&render, [16, 128]);
        assert_eq!((texels[63], texels[64]), (2, 1));

        render.shrink_masks_of_solid_colors([15 << 2, 1 << 2]);
        assert_eq!(tmem.texture(&render, false).unwrap().size, [16, 2]);
        let mut other = tile(0x10, 2, 0, 3 << 4 | 7 << 14, [8, 8]);
        other.shrink_masks_of_solid_colors([7 << 2, 7 << 2]);
        assert_eq!(other.period(), [8, 128]);
    }

    #[test]
    fn masks_decide_the_period_of_a_texture() {
        let data = numbered(32 * 32);
        let size = |params, tile_size| {
            let render = tile(0x88, 4, 0, params, tile_size);
            let mut tmem = Tmem::default();
            tmem.load_block(&render, &image(0x90, 1), &data, [0; 2], 511, 0x200);
            let texture = tmem.texture(&render, false).unwrap();
            (texture.size, texture.wrap)
        };
        let (repeat, clamp) = (TextureWrap::Repeat, TextureWrap::ClampToEdge);
        let masks = 5 << 4 | 5 << 14;
        assert_eq!(size(masks, [32, 32]), ([32, 32], [repeat; 2]));
        assert_eq!(size(masks, [32, 16]), ([32, 32], [repeat; 2]));
        assert_eq!(size(masks, [125, 32]), ([32, 32], [repeat; 2]));
        assert_eq!(size(0, [32, 32]), ([32, 32], [clamp; 2]));
        let mirrored = masks | 1 << 8;
        let mirror = TextureWrap::MirroredRepeat;
        assert_eq!(size(mirrored, [32, 32]), ([32, 32], [mirror, repeat]));
        assert_eq!(size(masks | 2 << 18, [32, 16]), ([32, 16], [repeat, clamp]));
    }
}
