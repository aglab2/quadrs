mod hackersm64;
mod vanilla;

pub use hackersm64::HackerSm64;
pub use vanilla::Vanilla;

use crate::behavior::BehaviorCommandKind;
use crate::collision::CollisionTriangles;
use crate::descriptions::UNKNOWN;
use crate::geolayout::{GeoCommand, GeoCommandKind};
use crate::level::SpecialPreset;
use crate::levelscript::LevelScriptCommand;
use crate::rom::RomRegion;
use crate::segments::SegmentBanks;
use crate::service::ScriptKind;
use crate::transform::Transform;
use quad64_core::Result;
use std::fmt::Debug;

pub type DisplayListKey = (u32, Option<Transform>);

#[derive(Debug, Clone, Copy)]
pub struct SkyTilePosition {
    pub column: usize,
    pub row: usize,
    pub columns: usize,
}

pub trait Dialect: Debug + Sync {
    fn model_id(&self, model: u16) -> u16;
    fn standard_opcode(&self, _kind: ScriptKind, opcode: u8) -> Option<u8> {
        Some(opcode)
    }
    fn unknown_command_text(&self, _kind: ScriptKind, _opcode: u8) -> String {
        UNKNOWN.into()
    }
    fn unknown_compression(&self, segment: u8, start: u32) -> Result<()>;

    fn parse_level_command(&self, bytes: &[u8]) -> Result<LevelScriptCommand>;
    fn level_command_text(&self, bytes: &[u8]) -> Option<String>;

    fn geo_command_length(&self, bytes: &[u8]) -> usize;
    fn parse_geo_command(&self, bytes: &[u8]) -> Result<GeoCommand>;
    fn describe_geo_command(&self, command: &GeoCommand) -> String;
    fn geo_branch_ends(
        &self,
        store_return: u8,
        in_switch: bool,
        next_opcode: &dyn Fn() -> Result<u8>,
    ) -> Result<bool>;
    fn geo_transform(&self, kind: &GeoCommandKind) -> Option<Transform>;
    fn display_list_key(&self, address: u32, transform: Option<Transform>) -> DisplayListKey;

    fn behavior_command_length(&self, opcode: u8) -> usize;
    fn parse_behavior_command(&self, bytes: &[u8]) -> Result<BehaviorCommandKind>;
    fn behavior_ends(&self, kind: &BehaviorCommandKind) -> bool;
    fn follows_visited_behavior(&self) -> bool;

    fn special_preset_size(&self) -> usize;
    fn parse_special_preset(&self, entry: &[u8]) -> SpecialPreset;
    fn collision_surfaces(
        &self,
        data: &[u8],
        start: usize,
        vertex_count: usize,
    ) -> Result<(Vec<CollisionTriangles>, usize)>;

    fn is_end_cake(&self, region: RomRegion, level_id: u16, function: u32) -> bool;
    fn sky_tile_address(
        &self,
        banks: &SegmentBanks,
        area: Option<u8>,
        texture: u32,
        tile: SkyTilePosition,
    ) -> Result<u32>;

    fn group_bytes(&self, kind: ScriptKind, bytes: &[u8]) -> String;
}
