mod hackersm64;
mod vanilla;

pub use hackersm64::HackerSm64;
pub use vanilla::Vanilla;

use crate::behavior::{BehaviorCommandKind, BehaviorFormat};
use crate::collision::CollisionTriangles;
use crate::geolayout::{GeoCommandKind, GeoFormat};
use crate::level::SpecialPreset;
use crate::levelscript::LevelFormat;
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
    fn vanilla_opcode(&self, kind: ScriptKind, opcode: u8) -> Option<u8> {
        match kind {
            ScriptKind::LevelScript => self.level_format().vanilla_opcode(opcode),
            ScriptKind::GeoLayout => self.geo_format().vanilla_opcode(opcode),
            ScriptKind::Behavior => self.behavior_format().vanilla_opcode(opcode),
            ScriptKind::Fast3D => Some(opcode),
        }
    }
    fn unknown_compression(&self, segment: u8, start: u32) -> Result<()>;

    fn level_format(&self) -> &LevelFormat;

    fn geo_format(&self) -> &GeoFormat;
    fn geo_branch_ends(
        &self,
        store_return: u8,
        in_switch: bool,
        next_opcode: &dyn Fn() -> Result<u8>,
    ) -> Result<bool>;
    fn geo_transform(&self, kind: &GeoCommandKind) -> Option<Transform>;
    fn display_list_key(&self, address: u32, transform: Option<Transform>) -> DisplayListKey;

    fn behavior_format(&self) -> &BehaviorFormat;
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
