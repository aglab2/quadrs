use super::{Dialect, DisplayListKey, SkyTilePosition};
use crate::behavior::{BehaviorCommandKind, BehaviorFormat};
use crate::collision::CollisionTriangles;
use crate::decomp::ForkFormat;
use crate::floor_effect::FloorRules;
use crate::geolayout::{GeoCommandKind, GeoFormat};
use crate::level::{SpecialPreset, decomp_collision_surfaces};
use crate::levelscript::LevelFormat;
use crate::listing::{Layout, group_bytes_losslessly};
use crate::rom::RomRegion;
use crate::segments::SegmentBanks;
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
}

impl Dialect for HackerSm64 {
    fn model_id(&self, model: u16) -> u16 {
        model
    }

    fn unknown_compression(&self, segment: u8, start: u32) -> Result<()> {
        Err(Quad64CoreError::UnsupportedFormat(format!(
            "compression of segment 0x{segment:02X} at 0x{start:X}"
        )))
    }

    fn level_format(&self) -> &LevelFormat {
        &self.format.level
    }

    fn geo_format(&self) -> &GeoFormat {
        &self.format.geo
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

    fn behavior_format(&self) -> &BehaviorFormat {
        &self.format.behavior
    }

    fn behavior_ends(&self, kind: &BehaviorCommandKind) -> bool {
        use BehaviorCommandKind as K;
        !matches!(kind, K::EndRepeat) && (kind.ends_script() || matches!(kind, K::Deactivate))
    }

    fn follows_visited_behavior(&self) -> bool {
        false
    }

    fn five_acts_are_all(&self) -> bool {
        self.format.five_acts_are_all
    }

    fn floor_rules(&self) -> FloorRules {
        FloorRules::HACKERSM64
    }

    fn special_preset_size(&self) -> usize {
        self.format.special_preset_size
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

    fn group_bytes(&self, layouts: &[Layout], bytes: &[u8]) -> String {
        group_bytes_losslessly(layouts, bytes)
    }
}
