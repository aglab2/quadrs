use crate::courses::engine_segments;
use crate::decomp::{EngineSegment, find_ram_loads, word, words};
use crate::fast3d::{
    DisplayList, Fast3DCommand, Fast3DEnd, Fast3DNode, VERTEX_SIZE, parse_display_list,
};
use crate::rom::RomRegion;
use crate::segments::{SegmentBanks, Segments};
use serde::{Deserialize, Serialize};
use std::ops::Range;

const MAX_CODE_END: usize = 0x20_0000;
const ENTRY_SIZE: usize = 36;
const TEXTURE_COUNT: usize = 8;
const MAX_LAYER: u32 = 0x20;
const MAX_VERTICES: u32 = 32;
const MAX_FUNCTION_WORDS: u32 = 0x200;
const PLAIN_VERTEX: usize = 5;
const COLORED_VERTEX: usize = 8;
const WHITE: u32 = 0xFFFF_FFFF;
const RETURN: u32 = 0x03E0_0008;
const TEXELS_PER_REPEAT: i16 = 32 * 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TileFormat {
    Rgba16,
    Ia16,
}

/// A surface whose vertices the game writes every frame to move its texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovingSurface {
    pub id: u32,
    pub texture: u32,
    pub vertex_count: u8,
    pub vertices: u32,
    pub start: u32,
    pub end: u32,
    pub triangles: u32,
    pub color: [u8; 4],
    pub layer: u8,
    pub has_vertex_colors: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Table {
    ram: Range<u32>,
    entries: Vec<MovingSurface>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MovingTextures {
    engine: Vec<EngineSegment>,
    textures: Vec<u32>,
    tables: Vec<Table>,
}

fn is_level_address(address: u32) -> bool {
    (0x01..=0x20).contains(&(address >> 24)) && address & 3 == 0
}

fn is_id(id: u32) -> bool {
    (1..0x1_0000).contains(&id)
}

fn entry(rom: &[u8], at: usize) -> Option<[u32; ENTRY_SIZE / 4]> {
    let mut fields = [0; ENTRY_SIZE / 4];
    for (i, field) in fields.iter_mut().enumerate() {
        *field = word(rom, at + i * 4)?;
    }
    let [id, texture, count, .., layer] = fields;
    let is_entry = is_id(id)
        && texture < TEXTURE_COUNT as u32
        && (3..=MAX_VERTICES).contains(&count)
        && layer < MAX_LAYER;
    is_entry.then_some(fields)
}

fn is_drawn([_, _, _, vertices, start, end, triangles, ..]: &[u32; ENTRY_SIZE / 4]) -> bool {
    [vertices, start, end, triangles]
        .into_iter()
        .all(|a| is_level_address(*a))
}

fn find_tables(rom: &[u8]) -> Vec<(Range<usize>, Vec<[u32; ENTRY_SIZE / 4]>)> {
    let mut tables = Vec::new();
    let mut at = 0;
    while at + ENTRY_SIZE <= rom.len() {
        let is_start = entry(rom, at).is_some_and(|e| is_drawn(&e));
        let entries: Vec<_> = (at..)
            .step_by(ENTRY_SIZE)
            .take_while(|_| is_start)
            .map_while(|at| entry(rom, at))
            .collect();
        let end = at + entries.len() * ENTRY_SIZE;
        let is_ended = word(rom, end) == Some(0) && word(rom, end + 12) == Some(0);
        if entries.len() > 1 && is_ended {
            tables.push((at..end + ENTRY_SIZE, entries));
            at = end + ENTRY_SIZE;
        } else {
            at += 4;
        }
    }
    tables
}

/// Compilers put the list of textures before or after all tables.
fn find_textures(rom: &[u8], tables: &[Range<usize>]) -> Option<Vec<u32>> {
    let before = tables.first()?.start.checked_sub(TEXTURE_COUNT * 4);
    let places = [before, Some(tables.last()?.end)];
    places.into_iter().flatten().find_map(|at| {
        let list: Vec<u32> = words(rom, at)
            .take(TEXTURE_COUNT)
            .map(|(_, address)| address)
            .collect();
        let is_list = list.iter().all(|a| *a == 0 || is_level_address(*a))
            && list.iter().filter(|a| **a != 0).count() > TEXTURE_COUNT / 2;
        is_list.then_some(list)
    })
}

impl MovingTextures {
    pub fn find(rom: &[u8], region: RomRegion, banks: &SegmentBanks) -> Self {
        let mut engine = engine_segments(rom, region, banks);
        if banks.decomp().is_none() {
            engine.extend(find_ram_loads(rom));
        }
        let found = find_tables(&rom[..rom.len().min(MAX_CODE_END)]);
        let places: Vec<_> = found.iter().map(|(place, _)| place.clone()).collect();
        let textures = find_textures(rom, &places).unwrap_or_default();
        let ram = |at: usize| {
            engine.iter().find_map(|s| {
                let offset = (at as u32).checked_sub(s.rom.0)?;
                (at < s.rom.1 as usize).then_some(s.ram.wrapping_add(offset))
            })
        };
        let surface = |fields: [u32; ENTRY_SIZE / 4], has_vertex_colors| {
            let [
                id,
                texture,
                count,
                vertices,
                start,
                end,
                triangles,
                color,
                layer,
            ] = fields;
            MovingSurface {
                id,
                texture: textures.get(texture as usize).copied().unwrap_or(0),
                vertex_count: count as u8,
                vertices,
                start,
                end,
                triangles,
                color: color.to_be_bytes(),
                layer: layer as u8,
                has_vertex_colors,
            }
        };
        let tables = found.into_iter().filter_map(|(place, entries)| {
            let start = ram(place.start)?;
            // Vertices without colors have those of the entry, some of them translucent.
            let has_vertex_colors = entries.iter().all(|[.., color, _]| *color == WHITE);
            Some(Table {
                ram: start..start + place.len() as u32,
                entries: entries
                    .into_iter()
                    .filter(is_drawn)
                    .map(|fields| surface(fields, has_vertex_colors))
                    .filter(|s| s.texture != 0)
                    .collect(),
            })
        });
        Self {
            tables: tables.collect(),
            textures,
            engine,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    pub fn textures(&self) -> &[u32] {
        &self.textures
    }

    fn code(&self, rom: &[u8], address: u32) -> Option<u32> {
        self.engine.iter().find_map(|s| {
            let offset = address.checked_sub(s.ram)?;
            (offset < s.rom.1 - s.rom.0)
                .then(|| word(rom, (s.rom.0 + offset) as usize))
                .flatten()
        })
    }

    /// The constant addresses that a function works with, where an index into an array counts as 0.
    fn addresses(&self, rom: &[u8], function: u32) -> Vec<u32> {
        let mut known = [None::<u32>; 32];
        let mut found = Vec::new();
        let mut is_last = false;
        for i in 0..MAX_FUNCTION_WORDS {
            let Some(w) = self.code(rom, function.wrapping_add(i * 4)) else {
                break;
            };
            let [rs, rt, rd] = [21, 16, 11].map(|shift| (w >> shift & 0x1F) as usize);
            let offset = w as u16 as i16;
            let address = known[rs].map(|base| base.wrapping_add_signed(offset.into()));
            match w >> 26 {
                0x00 if w & 0x3F == 0x21 => known[rd] = known[rs].or(known[rt]),
                0x00 => known[rd] = None,
                0x0F => known[rt] = Some(w << 16),
                0x08 | 0x09 => {
                    found.extend(address);
                    known[rt] = address;
                }
                0x20..=0x27 => {
                    found.extend(address);
                    known[rt] = None;
                }
                0x0A..=0x0E => known[rt] = None,
                _ => {}
            }
            if is_last {
                break;
            }
            is_last = w == RETURN;
        }
        found
    }

    pub(crate) fn engine(&self) -> &[EngineSegment] {
        &self.engine
    }

    pub(crate) fn surface(&self, rom: &[u8], function: u32, id: u32) -> Option<MovingSurface> {
        if self.tables.is_empty() || !is_id(id) {
            return None;
        }
        let addresses = self.addresses(rom, function);
        let table = self.tables.iter().find(|t| {
            let first = t.ram.start..t.ram.start + ENTRY_SIZE as u32;
            addresses.iter().any(|a| first.contains(a))
        })?;
        table.entries.iter().find(|s| s.id == id).copied()
    }
}

pub(crate) fn vertex(position: [i16; 3], texture: [i16; 2], color: [u8; 4]) -> [u8; VERTEX_SIZE] {
    let [x, y, z] = position.map(i16::to_be_bytes);
    let [s, t] = texture.map(i16::to_be_bytes);
    let mut bytes = [0; VERTEX_SIZE];
    for (i, half) in [x, y, z, [0; 2], s, t].iter().enumerate() {
        bytes[i * 2..i * 2 + 2].copy_from_slice(half);
    }
    bytes[12..].copy_from_slice(&color);
    bytes
}

impl MovingSurface {
    pub(crate) fn vertex_data(
        &self,
        banks: Segments,
        area: Option<u8>,
    ) -> Option<Vec<[u8; VERTEX_SIZE]>> {
        let count = usize::from(self.vertex_count);
        let size = if self.has_vertex_colors {
            COLORED_VERTEX
        } else {
            PLAIN_VERTEX
        };
        let bytes = banks
            .read(self.vertices, (1 + count * size) * 2, area)
            .ok()?;
        let halves = bytes.as_chunks::<2>().0.iter();
        let data: Vec<_> = halves.map(|b| i16::from_be_bytes(*b)).collect();
        let base = [data[size - 1], data[size]];
        let vertices = data[1..].chunks_exact(size).enumerate().map(|(i, v)| {
            let texture = [0, 1].map(|axis| match i {
                0 => base[axis],
                _ => base[axis].wrapping_add(v[size - 2 + axis].wrapping_mul(TEXELS_PER_REPEAT)),
            });
            let [r, g, b, a] = self.color;
            let color = if size == COLORED_VERTEX {
                [v[3] as u8, v[4] as u8, v[5] as u8, a]
            } else {
                [r, g, b, a]
            };
            vertex([v[0], v[1], v[2]], texture, color)
        });
        Some(vertices.collect())
    }

    pub(crate) fn lists(&self, banks: Segments, area: Option<u8>) -> Option<[DisplayList; 3]> {
        let lists = [self.start, self.triangles, self.end]
            .map(|address| parse_display_list(banks, address, area));
        lists
            .iter()
            .all(|l| {
                matches!(l.end, Fast3DEnd::EndDisplayList | Fast3DEnd::Branch)
                    && l.stops().is_empty()
            })
            .then_some(lists)
    }
}

/// The commands of `gLoadBlockTexture` for 32x32 texels of 16 bits.
pub(crate) fn load_texture(banks: Segments, texture: u32, format: TileFormat) -> DisplayList {
    let format = match format {
        TileFormat::Rgba16 => 0x0010_0000,
        TileFormat::Ia16 => 0x0070_0000,
    };
    let commands = [
        [0xFD00_0000 | format, texture],
        [0xE800_0000, 0],
        [0xF500_0000 | format, 0x0700_0000],
        [0xE600_0000, 0],
        [0xF300_0000, 0x073F_F100],
    ];
    let node = |[high, low]: [u32; 2]| {
        let raw = u64::from(high) << 32 | u64::from(low);
        Fast3DNode {
            seg_address: 0,
            rom_address: None,
            command: Fast3DCommand::parse_with(raw.to_be_bytes(), banks.microcode()),
            call: None,
        }
    };
    DisplayList {
        address: 0,
        microcode: banks.microcode(),
        area: None,
        nodes: commands.map(node).into(),
        end: Fast3DEnd::EndDisplayList,
        stop: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segments::{SegmentBank, SegmentData};
    use std::sync::Arc;

    const TABLES: usize = 0x100;

    fn put(rom: &mut [u8], at: usize, words: &[u32]) {
        for (i, w) in words.iter().enumerate() {
            rom[at + i * 4..at + i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
    }

    fn row(id: u32) -> [u32; 9] {
        let at = 0x0700_0000 | id << 8;
        [
            id,
            1,
            4,
            at,
            0x0200_0000,
            0x0200_0010,
            at | 0x40,
            0xFFFF_FFB4,
            5,
        ]
    }

    fn textures() -> [u32; 8] {
        std::array::from_fn(|i| 0x0200_1000 + i as u32 * 0x800)
    }

    #[test]
    fn functions_lead_to_the_surfaces_of_their_table() {
        let mut rom = vec![0; 0x400];
        for (table, ids) in [[1, 2], [1, 3]].into_iter().enumerate() {
            for (i, id) in ids.into_iter().enumerate() {
                put(&mut rom, TABLES + (table * 3 + i) * ENTRY_SIZE, &row(id));
            }
        }
        put(&mut rom, TABLES + 6 * ENTRY_SIZE, &textures());
        let second = 0x8030_0000 + (TABLES + 3 * ENTRY_SIZE) as u32;
        let load = 0x8C22_0000 | (second + 12) & 0xFFFF;
        put(&mut rom, 0x10, &[0x3C01_8030, 0x0022_0821, load, RETURN, 0]);
        put(&mut rom, 0x40, &[0x3C01_8030, RETURN, 0, load]);
        let found = find_tables(&rom);
        let engine = vec![EngineSegment {
            ram: 0x8030_0000,
            rom: (0, 0x400),
        }];
        let places: Vec<_> = found.iter().map(|(place, _)| place.clone()).collect();
        assert_eq!(find_textures(&rom, &places).unwrap(), textures());
        let mut moving = MovingTextures {
            engine,
            ..MovingTextures::default()
        };
        assert_eq!(moving.addresses(&rom, 0x8030_0010), [second + 12]);
        assert!(moving.addresses(&rom, 0x8030_0040).is_empty());
        let surface = |[id, .., layer]: [u32; 9]| MovingSurface {
            id,
            texture: textures()[1],
            vertex_count: 4,
            vertices: 0,
            start: 0,
            end: 0,
            triangles: 0,
            color: [0; 4],
            layer: layer as u8,
            has_vertex_colors: false,
        };
        moving.tables = found
            .into_iter()
            .map(|(place, entries)| Table {
                ram: 0x8030_0000 + place.start as u32..0x8030_0000 + place.end as u32,
                entries: entries.into_iter().map(surface).collect(),
            })
            .collect();
        let id = |function, id| Some(moving.surface(&rom, function, id)?.id);
        assert_eq!(id(0x8030_0010, 3), Some(3));
        assert_eq!(id(0x8030_0010, 2), None);
        assert_eq!(id(0x8030_0040, 3), None);
    }

    #[test]
    fn texture_coordinates_are_relative_to_the_first_vertex() {
        let vertices = |data: &[i16], has_vertex_colors| {
            let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_be_bytes()).collect();
            let mut banks = SegmentBanks::new();
            banks.insert(
                0x07,
                SegmentBank {
                    rom_start: 0,
                    is_compressed: false,
                    data: SegmentData::Unpacked(Arc::new(bytes)),
                },
                None,
            );
            let surface = MovingSurface {
                id: 1,
                texture: 0,
                vertex_count: 2,
                vertices: 0x0700_0000,
                start: 0,
                end: 0,
                triangles: 0,
                color: [1, 2, 3, 4],
                layer: 0,
                has_vertex_colors,
            };
            surface.vertex_data(banks.with_rom(&[]), None).unwrap()
        };
        let plain = [9, 10, 20, 30, 5, 6, 400, 500, 600, 2, -1];
        assert_eq!(
            vertices(&plain, false),
            [
                vertex([10, 20, 30], [5, 6], [1, 2, 3, 4]),
                vertex([400, 500, 600], [5 + 2048, 6 - 1024], [1, 2, 3, 4]),
            ]
        );
        let colored = [
            9, 10, 20, 30, 7, 8, -9, 5, 6, 400, 500, 600, 255, 0, 1, 2, -1,
        ];
        assert_eq!(
            vertices(&colored, true),
            [
                vertex([10, 20, 30], [5, 6], [7, 8, 247, 4]),
                vertex([400, 500, 600], [5 + 2048, 6 - 1024], [255, 0, 1, 4]),
            ]
        );
    }
}
