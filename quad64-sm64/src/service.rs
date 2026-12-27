use crate::behavior::naming::name_behaviors;
use crate::behavior::{BehaviorScript, parse_behavior_script};
use crate::combos::{BehaviorNames, ObjectCombos, undefined_combo_name};
use crate::courses::{LevelInfo, find_levels, level_ids};
use crate::descriptions::{
    LevelScriptDescriber, describe_f3dex2_command, describe_f3dex3_command,
    describe_fast3d_command, fast3d_layouts,
};
use crate::dialect::Dialect;
use crate::fast3d::{
    BuiltModel, DisplayList, Fast3DCommandKind, LevelModel, Microcode, ModelSource,
    parse_script_models,
};
use crate::floor_effect::FloorRules;
use crate::geolayout::{GeoLayout, GeoSource};
use crate::history::{Direction, EditHistory, EditPlace};
use crate::invisible_walls::WallScene;
use crate::level::{
    Area, Level, MacroObject, Object3D, ObjectData, SpecialObject, parse_level_from,
};
use crate::levelscript::{LevelScript, parse_level_script_with};
use crate::listing::{Listing, group_bytes, group_bytes_losslessly, plain_bytes};
use crate::mutation::{RomBuffer, RomPatch, RomWrite};
use crate::object_table::{KnownObject, ObjectCategory};
use crate::rom::{
    RomFormat, RomKind, RomRegion, detect_format, detect_kind, detect_region,
    normalize_to_big_endian,
};
use crate::segments::{SegmentBanks, Segments, split_segmented};
use crate::texture::{TextureFormat, decode_texture, encode_texture};
use crate::warps::{AreaWarps, InstantWarp, PaintingWarp, Warp, warps_from_script};
use quad64_core::Quad64CoreError;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Write as _};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

mod textures;

pub(crate) use textures::SKYBOX_TILE_BYTES;
pub use textures::{
    OtherTexture, OtherTextureBlock, SKYBOX_ADDRESS, SKYBOX_DRAW_FUNCTION, SkyBackground,
    SkyTexture, TextureCategory,
};

const ROM_HEADER_SIZE: usize = 0x40;
pub const UNRESOLVED_ROM_ADDRESS: u32 = 0xFFFF_FFFF;
pub const STARTUP_LEVEL: u16 = 0x10;
const LEVEL_IDS: std::ops::RangeInclusive<u16> = 0x04..=0x26;

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error(transparent)]
    Core(#[from] Quad64CoreError),
    #[error("The file could not be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("Level 0x{0:02X} could not be exported: {1}")]
    Export(u16, Box<ServiceError>),
    #[error("No level is loaded")]
    NoLevelLoaded,
    #[error("Level 0x{0:02X} has no area 0x{1:02X}")]
    UnknownArea(u16, u8),
    #[error("No areas found in level ID: 0x{0:X}")]
    NoAreas(u16),
    #[error("{0} does not exist")]
    ObjectNotFound(ObjectRef),
    #[error("{0} does not exist")]
    WarpNotFound(WarpRef),
    #[error("A {got} cannot replace a {expected}")]
    KindMismatch { expected: String, got: String },
    #[error("Compressed: needs an extended ROM")]
    ReadOnly,
    #[error("The ROM has no file yet. Use \"Save ROM as\" to choose one.")]
    NoPath,
    #[error("Compressed: needs an extended ROM")]
    CompressedTexture(u32),
    #[error("{0} texture importing is not supported")]
    UnsupportedTextureFormat(&'static str),
    #[error("The image does not have the size of the texture ({got} bytes instead of {expected})")]
    TextureSize { expected: usize, got: usize },
    #[error("{format} needs {needed} bytes, but the texture only has room for {available}")]
    TextureOverflow {
        format: &'static str,
        needed: usize,
        available: usize,
    },
    #[error("Texture 0x{0:08X} is not used by the loaded level")]
    TextureNotFound(u32),
    #[error("Area 0x{0:02X} has no editable background")]
    NoBackground(u8),
    #[error("No level of this ROM draws a background image")]
    NoSkyFunction,
    #[error("No script found for {0}")]
    ScriptNotFound(String),
}

pub type ServiceResult<T> = std::result::Result<T, ServiceError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomMetadata {
    pub path: Option<PathBuf>,
    pub format: RomFormat,
    pub region: RomRegion,
    pub kind: RomKind,
    pub internal_name: String,
    pub game_code: String,
    pub crc1: u32,
    pub crc2: u32,
    pub size: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectKind {
    Regular,
    Macro,
    Special,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ObjectRef {
    pub area_id: u8,
    pub kind: ObjectKind,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LevelObject {
    Regular(Object3D),
    Macro(MacroObject),
    Special(SpecialObject),
}

impl fmt::Display for ObjectKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Regular => "3D object",
            Self::Macro => "macro object",
            Self::Special => "special object",
        })
    }
}

impl fmt::Display for ObjectRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Area {} {} #{}", self.area_id, self.kind, self.index)
    }
}

impl fmt::Display for WarpKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Normal => "warp",
            Self::Painting => "painting warp",
            Self::Instant => "instant warp",
        })
    }
}

impl fmt::Display for WarpRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Area {} {} #{}", self.area_id, self.kind, self.index)
    }
}

impl LevelObject {
    pub fn kind(&self) -> ObjectKind {
        match self {
            Self::Regular(_) => ObjectKind::Regular,
            Self::Macro(_) => ObjectKind::Macro,
            Self::Special(_) => ObjectKind::Special,
        }
    }

    pub fn never_appears(&self) -> bool {
        self.kind() == ObjectKind::Regular && self.data().act_mask() == 0
    }

    pub fn address(&self) -> Option<u32> {
        match self {
            Self::Regular(o) => o.address,
            Self::Macro(o) => o.address,
            Self::Special(o) => o.address,
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.address().is_none()
    }

    pub fn data(&self) -> &ObjectData {
        match self {
            Self::Regular(o) => &o.data,
            Self::Macro(o) => &o.data,
            Self::Special(o) => &o.data,
        }
    }

    pub fn data_mut(&mut self) -> &mut ObjectData {
        match self {
            Self::Regular(o) => &mut o.data,
            Self::Macro(o) => &mut o.data,
            Self::Special(o) => &mut o.data,
        }
    }

    fn set_address(&mut self, address: Option<u32>) {
        match self {
            Self::Regular(o) => o.address = address,
            Self::Macro(o) => o.address = address,
            Self::Special(o) => o.address = address,
        }
    }

    fn patch(&self, rom: &[u8]) -> Option<RomPatch> {
        match self {
            Self::Regular(o) => o.patch(rom),
            Self::Macro(o) => o.patch(rom),
            Self::Special(o) => o.patch(rom),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectEntry {
    pub id: ObjectRef,
    pub object: LevelObject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WarpKind {
    Normal,
    Painting,
    Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WarpRef {
    pub area_id: u8,
    pub kind: WarpKind,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LevelWarp {
    Normal(Warp),
    Painting(PaintingWarp),
    Instant(InstantWarp),
}

impl LevelWarp {
    pub fn kind(&self) -> WarpKind {
        match self {
            Self::Normal(_) => WarpKind::Normal,
            Self::Painting(_) => WarpKind::Painting,
            Self::Instant(_) => WarpKind::Instant,
        }
    }

    pub fn address(&self) -> Option<u32> {
        match self {
            Self::Normal(w) => w.rom_address,
            Self::Painting(w) => w.rom_address,
            Self::Instant(w) => w.rom_address,
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.address().is_none()
    }

    fn set_address(&mut self, address: Option<u32>) {
        match self {
            Self::Normal(w) => w.rom_address = address,
            Self::Painting(w) => w.rom_address = address,
            Self::Instant(w) => w.rom_address = address,
        }
    }

    fn patch(&self, rom: &[u8]) -> Option<RomPatch> {
        match self {
            Self::Normal(w) => w.patch(rom),
            Self::Painting(w) => w.patch(rom),
            Self::Instant(w) => w.patch(rom),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarpEntry {
    pub id: WarpRef,
    pub warp: LevelWarp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureInfo {
    pub address: u32,
    pub rom_address: Option<u32>,
    pub format: TextureFormat,
    pub width: u32,
    pub height: u32,
}

impl TextureInfo {
    pub fn is_editable(&self) -> bool {
        self.rom_address.is_some() && !self.format.is_ci()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptKind {
    LevelScript,
    GeoLayout,
    Fast3D,
    Behavior,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DumpEntry {
    pub seg_address: u32,
    pub rom_address: Option<u32>,
    pub bytes: Vec<u8>,
    pub grouped_bytes: String,
    pub indent_change: i8,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptDump {
    pub kind: ScriptKind,
    pub entries: Vec<DumpEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DumpOptions {
    pub rom_address: bool,
    pub seg_address: bool,
    pub comments: bool,
    pub indent: bool,
    pub format: bool,
}

impl Default for DumpOptions {
    fn default() -> Self {
        Self {
            rom_address: true,
            seg_address: true,
            comments: true,
            indent: true,
            format: true,
        }
    }
}

fn fast3d_indent_change(opcode: u8) -> i8 {
    match opcode {
        0x06 => 1,
        0xB8 => -1,
        _ => 0,
    }
}

fn f3dex2_indent_change(opcode: u8) -> i8 {
    match opcode {
        0xDE => 1,
        0xDF => -1,
        _ => 0,
    }
}

impl DumpEntry {
    fn new(
        dialect: &dyn Dialect,
        listing: Listing,
        address: (u32, Option<u32>),
        bytes: Vec<u8>,
        description: String,
    ) -> Self {
        Self {
            seg_address: address.0,
            rom_address: address.1,
            grouped_bytes: dialect.group_bytes(listing.layouts, &bytes),
            indent_change: listing.indent,
            bytes,
            description,
        }
    }
}

impl ScriptDump {
    pub fn from_level_script(script: &LevelScript, dialect: &'static dyn Dialect) -> Self {
        let kind = ScriptKind::LevelScript;
        let mut describer = LevelScriptDescriber::new(script.level_id, dialect);
        let entries = script.flatten().into_iter().map(|n| {
            let bytes = n.command.to_bytes();
            let description = describer.describe(&bytes);
            let address = (n.seg_address, n.rom_address);
            let listing = dialect.level_format().listing(n.command.opcode());
            DumpEntry::new(dialect, listing, address, bytes, description)
        });
        Self {
            kind,
            entries: entries.collect(),
        }
    }

    pub fn from_geo_layout(layout: &GeoLayout, dialect: &dyn Dialect) -> Self {
        let kind = ScriptKind::GeoLayout;
        let entries = layout.flatten().into_iter().map(|n| {
            let description = dialect.geo_format().describe(&n.command);
            let address = (n.seg_address, n.rom_address);
            DumpEntry::new(
                dialect,
                dialect.geo_format().listing(n.command.opcode()),
                address,
                n.command.raw().to_vec(),
                description,
            )
        });
        Self {
            kind,
            entries: entries.collect(),
        }
    }

    pub fn from_display_list(display_list: &DisplayList) -> Self {
        let kind = ScriptKind::Fast3D;
        let entries = display_list.flatten().into_iter().map(|n| {
            let bytes = n.command.raw();
            let (description, grouped_bytes, indent_change) = match display_list.microcode {
                Microcode::Fast3D => (
                    describe_fast3d_command(bytes),
                    group_bytes(fast3d_layouts(bytes), bytes),
                    fast3d_indent_change(n.command.opcode()),
                ),
                Microcode::F3dex => (
                    describe_f3dex2_command(&n.command),
                    group_bytes_losslessly(fast3d_layouts(bytes), bytes),
                    fast3d_indent_change(n.command.opcode()),
                ),
                Microcode::F3dex2 => (
                    describe_f3dex2_command(&n.command),
                    group_bytes_losslessly(fast3d_layouts(bytes), bytes),
                    f3dex2_indent_change(n.command.opcode()),
                ),
                Microcode::F3dex3 => (
                    describe_f3dex3_command(&n.command),
                    group_bytes_losslessly(fast3d_layouts(bytes), bytes),
                    match n.command.kind {
                        Fast3DCommandKind::ContinueSnake { .. } => 0,
                        _ => f3dex2_indent_change(n.command.opcode()),
                    },
                ),
            };
            DumpEntry {
                seg_address: n.seg_address,
                rom_address: n.rom_address,
                bytes: bytes.to_vec(),
                grouped_bytes,
                indent_change,
                description,
            }
        });
        Self {
            kind,
            entries: entries.collect(),
        }
    }

    pub fn from_behavior(script: &BehaviorScript, dialect: &dyn Dialect) -> Self {
        let kind = ScriptKind::Behavior;
        let entries = script.commands.iter().map(|c| {
            let address = (c.seg_address, c.rom_address);
            let description = dialect.behavior_format().describe(&c.kind);
            let listing = dialect.behavior_format().listing(c.opcode());
            DumpEntry::new(dialect, listing, address, c.bytes.clone(), description)
        });
        Self {
            kind,
            entries: entries.collect(),
        }
    }

    pub fn render(&self, options: &DumpOptions) -> String {
        let mut out = String::new();
        let mut indent: isize = 0;
        for e in &self.entries {
            let rom = e.rom_address.unwrap_or(UNRESOLVED_ROM_ADDRESS);
            match (options.rom_address, options.seg_address) {
                (true, true) => {
                    let _ = write!(out, "[{rom:08X} / {:08X}] ", e.seg_address);
                }
                (true, false) => {
                    let _ = write!(out, "[{rom:08X}] ");
                }
                (false, true) => {
                    let _ = write!(out, "[{:08X}] ", e.seg_address);
                }
                (false, false) => {}
            }
            if options.indent {
                out.push_str(&"   ".repeat(indent.max(0) as usize));
                indent += e.indent_change as isize;
                if self.kind == ScriptKind::Fast3D {
                    indent = indent.max(0);
                }
            }
            if options.format {
                out.push_str(&e.grouped_bytes);
            } else {
                out.push_str(&plain_bytes(&e.bytes));
            }
            if options.comments {
                let _ = write!(out, "// {}", e.description);
            }
            out.push('\n');
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct LoadedLevel {
    pub level: Level,
    pub warps: Vec<AreaWarps>,
    pub models: Vec<Arc<LevelModel>>,
    built: Vec<BuiltModel>,
    pub banks: SegmentBanks,
    pub revision: u64,
}

impl LoadedLevel {
    pub fn objects(&self, area_id: u8) -> ServiceResult<Vec<ObjectEntry>> {
        let area = self
            .area(area_id)
            .ok_or(ServiceError::UnknownArea(self.level_id(), area_id))?;
        let entry = |kind, index, object| ObjectEntry {
            id: ObjectRef {
                area_id,
                kind,
                index,
            },
            object,
        };
        let regular = area
            .objects
            .iter()
            .enumerate()
            .map(|(i, o)| entry(ObjectKind::Regular, i, LevelObject::Regular(*o)));
        let macros = area
            .macro_objects
            .iter()
            .enumerate()
            .map(|(i, o)| entry(ObjectKind::Macro, i, LevelObject::Macro(*o)));
        let specials = area
            .special_objects
            .iter()
            .enumerate()
            .map(|(i, o)| entry(ObjectKind::Special, i, LevelObject::Special(*o)));
        Ok(regular.chain(macros).chain(specials).collect())
    }

    pub fn warps_in(&self, area_id: u8) -> ServiceResult<Vec<WarpEntry>> {
        if !self.has_area(area_id) {
            return Err(ServiceError::UnknownArea(self.level_id(), area_id));
        }
        let Some(a) = self.warps.iter().find(|w| w.area_id == area_id) else {
            return Ok(Vec::new());
        };
        let entry = |kind, index, warp| WarpEntry {
            id: WarpRef {
                area_id,
                kind,
                index,
            },
            warp,
        };
        let normal = a
            .warps
            .iter()
            .enumerate()
            .map(|(i, w)| entry(WarpKind::Normal, i, LevelWarp::Normal(*w)));
        let painting = a
            .painting_warps
            .iter()
            .enumerate()
            .map(|(i, w)| entry(WarpKind::Painting, i, LevelWarp::Painting(*w)));
        let instant = a
            .instant_warps
            .iter()
            .enumerate()
            .map(|(i, w)| entry(WarpKind::Instant, i, LevelWarp::Instant(*w)));
        Ok(normal.chain(painting).chain(instant).collect())
    }

    pub fn level_id(&self) -> u16 {
        self.level.level_id
    }

    pub fn current_area_id(&self) -> u8 {
        self.level.current_area_id as u8
    }

    pub fn area_ids(&self) -> Vec<u8> {
        self.level.areas.iter().map(|a| a.area_id).collect()
    }

    pub fn area(&self, area_id: u8) -> Option<&Area> {
        self.level.area(area_id as u16)
    }

    pub fn model(&self, source: GeoSource) -> Option<&LevelModel> {
        let mut models = self.models.iter().map(|m| &**m).rev();
        models.find(|m| match (source, m.source) {
            (GeoSource::Area(a), ModelSource::Area(b)) => a == b,
            (GeoSource::Model(a), ModelSource::GeoModel(b) | ModelSource::DisplayListModel(b)) => {
                a == b
            }
            _ => false,
        })
    }

    pub fn area_model(&self, area_id: u8) -> Option<&LevelModel> {
        self.model(GeoSource::Area(area_id))
    }

    fn has_area(&self, area_id: u8) -> bool {
        self.level.has_area(area_id as u16) || self.warps.iter().any(|w| w.area_id == area_id)
    }
}

static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

fn next_revision() -> u64 {
    NEXT_REVISION.fetch_add(1, Ordering::Relaxed)
}

pub struct RomSession {
    revision: u64,
    path: Option<PathBuf>,
    format: RomFormat,
    region: RomRegion,
    buffer: RomBuffer,
    base_banks: SegmentBanks,
    levels: Vec<LevelInfo>,
    startup_error: Option<String>,
    level: Option<LoadedLevel>,
    behavior_names: BehaviorNames,
    object_combos: ObjectCombos,
    history: EditHistory,
}

/// Hacks can leave a level without a script. Any other level leads through the same startup script.
pub(crate) fn load_startup_script(
    rom: &[u8],
    banks: &mut SegmentBanks,
) -> quad64_core::Result<LevelScript> {
    let (segment, offset) = split_segmented(banks.script_entry());
    let load = |level| -> quad64_core::Result<_> {
        let mut loaded = banks.clone();
        let script = parse_level_script_with(rom, &mut loaded, level, segment, offset)?;
        Ok((script, loaded))
    };
    let (script, loaded) = load(STARTUP_LEVEL).or_else(|error| {
        LEVEL_IDS
            .filter_map(|level| load(level).ok())
            .find(|(script, _)| !level_ids(script).is_empty())
            .ok_or(error)
    })?;
    *banks = loaded;
    Ok(script)
}

pub fn open_rom<P: AsRef<Path>>(path: P) -> ServiceResult<RomSession> {
    RomSession::open(path)
}

impl RomSession {
    pub fn open<P: AsRef<Path>>(path: P) -> ServiceResult<Self> {
        let path = path.as_ref();
        let mut session = Self::from_bytes(fs::read(path)?)?;
        session.path = Some(path.to_path_buf());
        Ok(session)
    }

    pub fn from_bytes(mut data: Vec<u8>) -> ServiceResult<Self> {
        if data.len() < ROM_HEADER_SIZE {
            return Err(Quad64CoreError::InvalidData(format!(
                "ROM too small: {} bytes; minimum {ROM_HEADER_SIZE} bytes required",
                data.len()
            ))
            .into());
        }
        let format = detect_format(&data)?;
        normalize_to_big_endian(&mut data, format);
        let region = detect_region(&data)?;
        let base_banks = SegmentBanks::for_rom_bytes(&data, region)?;
        let mut startup_banks = base_banks.clone();
        let startup = load_startup_script(&data, &mut startup_banks)
            .map(|script| find_levels(&data, region, &base_banks, &script));
        let startup_error = match &startup {
            Err(e) => Some(format!("the startup script cannot be read: {e}")),
            Ok(levels) if levels.is_empty() => Some("the startup script has no levels".into()),
            Ok(_) => None,
        };
        let levels = startup.unwrap_or_default();
        let (behavior_names, object_combos) = if base_banks.decomp().is_some() {
            (
                name_behaviors(&data, &startup_banks),
                ObjectCombos::default(),
            )
        } else {
            let names = BehaviorNames::bundled();
            let combos = ObjectCombos::bundled(region, &names);
            (names, combos)
        };
        Ok(Self {
            revision: next_revision(),
            path: None,
            format,
            region,
            buffer: RomBuffer::new(data),
            base_banks,
            levels,
            startup_error,
            level: None,
            behavior_names,
            object_combos,
            history: EditHistory::default(),
        })
    }

    pub fn metadata(&self) -> RomMetadata {
        let d = self.buffer.data();
        let be32 = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
        RomMetadata {
            path: self.path.clone(),
            format: self.format,
            region: self.region,
            kind: if self.is_decomp() {
                RomKind::Decomp
            } else {
                detect_kind(d)
            },
            internal_name: String::from_utf8_lossy(&d[0x20..0x34]).into_owned(),
            game_code: String::from_utf8_lossy(&d[0x3B..0x3F]).into_owned(),
            crc1: be32(0x10),
            crc2: be32(0x14),
            size: d.len(),
        }
    }

    /// Why there are no levels.
    pub fn startup_error(&self) -> Option<&str> {
        self.startup_error.as_deref()
    }

    pub fn floor_rules(&self) -> FloorRules {
        self.base_banks.dialect().floor_rules()
    }

    pub fn is_decomp(&self) -> bool {
        self.base_banks.decomp().is_some()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn data(&self) -> &[u8] {
        self.buffer.data()
    }

    pub fn is_dirty(&self) -> bool {
        self.buffer.is_dirty()
    }

    pub fn behavior_names(&self) -> &BehaviorNames {
        &self.behavior_names
    }

    pub fn known_object(&self, behavior: u32) -> Option<&'static KnownObject> {
        if self.is_decomp() {
            KnownObject::named(self.behavior_names.name(behavior)?)
        } else {
            KnownObject::at(behavior)
        }
    }

    pub fn object_category(&self, behavior: u32) -> ObjectCategory {
        self.known_object(behavior)
            .map_or(ObjectCategory::Other, |o| o.category)
    }

    pub fn object_name(&self, data: &ObjectData) -> ServiceResult<String> {
        Ok(self.name_in(self.level()?, data))
    }

    pub(crate) fn name_in(&self, loaded: &LoadedLevel, data: &ObjectData) -> String {
        loaded
            .find_combo(&self.object_combos, data.model_id, data.behavior)
            .map_or_else(
                || self.name_without_combo(data.model_id, data.behavior),
                |c| c.name.clone(),
            )
    }

    pub(crate) fn name_without_combo(&self, model_id: u16, behavior: u32) -> String {
        self.behavior_names.name(behavior).map_or_else(
            || undefined_combo_name(model_id, behavior),
            |name| match name.split_once(" (param") {
                Some((name, _)) if !self.is_decomp() => name.into(),
                _ => name.into(),
            },
        )
    }

    /// Hacks can put other code at the address of a retail behavior.
    pub fn is_name_guessed(&self, data: &ObjectData) -> bool {
        let is_known = || self.behavior_names.name(data.behavior).is_some();
        let has_combo = |level: &LoadedLevel| {
            level
                .find_combo(&self.object_combos, data.model_id, data.behavior)
                .is_some()
        };
        !self.is_decomp() && is_known() && self.level().is_ok_and(|level| !has_combo(level))
    }

    pub fn object_combos(&self) -> &ObjectCombos {
        &self.object_combos
    }

    pub fn load_object_combos<P: AsRef<Path>>(&mut self, path: P) -> ServiceResult<()> {
        self.object_combos = ObjectCombos::from_path(path, &self.behavior_names)?;
        self.revision = next_revision();
        Ok(())
    }

    pub fn save_object_combos<P: AsRef<Path>>(&self, path: P) -> ServiceResult<()> {
        let path = path.as_ref();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, self.object_combos.to_json_string()?)?;
        Ok(())
    }

    pub fn rename_object_combo(&mut self, data: &ObjectData, name: &str) -> ServiceResult<()> {
        let address = self.level()?.model_address(data.model_id).unwrap_or(0);
        self.object_combos.rename(
            &self.behavior_names,
            data.model_id,
            address,
            data.behavior,
            name,
        );
        self.revision = next_revision();
        Ok(())
    }

    pub fn list_levels(&self) -> &[LevelInfo] {
        &self.levels
    }

    pub(crate) fn warp_target(&self, level_id: u8) -> String {
        let level = self
            .levels
            .iter()
            .find(|l| l.level_id == u16::from(level_id));
        level.map_or_else(|| format!("Unknown (0x{level_id:02X})"), LevelInfo::label)
    }

    pub fn warp_name(&self, warp: &LevelWarp) -> String {
        let target = |id| self.warp_target(id);
        match warp {
            LevelWarp::Normal(w) => w.describe(&target(w.to_level)),
            LevelWarp::Painting(w) => w.describe(&target(w.to_level)),
            LevelWarp::Instant(w) => w.to_string(),
        }
    }

    pub fn load_level(&mut self, level_id: u16) -> ServiceResult<&LoadedLevel> {
        let loaded = self.parse_level(level_id)?;
        self.revision = next_revision();
        Ok(self.level.insert(loaded))
    }

    pub fn switch_level(&mut self, level_id: u16) -> ServiceResult<&LoadedLevel> {
        let loaded = self.parse_level(level_id)?;
        if loaded.level.areas.is_empty() {
            return Err(ServiceError::NoAreas(level_id));
        }
        self.revision = next_revision();
        Ok(self.level.insert(loaded))
    }

    pub(crate) fn parse_level(&self, level_id: u16) -> ServiceResult<LoadedLevel> {
        let rom = self.buffer.data();
        let tables = self.base_banks.preset_tables(self.region);
        let mut loaded = self.base_banks.clone();
        let level = parse_level_from(rom, tables, &mut loaded, level_id)?;
        let warps = warps_from_script(&level.script)?;
        let mut banks = self.base_banks.clone();
        banks.clear_level();
        let known = self.level.as_ref().map_or(&[][..], |l| &l.built);
        let built =
            parse_script_models(rom, &mut banks, &level.script, loaded.with_rom(rom), known)?;
        Ok(LoadedLevel {
            level,
            warps,
            models: built.iter().map(|b| b.model.clone()).collect(),
            built,
            banks,
            revision: next_revision(),
        })
    }

    pub fn level(&self) -> ServiceResult<&LoadedLevel> {
        self.level.as_ref().ok_or(ServiceError::NoLevelLoaded)
    }

    /// The segments of the loaded level.
    pub fn segments(&self) -> ServiceResult<Segments<'_>> {
        Ok(self.level()?.banks.with_rom(self.data()))
    }

    pub(super) fn apply(&mut self, patch: &RomPatch) -> ServiceResult<()> {
        self.buffer.apply(patch)?;
        if let Some(level) = &mut self.level {
            level.built.retain(|b| !b.is_from(&patch.range()));
        }
        Ok(())
    }

    fn apply_edit(&mut self, area_id: u8, patch: &RomPatch) -> ServiceResult<()> {
        let level_id = self.level()?.level_id();
        let place = EditPlace { level_id, area_id };
        self.history.record(place, self.buffer.data(), patch);
        self.apply(patch)
    }

    /// Object and warp edits up to this call are undone in one step.
    pub fn finish_edit(&mut self) {
        self.history.close();
    }

    pub fn can_undo(&self) -> bool {
        self.history.can(Direction::Undo)
    }

    pub fn can_redo(&self) -> bool {
        self.history.can(Direction::Redo)
    }

    /// Loads the level and area of the undone edit.
    pub fn undo(&mut self) -> ServiceResult<Option<EditPlace>> {
        self.step_history(Direction::Undo)
    }

    /// Loads the level and area of the repeated edit.
    pub fn redo(&mut self) -> ServiceResult<Option<EditPlace>> {
        self.step_history(Direction::Redo)
    }

    fn step_history(&mut self, direction: Direction) -> ServiceResult<Option<EditPlace>> {
        let Some((place, patches)) = self.history.step(direction) else {
            return Ok(None);
        };
        for patch in &patches {
            self.apply(patch)?;
        }
        self.load_level(place.level_id)?;
        self.load_area(place.area_id)?;
        Ok(Some(place))
    }

    fn level_mut(&mut self) -> ServiceResult<&mut LoadedLevel> {
        self.level.as_mut().ok_or(ServiceError::NoLevelLoaded)
    }

    pub fn load_area(&mut self, area_id: u8) -> ServiceResult<&Area> {
        let loaded = self.level_mut()?;
        let level_id = loaded.level.level_id;
        if !loaded.level.has_area(area_id as u16) {
            return Err(ServiceError::UnknownArea(level_id, area_id));
        }
        loaded.level.current_area_id = area_id as u16;
        loaded
            .level
            .current_area()
            .ok_or(ServiceError::UnknownArea(level_id, area_id))
    }

    pub fn current_area_id(&self) -> ServiceResult<u8> {
        Ok(self.level()?.current_area_id())
    }

    pub fn list_objects(&self, area_id: u8) -> ServiceResult<Vec<ObjectEntry>> {
        self.level()?.objects(area_id)
    }

    pub fn is_in_act(&self, object: &LevelObject, act: u8) -> bool {
        object.kind() != ObjectKind::Regular
            || object
                .data()
                .is_in_act(act, self.base_banks.dialect().five_acts_are_all())
    }

    pub fn wall_scene(&self, area_id: u8, act: Option<u8>) -> ServiceResult<WallScene> {
        let loaded = self.level()?;
        let area = loaded
            .area(area_id)
            .ok_or(ServiceError::UnknownArea(loaded.level_id(), area_id))?;
        Ok(WallScene::new(self.data(), &loaded.banks, area, act))
    }

    pub fn object(&self, id: ObjectRef) -> ServiceResult<LevelObject> {
        let loaded = self.level()?;
        let area = loaded
            .area(id.area_id)
            .ok_or(ServiceError::UnknownArea(loaded.level_id(), id.area_id))?;
        let found = match id.kind {
            ObjectKind::Regular => area.objects.get(id.index).map(|o| LevelObject::Regular(*o)),
            ObjectKind::Macro => area
                .macro_objects
                .get(id.index)
                .map(|o| LevelObject::Macro(*o)),
            ObjectKind::Special => area
                .special_objects
                .get(id.index)
                .map(|o| LevelObject::Special(*o)),
        };
        found.ok_or(ServiceError::ObjectNotFound(id))
    }

    pub fn edit_object(&mut self, id: ObjectRef, object: LevelObject) -> ServiceResult<()> {
        let current = self.object(id)?;
        if object.kind() != id.kind {
            return Err(ServiceError::KindMismatch {
                expected: id.kind.to_string(),
                got: object.kind().to_string(),
            });
        }
        if current.is_read_only() {
            return Err(ServiceError::ReadOnly);
        }
        if let LevelObject::Regular(o) = &object
            && !o.has_wide_model()
            && o.data.model_id > 0xFF
        {
            return Err(Quad64CoreError::InvalidData(format!(
                "model ID 0x{:X} does not fit into one byte",
                o.data.model_id
            ))
            .into());
        }
        let mut object = object;
        object.set_address(current.address());
        if let Some(p) = object.patch(self.buffer.data()) {
            self.apply_edit(id.area_id, &p)?;
            self.revision = next_revision();
        }
        let loaded = self.level_mut()?;
        let level_id = loaded.level_id();
        let area = loaded
            .level
            .area_mut(id.area_id as u16)
            .ok_or(ServiceError::UnknownArea(level_id, id.area_id))?;
        match object {
            LevelObject::Regular(o) => area.objects[id.index] = o,
            LevelObject::Macro(o) => area.macro_objects[id.index] = o,
            LevelObject::Special(o) => area.special_objects[id.index] = o,
        }
        Ok(())
    }

    pub fn list_warps(&self, area_id: u8) -> ServiceResult<Vec<WarpEntry>> {
        self.level()?.warps_in(area_id)
    }

    pub fn warp(&self, id: WarpRef) -> ServiceResult<LevelWarp> {
        let loaded = self.level()?;
        let a = loaded
            .warps
            .iter()
            .find(|w| w.area_id == id.area_id)
            .ok_or(ServiceError::WarpNotFound(id))?;
        let found = match id.kind {
            WarpKind::Normal => a.warps.get(id.index).map(|w| LevelWarp::Normal(*w)),
            WarpKind::Painting => a
                .painting_warps
                .get(id.index)
                .map(|w| LevelWarp::Painting(*w)),
            WarpKind::Instant => a
                .instant_warps
                .get(id.index)
                .map(|w| LevelWarp::Instant(*w)),
        };
        found.ok_or(ServiceError::WarpNotFound(id))
    }

    pub fn edit_warp(&mut self, id: WarpRef, warp: LevelWarp) -> ServiceResult<()> {
        let current = self.warp(id)?;
        if warp.kind() != id.kind {
            return Err(ServiceError::KindMismatch {
                expected: id.kind.to_string(),
                got: warp.kind().to_string(),
            });
        }
        if current.is_read_only() {
            return Err(ServiceError::ReadOnly);
        }
        if let LevelWarp::Instant(w) = &warp
            && !w.fits()
        {
            return Err(Quad64CoreError::InvalidData(
                "a teleport distance does not fit into 16 bits".into(),
            )
            .into());
        }
        let mut warp = warp;
        warp.set_address(current.address());
        if let Some(p) = warp.patch(self.buffer.data()) {
            self.apply_edit(id.area_id, &p)?;
            self.revision = next_revision();
        }
        let a = self
            .level_mut()?
            .warps
            .iter_mut()
            .find(|w| w.area_id == id.area_id)
            .ok_or(ServiceError::WarpNotFound(id))?;
        match warp {
            LevelWarp::Normal(w) => a.warps[id.index] = w,
            LevelWarp::Painting(w) => a.painting_warps[id.index] = w,
            LevelWarp::Instant(w) => a.instant_warps[id.index] = w,
        }
        Ok(())
    }

    pub fn level_textures(&self) -> ServiceResult<Vec<TextureInfo>> {
        let loaded = self.level()?;
        let models = loaded.models.iter();
        Ok(textures::unique_textures(
            loaded,
            models.flat_map(|m| m.model.textures()),
        ))
    }

    fn texture_banks(&self) -> (Segments<'_>, Option<u8>) {
        match &self.level {
            Some(l) => (l.banks.with_rom(self.data()), Some(l.current_area_id())),
            None => (self.base_banks.with_rom(self.data()), None),
        }
    }

    pub fn texture_decode(
        &self,
        address: u32,
        format: TextureFormat,
        width: usize,
        height: usize,
        palette: &[u16],
    ) -> ServiceResult<Vec<u8>> {
        let (banks, area) = self.texture_banks();
        let data = banks.read(address, format.data_size(width, height), area)?;
        Ok(decode_texture(format, data, width, height, palette)?)
    }

    pub fn texture_encode(
        &mut self,
        address: u32,
        format: TextureFormat,
        width: usize,
        height: usize,
        rgba: &[u8],
    ) -> ServiceResult<()> {
        if format.is_ci() {
            return Err(ServiceError::UnsupportedTextureFormat(format.name()));
        }
        let expected = width * height * 4;
        if rgba.len() != expected {
            return Err(ServiceError::TextureSize {
                expected,
                got: rgba.len(),
            });
        }
        let (banks, area) = self.texture_banks();
        let (segment, _) = split_segmented(address);
        if banks.is_compressed(segment, area) {
            return Err(ServiceError::CompressedTexture(address));
        }
        let rom_address = banks.resolve(address, area)?;
        let bytes = encode_texture(format, rgba)?;
        banks.read(address, bytes.len(), area)?;
        self.apply(&RomPatch {
            address: rom_address,
            bytes,
        })?;
        self.reload_models()
    }

    pub fn dump_levelscript(&self) -> ServiceResult<ScriptDump> {
        let loaded = self.level()?;
        Ok(ScriptDump::from_level_script(
            &loaded.level.script,
            loaded.banks.dialect(),
        ))
    }

    pub fn dump_geolayout(&self, source: GeoSource) -> ServiceResult<ScriptDump> {
        self.level()?
            .model(source)
            .and_then(|m| m.geo_layout.as_ref())
            .map(|g| ScriptDump::from_geo_layout(g, self.base_banks.dialect()))
            .ok_or_else(|| ServiceError::ScriptNotFound(format!("geo layout of {source:?}")))
    }

    pub fn fast3d_display_list_count(&self, source: GeoSource) -> ServiceResult<usize> {
        Ok(self
            .level()?
            .model(source)
            .map_or(0, |m| m.display_lists.len()))
    }

    pub fn dump_fast3d(&self, source: GeoSource, display_list: usize) -> ServiceResult<ScriptDump> {
        self.level()?
            .model(source)
            .and_then(|m| m.display_lists.get(display_list))
            .map(|d| ScriptDump::from_display_list(&d.display_list))
            .ok_or_else(|| {
                ServiceError::ScriptNotFound(format!("display list {display_list} of {source:?}"))
            })
    }

    pub fn dump_behavior(&self, address: u32) -> ServiceResult<ScriptDump> {
        let banks = self.segments()?;
        let script = parse_behavior_script(banks, address)?;
        Ok(ScriptDump::from_behavior(&script, banks.dialect()))
    }

    pub fn encoded(&self, format: RomFormat) -> Vec<u8> {
        self.buffer.encoded(format)
    }

    pub fn save(&mut self) -> ServiceResult<()> {
        let path = self.path.clone().ok_or(ServiceError::NoPath)?;
        let mut file = OpenOptions::new().write(true).open(&path)?;
        self.buffer.write_dirty_to(&mut file, self.format)?;
        Ok(())
    }

    pub fn save_as<P: AsRef<Path>>(&mut self, path: P, format: RomFormat) -> ServiceResult<()> {
        let path = path.as_ref();
        fs::write(path, self.buffer.encoded(format))?;
        self.buffer.clear_write_mask();
        self.format = format;
        self.path = Some(path.to_path_buf());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn only_models_of_edited_segments_are_built_again() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../_testing/ma-opt.z64");
        if !Path::new(path).exists() {
            return;
        }
        let mut session = RomSession::open(path).unwrap();
        session.load_level(0x09).unwrap();
        let textures = session.level_textures().unwrap();
        let texture = textures.iter().find(|t| t.is_editable()).unwrap();
        let before = session.level().unwrap().models.clone();
        let address = texture.rom_address.unwrap();
        let bytes = session.data()[address as usize..][..64].iter();
        let bytes = bytes.map(|b| !b).collect();
        session.apply(&RomPatch { address, bytes }).unwrap();
        let after = session.load_level(0x09).unwrap().models.clone();
        let mut fresh = RomSession::from_bytes(session.data().to_vec()).unwrap();
        assert!(after == fresh.load_level(0x09).unwrap().models);
        assert!(after != before);
        let known: HashSet<_> = before.iter().map(Arc::as_ptr).collect();
        assert!(after.iter().any(|m| known.contains(&Arc::as_ptr(m))));
    }

    fn sample_errors() -> Vec<ServiceError> {
        let object = ObjectRef {
            area_id: 1,
            kind: ObjectKind::Macro,
            index: 4,
        };
        let warp = WarpRef {
            area_id: 2,
            kind: WarpKind::Painting,
            index: 0,
        };
        let io = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let json = serde_json::from_str::<u8>("x").unwrap_err();
        let mut errors: Vec<ServiceError> = [
            Quad64CoreError::Io(io()),
            Quad64CoreError::InvalidData("zero-length command".into()),
            Quad64CoreError::UnsupportedFormat("ROM region code 0x41".into()),
            Quad64CoreError::OutOfBounds {
                offset: 0x1234,
                len: 8,
            },
            Quad64CoreError::UnmappedSegment { segment: 0x0E },
            Quad64CoreError::CompressedSegment { segment: 7 },
            Quad64CoreError::Json(json),
        ]
        .map(ServiceError::Core)
        .into();
        errors.extend([
            ServiceError::Io(io()),
            ServiceError::NoLevelLoaded,
            ServiceError::UnknownArea(9, 3),
            ServiceError::NoAreas(0x22),
            ServiceError::ObjectNotFound(object),
            ServiceError::WarpNotFound(warp),
            ServiceError::KindMismatch {
                expected: object.kind.to_string(),
                got: ObjectKind::Regular.to_string(),
            },
            ServiceError::ReadOnly,
            ServiceError::NoPath,
            ServiceError::CompressedTexture(0x0900_5800),
            ServiceError::UnsupportedTextureFormat("CI4"),
            ServiceError::TextureSize {
                expected: 4096,
                got: 16,
            },
            ServiceError::TextureOverflow {
                format: "RGBA32",
                needed: 4096,
                available: 2048,
            },
            ServiceError::TextureNotFound(0x0900_5800),
            ServiceError::NoBackground(1),
            ServiceError::ScriptNotFound("Fast3D".into()),
            ServiceError::NoSkyFunction,
            ServiceError::Export(9, Box::new(ServiceError::NoAreas(9))),
        ]);
        errors
    }

    fn variant(e: &ServiceError) -> usize {
        match e {
            ServiceError::Core(e) => match e {
                Quad64CoreError::Io(_) => 0,
                Quad64CoreError::InvalidData(_) => 1,
                Quad64CoreError::UnsupportedFormat(_) => 2,
                Quad64CoreError::OutOfBounds { .. } => 3,
                Quad64CoreError::UnmappedSegment { .. } => 4,
                Quad64CoreError::CompressedSegment { .. } => 5,
                Quad64CoreError::Json(_) => 6,
            },
            ServiceError::Io(_) => 7,
            ServiceError::NoLevelLoaded => 8,
            ServiceError::UnknownArea(..) => 9,
            ServiceError::NoAreas(_) => 10,
            ServiceError::ObjectNotFound(_) => 11,
            ServiceError::WarpNotFound(_) => 12,
            ServiceError::KindMismatch { .. } => 13,
            ServiceError::ReadOnly => 14,
            ServiceError::NoPath => 15,
            ServiceError::CompressedTexture(_) => 16,
            ServiceError::UnsupportedTextureFormat(_) => 17,
            ServiceError::TextureSize { .. } => 18,
            ServiceError::TextureOverflow { .. } => 19,
            ServiceError::TextureNotFound(_) => 20,
            ServiceError::NoBackground(_) => 21,
            ServiceError::ScriptNotFound(_) => 22,
            ServiceError::NoSkyFunction => 23,
            ServiceError::Export(..) => 24,
        }
    }

    #[test]
    fn every_error_has_a_readable_message() {
        let errors = sample_errors();
        let order: Vec<usize> = errors.iter().map(variant).collect();
        assert_eq!(order, (0..25).collect::<Vec<_>>());
        for e in &errors {
            let message = e.to_string();
            assert!(message.len() > 15, "{message:?}");
            assert!(!message.starts_with(char::is_lowercase), "{message:?}");
            assert!(!message.contains(['{', '}']), "{message:?}");
            assert!(!message.contains("Some("), "{message:?}");
        }
        assert_eq!(
            errors[11].to_string(),
            "Area 1 macro object #4 does not exist"
        );
        assert_eq!(
            errors[13].to_string(),
            "A 3D object cannot replace a macro object"
        );
    }

    #[test]
    fn rejects_bad_input_without_panicking() {
        assert!(matches!(
            RomSession::from_bytes(vec![0; 8]),
            Err(ServiceError::Core(Quad64CoreError::InvalidData(_)))
        ));
        assert!(matches!(
            RomSession::from_bytes(vec![0x12; 0x1000]),
            Err(ServiceError::Core(Quad64CoreError::UnsupportedFormat(_)))
        ));
        let mut header = vec![0u8; 0x1000];
        header[0] = 0x80;
        header[1] = 0x37;
        header[0x3E] = 0x45;
        assert!(RomSession::from_bytes(header).is_err());
        assert!(matches!(
            open_rom("/nonexistent/quad64/rom.z64"),
            Err(ServiceError::Io(_))
        ));
    }

    #[test]
    fn dump_render_follows_original_layout() {
        let dump = ScriptDump {
            kind: ScriptKind::GeoLayout,
            entries: vec![
                DumpEntry {
                    seg_address: 0x0E00_0000,
                    rom_address: Some(0x1234),
                    bytes: vec![0x04, 0x00, 0x00, 0x00],
                    grouped_bytes: "04 00 00 00 ".into(),
                    indent_change: 1,
                    description: "open".into(),
                },
                DumpEntry {
                    seg_address: 0x0E00_0004,
                    rom_address: None,
                    bytes: vec![0x05, 0x00, 0x00, 0x00],
                    grouped_bytes: "05 00 00 00 ".into(),
                    indent_change: -1,
                    description: "close".into(),
                },
                DumpEntry {
                    seg_address: 0x0E00_0008,
                    rom_address: Some(0x123C),
                    bytes: vec![0x01, 0x00, 0x00, 0x00],
                    grouped_bytes: "01 00 00 00 ".into(),
                    indent_change: 0,
                    description: "end".into(),
                },
            ],
        };
        let all = DumpOptions {
            rom_address: true,
            seg_address: true,
            comments: true,
            indent: true,
            format: true,
        };
        assert_eq!(
            dump.render(&all),
            "[00001234 / 0E000000] 04 00 00 00 // open\n\
             [FFFFFFFF / 0E000004]    05 00 00 00 // close\n\
             [0000123C / 0E000008] 01 00 00 00 // end\n"
        );
        let bare = DumpOptions {
            rom_address: false,
            seg_address: false,
            comments: false,
            indent: false,
            format: false,
        };
        assert_eq!(
            dump.render(&bare),
            "04 00 00 00 \n05 00 00 00 \n01 00 00 00 \n"
        );
    }
}
