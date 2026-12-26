use super::{LoadedLevel, RomSession, ServiceError, ServiceResult, TextureInfo, next_revision};
use crate::dialect::SkyTilePosition;
use crate::fast3d::{Fast3DCommandKind, LevelModel, ModelSource, ModelTexture, parse_level_models};
use crate::geolayout::GeoCommandKind;
use crate::mutation::RomPatch;
use crate::rom::RomRegion;
use crate::segments::{SegmentBanks, Segments, split_segmented};
use crate::texture::{TextureFormat, decode_texture, encode_texture};
use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

const OTHER_TEXTURES_NA_JSON: &str = include_str!("../../data/OtherTextures_NA.json");
pub const SKYBOX_ADDRESS: u32 = 0x0A00_0000;
pub const SKYBOX_DRAW_FUNCTION: u32 = 0x8027_63D4;
const SKYBOX_TILE: usize = 31;
const SKYBOX_TILE_STRIDE: usize = 32;
pub(crate) const SKYBOX_TILE_BYTES: usize = SKYBOX_TILE_STRIDE * SKYBOX_TILE_STRIDE * 2;
const SKYBOX_COLUMNS: usize = 8;
const SKYBOX_TABLE_BYTES: usize = 0x140;
const COLOR_SCALE: f32 = 8.226;
const MAX_LEVEL_SEGMENT: u32 = 0x20;
const MAX_SCRIPT_DEPTH: usize = 64;
const MAX_SCRIPT_COMMANDS: usize = 1 << 16;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureCategory {
    #[default]
    All,
    Level,
    Models,
    Objects,
}

impl TextureCategory {
    pub const ALL: [Self; 4] = [Self::All, Self::Level, Self::Models, Self::Objects];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Level => "Level Only",
            Self::Models => "Models Only",
            Self::Objects => "Objects Only",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherTexture {
    pub name: String,
    pub address: u32,
    pub rom_address: Option<u32>,
    pub format: TextureFormat,
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl OtherTexture {
    pub fn data_size(&self) -> usize {
        self.format.data_size(self.width, self.height)
    }

    pub fn decode(&self, format: TextureFormat, palette: &[u16]) -> ServiceResult<Vec<u8>> {
        Ok(decode_texture(
            format,
            &self.data,
            self.width,
            self.height,
            palette,
        )?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherTextureBlock {
    pub name: String,
    pub textures: Vec<OtherTexture>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkyTexture {
    pub address: u32,
    pub rom_address: Option<u32>,
    pub width: usize,
    pub height: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkyBackground {
    pub function: u32,
    pub id_or_color: u16,
    pub is_end_cake: bool,
    pub rom_address: Option<u32>,
    pub fog_locations: Vec<u32>,
    pub fog_editable: bool,
    pub texture: Option<SkyTexture>,
}

impl SkyBackground {
    pub fn is_editable(&self) -> bool {
        self.rom_address.is_some() && !self.is_end_cake
    }

    pub fn uses_texture(&self) -> bool {
        self.function != 0 && !self.is_end_cake
    }

    pub fn color(&self) -> [u8; 3] {
        [11, 6, 1].map(|shift| ((self.id_or_color >> shift) & 0x1F) as u8)
    }

    pub fn color_rgb8(color: [u8; 3]) -> [u8; 3] {
        color.map(|c| (c as f32 * COLOR_SCALE) as u8)
    }

    fn texture_id(texture: &SkyTexture) -> u16 {
        match texture.height / SKYBOX_TILE {
            5 => 6,
            6 => 1,
            _ => 0,
        }
    }
}

pub(super) fn unique_textures<'a>(
    loaded: &LoadedLevel,
    textures: impl Iterator<Item = &'a ModelTexture>,
) -> Vec<TextureInfo> {
    let area = Some(loaded.current_area_id());
    let mut seen = HashSet::new();
    textures
        .filter_map(|t| {
            let format = t.texture_format()?;
            seen.insert(t.address).then(|| TextureInfo {
                address: t.address,
                rom_address: match t.is_partial {
                    true => None,
                    false => loaded.banks.resolve(t.address, area).ok(),
                },
                format,
                width: t.stored[0],
                height: t.stored[1],
            })
        })
        .collect()
}

fn model_id(model: &LevelModel) -> Option<u16> {
    match model.source {
        ModelSource::GeoModel(id) | ModelSource::DisplayListModel(id) => Some(id),
        ModelSource::Area(_) => None,
    }
}

fn defined_models(loaded: &LoadedLevel) -> Vec<(u16, &LevelModel)> {
    let mut models: Vec<(u16, &LevelModel)> = Vec::new();
    for model in &loaded.models {
        let Some(id) = model_id(model) else {
            continue;
        };
        match models.iter_mut().find(|(known, _)| *known == id) {
            Some(slot) => slot.1 = model,
            None => models.push((id, model)),
        }
    }
    models
}

fn used_model_ids(loaded: &LoadedLevel) -> Vec<u16> {
    let mut seen = HashSet::new();
    loaded
        .level
        .areas
        .iter()
        .flat_map(|a| {
            let regular = a.objects.iter().map(|o| o.data.model_id);
            let macros = a.macro_objects.iter().map(|o| o.data.model_id);
            let specials = a.special_objects.iter().map(|o| o.data.model_id);
            regular.chain(macros).chain(specials)
        })
        .filter(|id| *id != 0 && seen.insert(*id))
        .collect()
}

fn fog_commands_editable(model: &LevelModel) -> bool {
    model
        .display_lists
        .iter()
        .flat_map(|d| d.display_list.flatten())
        .filter(|n| matches!(n.command.kind, Fast3DCommandKind::SetFogColor { .. }))
        .all(|n| n.rom_address.is_some())
}

fn area_background(loaded: &LoadedLevel, area_id: u8, region: RomRegion) -> SkyBackground {
    let mut sky = SkyBackground::default();
    for model in &loaded.models {
        let mut draws = false;
        for node in model.geo_layout.iter().flat_map(|g| g.flatten()) {
            match node.command.kind {
                GeoCommandKind::Background {
                    id_or_color,
                    function,
                } => {
                    sky.id_or_color = id_or_color;
                    sky.function = function;
                    sky.is_end_cake = false;
                    sky.rom_address = node.rom_address;
                }
                GeoCommandKind::AsmCall { function, .. } => {
                    sky.is_end_cake |=
                        loaded
                            .banks
                            .dialect()
                            .is_end_cake(region, loaded.level_id(), function);
                }
                GeoCommandKind::DisplayListWithOffset { display_list, .. } => {
                    draws |= display_list != 0 && display_list >> 24 <= MAX_LEVEL_SEGMENT;
                }
                GeoCommandKind::DisplayList { display_list, .. } => {
                    draws |= display_list >> 24 <= MAX_LEVEL_SEGMENT;
                }
                _ => {}
            }
        }
        if draws {
            sky.fog_locations = model
                .model
                .fog
                .as_ref()
                .map_or_else(Vec::new, |f| f.rom_locations.clone());
            sky.fog_editable = !sky.fog_locations.is_empty() && fog_commands_editable(model);
        }
        if model.source == ModelSource::Area(area_id) {
            break;
        }
    }
    sky
}

fn sky_texture(segments: Segments, area: Option<u8>) -> Option<SkyTexture> {
    let (segment, _) = split_segmented(SKYBOX_ADDRESS);
    let size = segments.data(segment, area)?.len();
    let rows = size.checked_sub(SKYBOX_TABLE_BYTES)? / (SKYBOX_COLUMNS * SKYBOX_TILE_BYTES);
    (rows > 0).then(|| SkyTexture {
        address: SKYBOX_ADDRESS,
        rom_address: segments.resolve(SKYBOX_ADDRESS, area).ok(),
        width: SKYBOX_COLUMNS * SKYBOX_TILE,
        height: rows * SKYBOX_TILE,
    })
}

struct SkyTile {
    address: u32,
    column: usize,
    row: usize,
}

fn sky_tiles(segments: Segments, area: Option<u8>, texture: &SkyTexture) -> Result<Vec<SkyTile>> {
    let (columns, rows) = (texture.width / SKYBOX_TILE, texture.height / SKYBOX_TILE);
    (0..columns * rows)
        .map(|i| {
            let (column, row) = (i % columns, i / columns);
            let position = SkyTilePosition {
                column,
                row,
                columns,
            };
            let address =
                segments
                    .dialect()
                    .sky_tile_address(segments, area, texture.address, position)?;
            Ok(SkyTile {
                address,
                column,
                row,
            })
        })
        .collect()
}

fn decode_sky(segments: Segments, area: Option<u8>, texture: &SkyTexture) -> Result<Vec<u8>> {
    let mut out = vec![0u8; texture.width * texture.height * 4];
    for t in sky_tiles(segments, area, texture)? {
        let tile = decode_texture(
            TextureFormat::Rgba16,
            segments.read(t.address, SKYBOX_TILE_BYTES, area)?,
            SKYBOX_TILE_STRIDE,
            SKYBOX_TILE_STRIDE,
            &[],
        )?;
        for y in 0..SKYBOX_TILE {
            let src = y * SKYBOX_TILE_STRIDE * 4;
            let dst = ((t.row * SKYBOX_TILE + y) * texture.width + t.column * SKYBOX_TILE) * 4;
            out[dst..dst + SKYBOX_TILE * 4].copy_from_slice(&tile[src..src + SKYBOX_TILE * 4]);
        }
    }
    Ok(out)
}

fn encode_sky_tile(texture: &SkyTexture, tile: &SkyTile, rgba: &[u8]) -> Vec<u8> {
    let texel = |x: usize, y: usize| {
        let p = &rgba[(y * texture.width + x) * 4..][..4];
        let [r, g, b] = [p[0], p[1], p[2]].map(|c| (c >> 3) as u16);
        ((r << 11) | (g << 6) | (b << 1) | (p[3] > 0) as u16).to_be_bytes()
    };
    let mut out = Vec::with_capacity(SKYBOX_TILE_BYTES);
    let (left, top) = (tile.column * SKYBOX_TILE, tile.row * SKYBOX_TILE);
    for y in 0..SKYBOX_TILE_STRIDE {
        for x in 0..SKYBOX_TILE_STRIDE {
            let sx = (left + x) % texture.width;
            let sy = if x == SKYBOX_TILE && y == SKYBOX_TILE {
                top + SKYBOX_TILE - 1
            } else {
                (top + y) % texture.height
            };
            out.extend(texel(sx, sy));
        }
    }
    out
}

struct ScriptSegments<'a> {
    rom: &'a [u8],
    banks: SegmentBanks,
    commands: usize,
}

impl ScriptSegments<'_> {
    fn command(&self, segment: u8, offset: u32) -> Result<Option<Vec<u8>>> {
        let data = match segment {
            0 => self.rom,
            _ => match self.banks.with_rom(self.rom).data(segment, None) {
                Some(d) if !d.is_empty() => d,
                _ => return Ok(None),
            },
        };
        let at = offset as usize;
        let bad = || Quad64CoreError::OutOfBounds { offset: at, len: 2 };
        let len = *data.get(at + 1).ok_or_else(bad)? as usize;
        let min = match data[at] {
            0x00 | 0x01 => 16,
            0x17 | 0x18 | 0x1A => 12,
            0x05 | 0x06 => 8,
            _ => 2,
        };
        if len < min {
            return Err(bad());
        }
        Ok(Some(data.get(at..at + len).ok_or_else(bad)?.to_vec()))
    }

    fn run(&mut self, address: u32, depth: usize) -> Result<bool> {
        let (segment, mut offset) = split_segmented(address);
        loop {
            self.commands += 1;
            if depth > MAX_SCRIPT_DEPTH || self.commands > MAX_SCRIPT_COMMANDS {
                return Err(Quad64CoreError::InvalidData(format!(
                    "level script at 0x{address:08X} does not terminate"
                )));
            }
            let Some(cmd) = self.command(segment, offset)? else {
                return Ok(true);
            };
            let word = |o: usize| u32::from_be_bytes([cmd[o], cmd[o + 1], cmd[o + 2], cmd[o + 3]]);
            match cmd[0] {
                0x00 | 0x01 => {
                    self.banks
                        .load_raw(self.rom, cmd[3], word(4), word(8), None)?;
                    let target = ((cmd[3] as u32) << 24) | (word(12) & 0x00FF_FFFF);
                    if self.run(target, depth + 1)? {
                        return Ok(true);
                    }
                }
                0x02 | 0x1D => return Ok(true),
                0x05 if word(4) == address & 0xFF00_0000 | offset.wrapping_sub(4) => {
                    return Ok(true);
                }
                0x05 => return self.run(word(4), depth + 1),
                0x06 => {
                    if self.run(word(4), depth + 1)? {
                        return Ok(true);
                    }
                }
                0x07 => return Ok(false),
                0x17 if word(4) < word(8) => {
                    self.banks
                        .load_raw(self.rom, cmd[3], word(4), word(8), None)?;
                }
                0x18 | 0x1A if word(4) < word(8) => {
                    self.banks
                        .load_compressed(self.rom, cmd[3], word(4), word(8))?;
                }
                _ => {}
            }
            offset += cmd.len() as u32;
        }
    }
}

fn other_textures_json(region: RomRegion) -> Option<&'static str> {
    (region == RomRegion::NorthAmerica).then_some(OTHER_TEXTURES_NA_JSON)
}

fn hex(value: &serde_json::Value) -> Option<u32> {
    u32::from_str_radix(value.as_str()?, 16).ok()
}

fn number(value: &serde_json::Value) -> Option<usize> {
    value.as_str()?.parse().ok()
}

impl RomSession {
    pub(super) fn reload_models(&mut self) -> ServiceResult<()> {
        self.revision = next_revision();
        let rom = self.buffer.data();
        self.base_banks = SegmentBanks::for_rom_bytes(rom, self.region)?;
        if let Some(level) = &mut self.level {
            let mut banks = self.base_banks.clone();
            banks.clear_level();
            let models = parse_level_models(rom, &mut banks, level.level.level_id)?;
            level.models = models.into_iter().map(Arc::new).collect();
            level.built.clear();
            level.banks = banks;
            level.revision = next_revision();
        }
        Ok(())
    }

    fn write_patches(&mut self, patches: &[RomPatch]) -> ServiceResult<()> {
        let size = self.buffer.data().len();
        for p in patches {
            if p.range().end > size {
                return Err(Quad64CoreError::OutOfBounds {
                    offset: p.address as usize,
                    len: p.bytes.len(),
                }
                .into());
            }
        }
        for p in patches {
            self.apply(p)?;
        }
        self.reload_models()
    }

    pub fn textures(&self, category: TextureCategory) -> ServiceResult<Vec<TextureInfo>> {
        let loaded = self.level()?;
        let level = || {
            let areas = loaded
                .models
                .iter()
                .filter(|m| matches!(m.source, ModelSource::Area(_)));
            unique_textures(loaded, areas.flat_map(|m| m.model.textures()))
        };
        let models = defined_models(loaded);
        let from_models =
            || unique_textures(loaded, models.iter().flat_map(|(_, m)| m.model.textures()));
        Ok(match category {
            TextureCategory::All => [level(), from_models()].concat(),
            TextureCategory::Level => level(),
            TextureCategory::Models => from_models(),
            TextureCategory::Objects => {
                let used = used_model_ids(loaded);
                let objects = used
                    .iter()
                    .filter_map(|id| models.iter().find(|(known, _)| known == id))
                    .flat_map(|(_, m)| m.model.textures());
                unique_textures(loaded, objects)
            }
        })
    }

    pub fn texture_pixels(&self, texture: &TextureInfo) -> ServiceResult<Vec<u8>> {
        let loaded = self.level()?;
        loaded
            .models
            .iter()
            .flat_map(|m| m.model.textures())
            .find(|t| {
                (t.address, t.width, t.height) == (texture.address, texture.width, texture.height)
                    && t.texture_format() == Some(texture.format)
            })
            .map(|t| {
                let mut rgba = t.rgba.to_vec();
                if texture.format.is_intensity() {
                    rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0xFF);
                }
                rgba
            })
            .ok_or(ServiceError::TextureNotFound(texture.address))
    }

    pub fn other_textures(&self) -> ServiceResult<Vec<OtherTextureBlock>> {
        let loaded = self.level()?;
        let json = other_textures_json(self.region).filter(|_| !self.is_decomp());
        let Some(json) = json else {
            return Ok(Vec::new());
        };
        let blocks: serde_json::Value = serde_json::from_str(json)
            .map_err(|e| Quad64CoreError::InvalidData(format!("other textures list: {e}")))?;
        Ok(blocks["Blocks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| b.as_array())
            .map(|entries| self.other_texture_block(loaded, entries))
            .collect())
    }

    fn other_texture_block(
        &self,
        loaded: &LoadedLevel,
        entries: &[serde_json::Value],
    ) -> OtherTextureBlock {
        let area = loaded.current_area_id();
        let mut block = OtherTextureBlock {
            name: "Unknown".into(),
            textures: Vec::new(),
        };
        let mut script: Option<SegmentBanks> = None;
        for entry in entries {
            if let Some(name) = entry["Block Name"].as_str() {
                block.name = name.into();
                script = None;
            } else if let Some(address) =
                hex(&entry["UseSegmentAddressesFromLevelScriptStartingFrom"])
            {
                script = Some(self.script_segments(loaded, address));
            } else if let (Some(name), Some(address), Some(format), Some(width), Some(height)) = (
                entry["Name"].as_str(),
                hex(&entry["FromSegmentAddress"]),
                entry["Format"].as_str(),
                number(&entry["Width"]),
                number(&entry["Height"]),
            ) {
                let (banks, area) = match &script {
                    Some(banks) => (banks.with_rom(self.data()), None),
                    None => (loaded.banks.with_rom(self.data()), Some(area)),
                };
                let (segment, offset) = split_segmented(address);
                let data = banks
                    .data(segment, area)
                    .and_then(|d| d.get(offset as usize..))
                    .map_or_else(Vec::new, |d| d[..d.len().min(width * height * 4)].to_vec());
                block.textures.push(OtherTexture {
                    name: name.into(),
                    address,
                    rom_address: banks.resolve(address, area).ok(),
                    format: TextureFormat::from_name(format),
                    width,
                    height,
                    data,
                });
            }
        }
        block
    }

    fn script_segments(&self, loaded: &LoadedLevel, address: u32) -> SegmentBanks {
        let area = Some(loaded.current_area_id());
        let mut segments = ScriptSegments {
            rom: self.buffer.data(),
            banks: SegmentBanks::new(),
            commands: 0,
        };
        for segment in [0x15, 0x02] {
            if let Some(bank) = loaded.banks.bank(segment, area) {
                segments.banks.insert(segment, bank.clone(), None);
            }
        }
        let _ = segments.run(address, 0);
        segments.banks
    }

    pub fn import_other_texture(
        &mut self,
        texture: &OtherTexture,
        format: TextureFormat,
        rgba: &[u8],
    ) -> ServiceResult<()> {
        if format.is_ci() {
            return Err(ServiceError::UnsupportedTextureFormat(format.name()));
        }
        let address = texture
            .rom_address
            .ok_or(ServiceError::CompressedTexture(texture.address))?;
        let expected = texture.width * texture.height * 4;
        if rgba.len() != expected {
            return Err(ServiceError::TextureSize {
                expected,
                got: rgba.len(),
            });
        }
        let bytes = encode_texture(format, rgba)?;
        if bytes.len() > texture.data_size() {
            return Err(ServiceError::TextureOverflow {
                format: format.name(),
                needed: bytes.len(),
                available: texture.data_size(),
            });
        }
        self.write_patches(&[RomPatch { address, bytes }])
    }

    pub fn sky_background(&self) -> ServiceResult<SkyBackground> {
        let loaded = self.level()?;
        let mut sky = area_background(loaded, loaded.current_area_id(), self.region);
        sky.texture = sky_texture(self.segments()?, Some(loaded.current_area_id()));
        Ok(sky)
    }

    fn sky_texture(&self) -> ServiceResult<SkyTexture> {
        let area = self.current_area_id()?;
        sky_texture(self.segments()?, Some(area)).ok_or(ServiceError::NoBackground(area))
    }

    pub fn sky_pixels(&self) -> ServiceResult<Vec<u8>> {
        let area = Some(self.current_area_id()?);
        Ok(decode_sky(self.segments()?, area, &self.sky_texture()?)?)
    }

    pub fn import_sky(&mut self, rgba: &[u8]) -> ServiceResult<()> {
        let texture = self.sky_texture()?;
        if texture.rom_address.is_none() {
            return Err(ServiceError::CompressedTexture(texture.address));
        }
        let expected = texture.width * texture.height * 4;
        if rgba.len() != expected {
            return Err(ServiceError::TextureSize {
                expected,
                got: rgba.len(),
            });
        }
        let segments = self.segments()?;
        let area = Some(self.current_area_id()?);
        let patches = sky_tiles(segments, area, &texture)?
            .iter()
            .map(|tile| {
                Ok(RomPatch {
                    address: segments.resolve(tile.address, area)?,
                    bytes: encode_sky_tile(&texture, tile, rgba),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        self.write_patches(&patches)
    }

    fn editable_background(&self) -> ServiceResult<(SkyBackground, u32)> {
        let sky = self.sky_background()?;
        match sky.rom_address {
            Some(address) if sky.is_editable() => Ok((sky, address)),
            _ => Err(ServiceError::NoBackground(self.current_area_id()?)),
        }
    }

    pub fn set_sky_color(&mut self, color: [u8; 3], match_fog: bool) -> ServiceResult<()> {
        let (sky, address) = self.editable_background()?;
        let [r, g, b] = color.map(|c| c.min(31));
        let packed = ((r as u32) << 11) | ((g as u32) << 6) | ((b as u32) << 1) | 1;
        let mut bytes = (packed as u16).to_be_bytes().to_vec();
        bytes.extend([0; 4]);
        let mut patches = vec![RomPatch {
            address: address + 2,
            bytes,
        }];
        if match_fog {
            if !sky.fog_editable {
                return Err(ServiceError::ReadOnly);
            }
            let fog = SkyBackground::color_rgb8([r, g, b]);
            patches.extend(sky.fog_locations.iter().map(|location| RomPatch {
                address: location + 4,
                bytes: fog.to_vec(),
            }));
        }
        self.write_patches(&patches)
    }

    fn sky_draw_function(&self) -> ServiceResult<u32> {
        if !self.is_decomp() {
            return Ok(SKYBOX_DRAW_FUNCTION);
        }
        self.list_levels()
            .iter()
            .filter_map(|l| self.parse_level(l.level_id).ok())
            .flat_map(|l| l.models)
            .filter_map(|m| m.geo_layout.clone())
            .flat_map(|g| {
                let backgrounds = g.flatten().into_iter().map(|n| n.command.kind.clone());
                backgrounds.collect::<Vec<_>>()
            })
            .find_map(|kind| match kind {
                GeoCommandKind::Background { function, .. } if function != 0 => Some(function),
                _ => None,
            })
            .ok_or(ServiceError::NoSkyFunction)
    }

    pub fn use_sky_texture(&mut self) -> ServiceResult<()> {
        let (_, address) = self.editable_background()?;
        let texture = self.sky_texture()?;
        let mut bytes = SkyBackground::texture_id(&texture).to_be_bytes().to_vec();
        bytes.extend(self.sky_draw_function()?.to_be_bytes());
        self.write_patches(&[RomPatch {
            address: address + 2,
            bytes,
        }])
    }
}
