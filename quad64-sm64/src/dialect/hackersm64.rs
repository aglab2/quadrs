use super::{Dialect, DisplayListKey, SkyTilePosition};
use crate::behavior::BehaviorCommandKind;
use crate::collision::CollisionTriangles;
use crate::commands::CommandTable;
use crate::decomp::ForkFormat;
use crate::descriptions::{
    UNKNOWN, decomp_level_text, describe_decomp_geo_command, describe_fork_geo_command,
    group_command_bytes_losslessly,
};
use crate::geolayout::{GeoCommand, GeoCommandKind};
use crate::level::{DECOMP_SPECIAL_PRESET_SIZE, SpecialPreset, decomp_collision_surfaces};
use crate::levelscript::LevelScriptCommand;
use crate::rom::RomRegion;
use crate::segments::SegmentBanks;
use crate::service::ScriptKind;
use crate::transform::Transform;
use quad64_core::{Quad64CoreError, Result};
use std::sync::{Mutex, PoisonError};

const END_CAKE_LEVEL: u16 = 0x19;
const SKYBOX_TABLE_COLUMNS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HackerSm64 {
    pub format: ForkFormat,
}

static DIALECTS: Mutex<Vec<&'static HackerSm64>> = Mutex::new(Vec::new());

impl HackerSm64 {
    pub fn with_format(format: &ForkFormat) -> &'static Self {
        let mut dialects = DIALECTS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = dialects.iter().find(|d| d.format == *format) {
            return known;
        }
        let added = Box::leak(Box::new(Self {
            format: format.clone(),
        }));
        dialects.push(added);
        added
    }

    fn commands(&self, kind: ScriptKind) -> Option<&CommandTable> {
        match kind {
            ScriptKind::LevelScript => Some(&self.format.level),
            ScriptKind::GeoLayout => Some(&self.format.geo.commands),
            ScriptKind::Behavior => Some(&self.format.behavior.commands),
            _ => None,
        }
    }
}

impl Dialect for HackerSm64 {
    fn model_id(&self, model: u16) -> u16 {
        model
    }

    fn standard_opcode(&self, kind: ScriptKind, opcode: u8) -> Option<u8> {
        self.commands(kind)
            .map_or(Some(opcode), |c| c.standard_opcode(opcode))
    }

    fn unknown_command_text(&self, kind: ScriptKind, opcode: u8) -> String {
        match self.commands(kind).and_then(|c| c.name(opcode)) {
            Some(name) => format!("{UNKNOWN} ({name})"),
            None => UNKNOWN.into(),
        }
    }

    fn unknown_compression(&self, segment: u8, start: u32) -> Result<()> {
        Err(Quad64CoreError::UnsupportedFormat(format!(
            "compression of segment 0x{segment:02X} at 0x{start:X}"
        )))
    }

    fn parse_level_command(&self, bytes: &[u8]) -> Result<LevelScriptCommand> {
        LevelScriptCommand::parse_decomp(bytes, &self.format.level)
    }

    fn level_command_text(&self, bytes: &[u8]) -> Option<String> {
        decomp_level_text(bytes)
    }

    fn geo_command_length(&self, bytes: &[u8]) -> usize {
        self.format.geo.command_length(bytes)
    }

    fn parse_geo_command(&self, bytes: &[u8]) -> Result<GeoCommand> {
        GeoCommand::parse_decomp(bytes, &self.format.geo)
    }

    fn describe_geo_command(&self, command: &GeoCommand) -> String {
        match self.format.geo.to_standard(command.raw()) {
            Some(standard) => describe_fork_geo_command(command, standard[0])
                .unwrap_or_else(|| describe_decomp_geo_command(&standard)),
            None => self.unknown_command_text(ScriptKind::GeoLayout, command.opcode()),
        }
    }

    fn geo_branch_ends(
        &self,
        store_return: u8,
        _in_switch: bool,
        _next_opcode: &dyn Fn() -> Result<u8>,
    ) -> Result<bool> {
        Ok(store_return == 0)
    }

    fn geo_transform(&self, kind: &GeoCommandKind) -> Option<Transform> {
        Some(kind.transform())
    }

    fn display_list_key(&self, address: u32, transform: Option<Transform>) -> DisplayListKey {
        (address, transform)
    }

    fn behavior_command_length(&self, opcode: u8) -> usize {
        self.format.behavior.command_length(opcode)
    }

    fn parse_behavior_command(&self, bytes: &[u8]) -> Result<BehaviorCommandKind> {
        self.format.behavior.decode(bytes)
    }

    fn behavior_ends(&self, kind: &BehaviorCommandKind) -> bool {
        use BehaviorCommandKind as K;
        !matches!(kind, K::EndRepeat) && (kind.ends_script() || matches!(kind, K::Deactivate))
    }

    fn follows_visited_behavior(&self) -> bool {
        false
    }

    fn special_preset_size(&self) -> usize {
        DECOMP_SPECIAL_PRESET_SIZE
    }

    fn parse_special_preset(&self, entry: &[u8]) -> SpecialPreset {
        SpecialPreset::decomp(entry)
    }

    fn collision_surfaces(
        &self,
        data: &[u8],
        start: usize,
        vertex_count: usize,
    ) -> Result<(Vec<CollisionTriangles>, usize)> {
        decomp_collision_surfaces(data, start, vertex_count)
    }

    fn is_end_cake(&self, _region: RomRegion, level_id: u16, _function: u32) -> bool {
        level_id == END_CAKE_LEVEL
    }

    fn sky_tile_address(
        &self,
        banks: &SegmentBanks,
        area: Option<u8>,
        texture: u32,
        tile: SkyTilePosition,
    ) -> Result<u32> {
        let entry = (tile.row * SKYBOX_TABLE_COLUMNS + tile.column) * 4;
        let b = banks.read(texture + entry as u32, 4, area)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn group_bytes(&self, kind: ScriptKind, bytes: &[u8]) -> String {
        group_command_bytes_losslessly(kind, bytes)
    }
}
