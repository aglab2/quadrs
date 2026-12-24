use super::{Dialect, DisplayListKey, SkyTilePosition};
use crate::behavior::{BehaviorCommandKind, behavior_command_length, decode_behavior_command};
use crate::collision::CollisionTriangles;
use crate::descriptions::{describe_geo_command, format_command_bytes};
use crate::geolayout::{GeoCommand, GeoCommandKind, geo_command_length};
use crate::level::{SpecialPreset, collision_surfaces, collision_triangle_len};
use crate::levelscript::LevelScriptCommand;
use crate::rom::RomRegion;
use crate::segments::SegmentBanks;
use crate::service::{SKYBOX_TILE_BYTES, ScriptKind};
use crate::transform::Transform;
use quad64_core::Result;

const SPECIAL_PRESET_SIZE: usize = 8;
const END_CAKE_DRAW_FUNCTION_NA: u32 = 0x802D_28CC;

#[derive(Debug, Clone, Copy)]
pub struct Vanilla;

impl Dialect for Vanilla {
    fn model_id(&self, model: u16) -> u16 {
        model & 0xFF
    }

    fn unknown_compression(&self, _segment: u8, _start: u32) -> Result<()> {
        Ok(())
    }

    fn parse_level_command(&self, bytes: &[u8]) -> Result<LevelScriptCommand> {
        LevelScriptCommand::parse(bytes)
    }

    fn level_command_text(&self, _bytes: &[u8]) -> Option<String> {
        None
    }

    fn geo_command_length(&self, bytes: &[u8]) -> usize {
        geo_command_length(bytes[0])
    }

    fn parse_geo_command(&self, bytes: &[u8]) -> Result<GeoCommand> {
        GeoCommand::parse(bytes)
    }

    fn describe_geo_command(&self, command: &GeoCommand) -> String {
        describe_geo_command(command.raw())
    }

    fn geo_branch_ends(
        &self,
        store_return: u8,
        in_switch: bool,
        next_opcode: &dyn Fn() -> Result<u8>,
    ) -> Result<bool> {
        Ok(store_return == 0x01 && !in_switch && !matches!(next_opcode()?, 0x02 | 0x05))
    }

    fn geo_transform(&self, _kind: &GeoCommandKind) -> Option<Transform> {
        None
    }

    fn display_list_key(&self, address: u32, _transform: Option<Transform>) -> DisplayListKey {
        (address & 0x00FF_FFFF, None)
    }

    fn behavior_command_length(&self, opcode: u8) -> usize {
        behavior_command_length(opcode)
    }

    fn parse_behavior_command(&self, bytes: &[u8]) -> Result<BehaviorCommandKind> {
        decode_behavior_command(bytes)
    }

    fn behavior_ends(&self, kind: &BehaviorCommandKind) -> bool {
        kind.ends_script()
    }

    fn follows_visited_behavior(&self) -> bool {
        true
    }

    fn special_preset_size(&self) -> usize {
        SPECIAL_PRESET_SIZE
    }

    fn parse_special_preset(&self, entry: &[u8]) -> SpecialPreset {
        SpecialPreset::vanilla(entry)
    }

    fn collision_surfaces(
        &self,
        data: &[u8],
        start: usize,
        _vertex_count: usize,
    ) -> Result<(Vec<CollisionTriangles>, usize)> {
        collision_surfaces(data, start, collision_triangle_len)
    }

    fn is_end_cake(&self, region: RomRegion, _level_id: u16, function: u32) -> bool {
        region == RomRegion::NorthAmerica && function == END_CAKE_DRAW_FUNCTION_NA
    }

    fn sky_tile_address(
        &self,
        _banks: &SegmentBanks,
        _area: Option<u8>,
        texture: u32,
        tile: SkyTilePosition,
    ) -> Result<u32> {
        let index = tile.row * tile.columns + tile.column;
        Ok(texture + (index * SKYBOX_TILE_BYTES) as u32)
    }

    fn group_bytes(&self, kind: ScriptKind, bytes: &[u8]) -> String {
        format_command_bytes(kind, bytes, true)
    }
}
