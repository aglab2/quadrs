use crate::fast3d::{Fast3DCommandKind, Fast3DEnd, Fast3DModel, Fast3DState, ModelBuilder};
use crate::fast3d::{VERTEX_SIZE, parse_display_list};
use crate::geolayout::{GeoCommandKind, GeoLayout};
use crate::handlers::Constants;
use crate::level::WaterBox;
use crate::moving_texture::{TileFormat, load_texture, vertex};
use crate::segments::Segments;
use crate::service::{RomSession, ServiceResult};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::f32::consts::TAU;

const MAX_COLLECTION: u32 = 64;
const MAX_QUADS: i16 = 64;
const QUAD_FIELDS: usize = 14;
const CLOCKWISE: i16 = 1;
const TEXELS: f32 = 32.0;
const RGBA16: u8 = 0x10;
const IA16: u8 = 0x70;
const WATER_TEXTURES: [i16; 3] = [0, 2, 3];
const MIST_TEXTURE: i16 = 1;
const TINTS: [[u8; 3]; 3] = [[0xFF; 3], [0xFF, 0xFF, 0], [0xFF, 0, 0]];
const DEFAULT_LAYER: u8 = 7;
/// Jolly Roger Bay is misty until its first star is collected.
const MIST_OF_FIRST_ACT: u32 = 0x1205;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WaterKind {
    Water,
    Mist,
    /// Lava and the like, a part of the level.
    Ground,
}

/// A quad at the height of a water box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WaterSurface {
    pub kind: WaterKind,
    pub only_act: Option<u8>,
    pub number: u32,
    pub water_box: i16,
    pub height: i16,
    pub corners: [[i16; 2]; 4],
    pub texture_coordinates: [[i16; 2]; 4],
    pub texture: u32,
    pub color: [u8; 4],
    pub start: u32,
    pub layer: u8,
}

struct Quads {
    water_box: i16,
    quads: Vec<[i16; QUAD_FIELDS]>,
}

struct WaterCall {
    number: u32,
    start: u32,
    tile: u8,
    tint: [u8; 3],
    layer: u8,
    collection: Vec<Quads>,
}

fn halves(banks: Segments, address: u32, count: usize, area: Option<u8>) -> Option<Vec<i16>> {
    let bytes = banks.read(address, count * 2, area).ok()?;
    let halves = bytes.as_chunks::<2>().0.iter();
    Some(halves.map(|b| i16::from_be_bytes(*b)).collect())
}

fn is_level_address(address: u32) -> bool {
    (0x01..=0x20).contains(&(address >> 24)) && address & 3 == 0
}

fn quads(banks: Segments, address: u32, area: Option<u8>) -> Option<Vec<[i16; QUAD_FIELDS]>> {
    let textures = banks.moving_textures().textures();
    let count = halves(banks, address, 1, area)?[0];
    if !(1..=MAX_QUADS).contains(&count) {
        return None;
    }
    let fields = halves(banks, address + 2, count as usize * QUAD_FIELDS, area)?;
    let quads = fields.as_chunks::<QUAD_FIELDS>().0.to_vec();
    let is_quad = |quad: &[i16; QUAD_FIELDS]| {
        let [_, _, scale, .., direction, opacity, texture] = *quad;
        scale > 0
            && (0..=1).contains(&direction)
            && (0..=0xFF).contains(&opacity)
            && usize::try_from(texture).is_ok_and(|t| textures.get(t).is_some_and(|a| *a != 0))
    };
    quads.iter().all(is_quad).then_some(quads)
}

fn collection(banks: Segments, address: u32, area: Option<u8>) -> Option<Vec<Quads>> {
    let mut found = Vec::new();
    for i in 0..MAX_COLLECTION {
        let at = address + i * 8;
        let id = halves(banks, at, 2, area)?;
        if id[0] == -1 {
            return (!found.is_empty()).then_some(found);
        }
        let list = banks.read(at + 4, 4, area).ok()?;
        let list = u32::from_be_bytes(list.try_into().ok()?);
        if id[1] != 0 || !is_level_address(list) {
            return None;
        }
        found.push(Quads {
            water_box: id[0],
            quads: quads(banks, list, area)?,
        });
    }
    None
}

/// The format of the tile that a display list sets up without drawing anything.
fn tile_format(banks: Segments, address: u32, area: Option<u8>) -> Option<u8> {
    let list = parse_display_list(banks, address, area);
    if list.end != Fast3DEnd::EndDisplayList {
        return None;
    }
    let mut format = None;
    for node in &list.nodes {
        match node.command.kind {
            Fast3DCommandKind::SetTile { format: tile, .. } => format = Some(tile & 0xF8),
            Fast3DCommandKind::Unknown { .. } | Fast3DCommandKind::DisplayList { .. } => {
                return None;
            }
            _ if node.command.vertex_count().is_some()
                || node.command.triangle_indices().is_some() =>
            {
                return None;
            }
            _ => {}
        }
    }
    format.filter(|format| [RGBA16, IA16].contains(format))
}

fn water_call(banks: Segments, function: u32, number: u32, area: Option<u8>) -> Option<WaterCall> {
    let Constants {
        computed,
        returned,
        stored_bytes,
        set_bits,
    } = banks.constants_of_draw_call(function, number);
    let addresses = || computed.iter().copied().filter(|a| is_level_address(*a));
    let mut returned = returned.into_iter().filter(|a| is_level_address(*a));
    let collection = returned.find_map(|a| collection(banks, a, area))?;
    let (start, tile) = addresses().find_map(|a| Some((a, tile_format(banks, a, area)?)))?;
    let tint = stored_bytes
        .iter()
        .max()
        .and_then(|t| TINTS.get(*t as usize));
    let layer = set_bits
        .iter()
        .find(|bits| *bits & 0xFF == 0 && **bits < 0x2000);
    Some(WaterCall {
        number,
        start,
        tile,
        tint: *tint.unwrap_or(&TINTS[0]),
        layer: layer.map_or(DEFAULT_LAYER, |bits| (bits >> 8) as u8),
        collection,
    })
}

fn texture_coordinates(quad: &[i16; QUAD_FIELDS]) -> [[i16; 2]; 4] {
    let [turn, _, repeats, .., direction, _, _] = *quad;
    let length = TEXELS * (TEXELS * f32::from(repeats) - 1.0);
    let turns: [u16; 4] = if direction == CLOCKWISE {
        [0, 0x4000, 0x8000, 0xC000]
    } else {
        [0, 0xC000, 0x8000, 0x4000]
    };
    turns.map(|offset| {
        let angle = f32::from((turn as u16).wrapping_add(offset)) / 65536.0 * TAU;
        [angle.sin(), angle.cos()].map(|c| (length * c).round() as i16)
    })
}

impl WaterCall {
    fn surfaces<'a>(
        &'a self,
        banks: Segments<'a>,
        boxes: &'a [WaterBox],
    ) -> impl Iterator<Item = WaterSurface> + 'a {
        boxes.iter().flat_map(move |water| {
            let quads = self.collection.iter().find(|q| q.water_box == water.id);
            let quads = quads.into_iter().flat_map(|q| &q.quads);
            quads.map(move |quad| self.surface(banks, water, quad))
        })
    }

    fn surface(
        &self,
        banks: Segments,
        water: &WaterBox,
        quad: &[i16; QUAD_FIELDS],
    ) -> WaterSurface {
        let [.., opacity, texture] = *quad;
        let [red, green, blue] = self.tint;
        WaterSurface {
            kind: if self.tile == IA16 || texture == MIST_TEXTURE {
                WaterKind::Mist
            } else if WATER_TEXTURES.contains(&texture) {
                WaterKind::Water
            } else {
                WaterKind::Ground
            },
            only_act: (self.number == MIST_OF_FIRST_ACT).then_some(1),
            number: self.number,
            water_box: water.id,
            height: water.height,
            corners: std::array::from_fn(|i| [quad[3 + i * 2], quad[4 + i * 2]]),
            texture_coordinates: texture_coordinates(quad),
            texture: banks.moving_textures().textures()[texture as usize],
            color: [red, green, blue, opacity as u8],
            start: self.start,
            layer: self.layer,
        }
    }
}

impl WaterSurface {
    fn vertices(&self) -> [[u8; VERTEX_SIZE]; 4] {
        std::array::from_fn(|i| {
            let [x, z] = self.corners[i];
            vertex([x, self.height, z], self.texture_coordinates[i], self.color)
        })
    }

    fn tile_format(&self, banks: Segments) -> TileFormat {
        match banks
            .moving_textures()
            .textures()
            .get(MIST_TEXTURE as usize)
        {
            Some(mist) if *mist == self.texture => TileFormat::Ia16,
            _ => TileFormat::Rgba16,
        }
    }
}

fn find_surfaces(banks: Segments, layout: &GeoLayout, boxes: &[WaterBox]) -> Vec<WaterSurface> {
    if boxes.is_empty() || banks.moving_textures().textures().is_empty() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut surfaces = Vec::new();
    for node in layout.flatten() {
        if let GeoCommandKind::AsmCall { param, function } = node.command.kind
            && param != 0
            && seen.insert((param, function))
            && let Some(call) = water_call(banks, function, param.into(), layout.area)
        {
            surfaces.extend(call.surfaces(banks, boxes));
        }
    }
    surfaces
}

impl RomSession {
    pub fn water_surfaces(&self, area_id: u8) -> ServiceResult<Vec<WaterSurface>> {
        let level = self.level()?;
        let banks = self.segments()?;
        let layout = level
            .area_model(area_id)
            .and_then(|m| m.geo_layout.as_ref());
        let boxes = level
            .level
            .area(area_id.into())
            .map_or(&[][..], |a| &a.water_boxes);
        Ok(layout.map_or_else(Vec::new, |layout| find_surfaces(banks, layout, boxes)))
    }

    pub fn water_model(
        &self,
        area_id: u8,
        surfaces: &[WaterSurface],
    ) -> ServiceResult<Fast3DModel> {
        let banks = self.segments()?;
        let mut builder = ModelBuilder::new();
        for surface in surfaces {
            let mut state = Fast3DState::for_model(banks);
            builder.add_quad(
                banks,
                &mut state,
                surface.layer,
                [
                    &parse_display_list(banks, surface.start, Some(area_id)),
                    &load_texture(banks, surface.texture, surface.tile_format(banks)),
                ],
                &surface.vertices(),
            )?;
        }
        Ok(builder.build())
    }
}
