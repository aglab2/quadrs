use crate::collision::{CollisionMap, CollisionTriangles};
use crate::courses::level_ids;
use crate::dialect::Dialect;
use crate::levelscript::{
    CommandKind, CommandVisit, LevelScript, WIDE_OBJECT, parse_level_script_visit,
};
use crate::rom::{RomDescriptor, RomRegion};
use crate::segments::{SegmentBanks, split_segmented};
use crate::service::load_startup_script;
use quad64_core::{Quad64CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MACRO_PRESET_COUNT: usize = 366;
pub const MACRO_PRESET_FIRST_ID: u16 = 0x1F;
pub(crate) const DECOMP_SPECIAL_PRESET_SIZE: usize = 12;
pub(crate) const SHORT_SPECIAL_PRESET_SIZE: usize = 8;
const MACRO_END_ID: u16 = 0x1E;
const SPECIAL_TABLE_END: u8 = 0xFF;
const COLLISION_START: u16 = 0x0040;
const COLLISION_TRIANGLES_END: u16 = 0x0041;
const COLLISION_END: u16 = 0x0042;
const COLLISION_SPECIAL_OBJECTS: u16 = 0x0043;
const COLLISION_WATER_BOXES: u16 = 0x0044;
const WATER_BOX_SIZE: usize = 0xC;
const COLLISION_GROUP: GroupLayout = GroupLayout {
    kind_size: 2,
    header: 4,
};
const TAGGED_COLLISION_GROUP: GroupLayout = GroupLayout {
    kind_size: 2,
    header: 10,
};
const WIDE_COLLISION_GROUP: GroupLayout = GroupLayout {
    kind_size: 4,
    header: 6,
};
const MAX_COLLISION_STEPS: usize = 0x1_0000;

/// A group of triangles starts with its type and ends its header with their count.
#[derive(Debug, Clone, Copy)]
struct GroupLayout {
    kind_size: usize,
    header: usize,
}

impl GroupLayout {
    /// The upper bits of a 32-bit type are properties of the surface.
    fn kind(self, data: &[u8], at: usize) -> Result<u16> {
        if self.kind_size == 2 {
            return be16_at(data, at);
        }
        let low = be16_at(data, at + 2)?;
        let is_command = be16_at(data, at)? == 0 && low == COLLISION_TRIANGLES_END;
        Ok(if is_command { low } else { low & 0xFF })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetTables {
    pub macro_table: u32,
    pub macro_count: usize,
    pub special_table: Option<u32>,
}

impl PresetTables {
    pub fn for_region(region: RomRegion) -> Self {
        let (macro_table, special_table) = match region {
            RomRegion::NorthAmerica => (0xEC7E0, 0xED350),
            RomRegion::Europe => (0xBD590, 0xBE100),
            RomRegion::Japan => (0xEB6D0, 0xEC240),
            RomRegion::JapanShindou => (0xC8D60, 0xC98D0),
            RomRegion::IQue => (0xCB220, 0xCBD90),
        };
        Self {
            macro_table,
            macro_count: MACRO_PRESET_COUNT,
            special_table: Some(special_table),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ObjectFlags(pub u32);

impl ObjectFlags {
    pub const NONE: Self = Self(0);
    pub const POSITION_X: Self = Self(0x1);
    pub const POSITION_Y: Self = Self(0x2);
    pub const POSITION_Z: Self = Self(0x4);
    pub const ROTATION_X: Self = Self(0x8);
    pub const ROTATION_Y: Self = Self(0x10);
    pub const ROTATION_Z: Self = Self(0x20);
    pub const ACT1: Self = Self(0x40);
    pub const ACT2: Self = Self(0x80);
    pub const ACT3: Self = Self(0x100);
    pub const ACT4: Self = Self(0x200);
    pub const ACT5: Self = Self(0x400);
    pub const ACT6: Self = Self(0x800);
    pub const ALL_ACTS: Self = Self(0x1000);
    pub const BPARAM_1: Self = Self(0x2000);
    pub const BPARAM_2: Self = Self(0x4000);
    pub const BPARAM_3: Self = Self(0x8000);
    pub const BPARAM_4: Self = Self(0x10000);
    pub const ALL_FLAGS: Self = Self(0x1FFFF);
    pub const ACTS_1_TO_6: Self = Self(0xFC0);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for ObjectFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectSource {
    Cmd24,
    Cmd39,
    Cmd2E8,
    Cmd2E10,
    Cmd2E12,
}

pub const FIVE_ACTS: u8 = 0x1F;
pub const ALL_ACTS: u8 = 0x3F;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ObjectData {
    pub model_id: u16,
    pub behavior: u32,
    pub behavior_params: [u8; 4],
    pub all_acts: bool,
    pub acts: [bool; 6],
    pub position: [i16; 3],
    pub rotation: [i16; 3],
}

impl ObjectData {
    pub fn act_mask(&self) -> u8 {
        self.acts
            .iter()
            .enumerate()
            .filter(|(_, a)| **a)
            .fold(0, |m, (i, _)| m | (1 << i))
    }

    pub fn is_in_act(&self, act: u8, five_acts_are_all: bool) -> bool {
        match self.act_mask() {
            ALL_ACTS => true,
            FIVE_ACTS => five_acts_are_all || act < 6,
            mask => (1..=6).contains(&act) && mask & (1 << (act - 1)) != 0,
        }
    }

    pub fn set_act_mask(&mut self, mask: u8) {
        self.all_acts = mask == FIVE_ACTS;
        for (i, a) in self.acts.iter_mut().enumerate() {
            *a = mask & (1 << i) != 0;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Object3D {
    pub address: Option<u32>,
    pub length: u8,
    pub data: ObjectData,
}

impl Object3D {
    pub fn has_wide_model(&self) -> bool {
        self.length as usize >= WIDE_OBJECT
    }

    pub fn source(&self) -> ObjectSource {
        ObjectSource::Cmd24
    }

    pub fn is_read_only(&self) -> bool {
        self.address.is_none()
    }

    pub fn hidden_flags(&self) -> ObjectFlags {
        if self.data.all_acts {
            ObjectFlags::ACTS_1_TO_6
        } else {
            ObjectFlags::NONE
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroObject {
    pub address: Option<u32>,
    pub preset_id: u16,
    pub data: ObjectData,
}

impl MacroObject {
    pub fn source(&self) -> ObjectSource {
        ObjectSource::Cmd39
    }

    pub fn is_read_only(&self) -> bool {
        self.address.is_none()
    }

    pub fn hidden_flags(&self) -> ObjectFlags {
        ObjectFlags::ROTATION_X
            | ObjectFlags::ROTATION_Z
            | ObjectFlags::BPARAM_3
            | ObjectFlags::BPARAM_4
            | ObjectFlags::ACTS_1_TO_6
            | ObjectFlags::ALL_ACTS
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecialObject {
    pub address: Option<u32>,
    pub preset_id: u16,
    pub length: u8,
    pub data: ObjectData,
}

impl SpecialObject {
    pub fn source(&self) -> ObjectSource {
        match self.length {
            12 => ObjectSource::Cmd2E12,
            10 => ObjectSource::Cmd2E10,
            _ => ObjectSource::Cmd2E8,
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.address.is_none()
    }

    pub fn hidden_flags(&self) -> ObjectFlags {
        let base = ObjectFlags::ROTATION_X
            | ObjectFlags::ROTATION_Z
            | ObjectFlags::BPARAM_3
            | ObjectFlags::BPARAM_4
            | ObjectFlags::ACTS_1_TO_6
            | ObjectFlags::ALL_ACTS;
        match self.source() {
            ObjectSource::Cmd2E12 => base,
            ObjectSource::Cmd2E10 => base | ObjectFlags::BPARAM_1 | ObjectFlags::BPARAM_2,
            _ => base | ObjectFlags::BPARAM_1 | ObjectFlags::BPARAM_2 | ObjectFlags::ROTATION_Y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetMacroEntry {
    pub preset_id: u16,
    pub model_id: u16,
    pub behavior: u32,
    pub behavior_param1: u8,
    pub behavior_param2: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub area_id: u8,
    pub geo_layout: u32,
    #[serde(default)]
    pub terrain_type: u16,
    pub objects: Vec<Object3D>,
    pub macro_objects: Vec<MacroObject>,
    pub special_objects: Vec<SpecialObject>,
    pub collision: CollisionMap,
    #[serde(default)]
    pub water_boxes: Vec<WaterBox>,
}

/// Where Mario swims, breathes gas or sees mist. What is drawn there has its own outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaterBox {
    pub id: i16,
    pub corners: [[i16; 2]; 2],
    pub height: i16,
}

impl WaterBox {
    fn parse(raw: &[u8]) -> Self {
        let [id, x1, z1, x2, z2, height] = [0, 2, 4, 6, 8, 10].map(|at| be16(raw, at) as i16);
        Self {
            id,
            corners: [[x1, z1], [x2, z2]],
            height,
        }
    }
}

impl Area {
    pub fn new(area_id: u8, geo_layout: u32) -> Self {
        Self {
            area_id,
            geo_layout,
            terrain_type: 0,
            objects: Vec::new(),
            macro_objects: Vec::new(),
            special_objects: Vec::new(),
            collision: CollisionMap::default(),
            water_boxes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Level {
    pub level_id: u16,
    pub current_area_id: u16,
    pub areas: Vec<Area>,
    pub macro_object_presets: Vec<PresetMacroEntry>,
    pub special_object_presets_8: Vec<PresetMacroEntry>,
    pub special_object_presets_10: Vec<PresetMacroEntry>,
    pub special_object_presets_12: Vec<PresetMacroEntry>,
    pub script: LevelScript,
}

impl Level {
    pub fn has_area(&self, area_id: u16) -> bool {
        self.areas.iter().any(|a| a.area_id as u16 == area_id)
    }

    pub fn area(&self, area_id: u16) -> Option<&Area> {
        self.areas.iter().find(|a| a.area_id as u16 == area_id)
    }

    pub fn area_mut(&mut self, area_id: u16) -> Option<&mut Area> {
        self.areas.iter_mut().find(|a| a.area_id as u16 == area_id)
    }

    pub fn current_area(&self) -> Option<&Area> {
        current_index(&self.areas, self.current_area_id).map(|i| &self.areas[i])
    }

    pub fn current_area_mut(&mut self) -> Option<&mut Area> {
        current_index(&self.areas, self.current_area_id).map(|i| &mut self.areas[i])
    }

    pub fn model_ids_used_by_objects(&self) -> BTreeSet<u16> {
        self.areas
            .iter()
            .flat_map(|a| {
                a.objects
                    .iter()
                    .map(|o| o.data.model_id)
                    .chain(a.macro_objects.iter().map(|o| o.data.model_id))
                    .chain(a.special_objects.iter().map(|o| o.data.model_id))
            })
            .filter(|m| *m > 0)
            .collect()
    }
}

fn current_index(areas: &[Area], current: u16) -> Option<usize> {
    if areas.is_empty() {
        return None;
    }
    Some(
        areas
            .iter()
            .position(|a| a.area_id as u16 == current)
            .unwrap_or(0),
    )
}

pub fn macro_presets(rom: &[u8], tables: PresetTables) -> Result<Vec<PresetMacroEntry>> {
    (0..tables.macro_count)
        .map(|i| {
            let o = tables.macro_table as usize + i * 8;
            let e = slice(rom, o, 8)?;
            Ok(PresetMacroEntry {
                preset_id: MACRO_PRESET_FIRST_ID + i as u16,
                model_id: be16(e, 4),
                behavior: be32(e, 0),
                behavior_param1: e[6],
                behavior_param2: e[7],
            })
        })
        .collect()
}

pub fn special_object_length(preset_id: u16) -> u8 {
    match preset_id {
        0x65..=0x78 => 10,
        0x79..=0x7D => 8,
        0x7E..=0x82 => 10,
        0x89..=0x8D => 10,
        0x83..=0x88 => 12,
        0x40 => 10,
        0x64 => 12,
        0xC0 => 8,
        0xE0 | 0xCD => 12,
        0x00 => 10,
        _ => 8,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpecialPreset {
    pub length: Option<u8>,
    pub model_id: u16,
    pub behavior: u32,
    pub behavior_params: [u8; 2],
}

impl SpecialPreset {
    pub(crate) fn vanilla(e: &[u8]) -> Self {
        Self {
            length: None,
            model_id: e[3] as u16,
            behavior: be32(e, 4),
            behavior_params: [e[1], e[2]],
        }
    }

    pub(crate) fn decomp(e: &[u8]) -> Self {
        let (length, param) = match e[1] {
            1 => (10, 0),
            2 => (12, 0),
            3 => (14, 0),
            4 => (10, e[2]),
            _ => (8, 0),
        };
        let (model_id, behavior) = if e.len() == SHORT_SPECIAL_PRESET_SIZE {
            (e[3] as u16, be32(e, 4))
        } else {
            (be16(e, 4), be32(e, 8))
        };
        Self {
            length: Some(length),
            model_id,
            behavior,
            behavior_params: [0, param],
        }
    }
}

pub fn special_preset_entry(
    rom: &[u8],
    dialect: &dyn Dialect,
    special_table: Option<u32>,
    preset_id: u8,
) -> Result<SpecialPreset> {
    let stride = dialect.special_preset_size();
    let Some(table) = special_table else {
        return Ok(SpecialPreset::default());
    };
    let mut o = table as usize;
    loop {
        let got = *rom
            .get(o)
            .ok_or(Quad64CoreError::OutOfBounds { offset: o, len: 1 })?;
        if got == SPECIAL_TABLE_END {
            return Ok(SpecialPreset::default());
        }
        if got == preset_id {
            let entry = slice(rom, o, stride)?;
            return Ok(dialect.parse_special_preset(entry));
        }
        o += stride;
    }
}

pub(crate) fn collision_triangle_len(kind: u16) -> usize {
    match kind {
        0x0E | 0x24 | 0x25 | 0x27 | 0x2C | 0x2D | 0x40 => 8,
        _ => 6,
    }
}

pub(crate) fn decomp_collision_surfaces(
    data: &[u8],
    start: usize,
    vertex_count: usize,
) -> Result<(Vec<CollisionTriangles>, usize)> {
    let plausible = |(surfaces, end): &(Vec<CollisionTriangles>, usize)| {
        surfaces
            .iter()
            .flat_map(|s| s.indices.iter().flatten())
            .all(|i| (*i as usize) < vertex_count)
            && be16_at(data, *end).is_ok_and(|next| {
                matches!(
                    next,
                    COLLISION_TRIANGLES_END
                        | COLLISION_END
                        | COLLISION_SPECIAL_OBJECTS
                        | COLLISION_WATER_BOXES
                )
            })
    };
    let unused_forces_are_zero = |surfaces: &[CollisionTriangles]| {
        let mut at = start;
        surfaces.iter().all(|s| {
            let first = at + 4;
            at = first + s.indices.len() * 8;
            collision_triangle_len(s.kind) == 8
                || (first..at)
                    .step_by(8)
                    .all(|t| be16_at(data, t + 6).is_ok_and(|force| force == 0))
        })
    };
    let forced = collision_surfaces(data, start, |_| 8)
        .ok()
        .filter(plausible);
    if let Some(found) = forced
        .as_ref()
        .filter(|(surfaces, _)| unused_forces_are_zero(surfaces))
    {
        return Ok(found.clone());
    }
    match (
        collision_surfaces(data, start, collision_triangle_len),
        forced,
    ) {
        (Ok(standard), Some(_)) if plausible(&standard) => Ok(standard),
        (_, Some(forced)) => Ok(forced),
        (Ok(standard), None) if plausible(&standard) => Ok(standard),
        (standard, None) => {
            let tagged = || {
                collision_groups(data, start, TAGGED_COLLISION_GROUP, |_| 8)
                    .ok()
                    .filter(plausible)
            };
            renumbered_collision_surfaces(data, start, vertex_count, COLLISION_GROUP)
                .or_else(tagged)
                .map_or(standard, Ok)
        }
    }
}

/// Hacks that renumber the surface types have a force in the triangles of other types. The type of a group
/// decides the size of its triangles, so only some sizes lead from group to group up to the end.
fn renumbered_collision_surfaces(
    data: &[u8],
    start: usize,
    vertex_count: usize,
    layout: GroupLayout,
) -> Option<(Vec<CollisionTriangles>, usize)> {
    let mut lengths = BTreeMap::new();
    let mut budget = MAX_COLLISION_STEPS;
    if !find_triangle_lengths(data, start, vertex_count, layout, &mut lengths, &mut budget) {
        return None;
    }
    let length = |kind| lengths.get(&kind).copied().unwrap_or(6);
    collision_groups(data, start, layout, length).ok()
}

/// Without a preset table the lengths have to be guessed. The right ones lead to the next command.
fn after_unknown_special_objects(
    data: &[u8],
    start: usize,
    count: usize,
    command_padding: usize,
) -> usize {
    let fixed = |length| start + count * length;
    let by_retail_type = (0..count).try_fold(start, |at, _| {
        let length = special_object_length(be16_at(data, at).ok()?);
        Some(at + usize::from(length))
    });
    let is_command = |at: &usize| {
        be16_at(data, at + command_padding)
            .is_ok_and(|c| (COLLISION_END..=COLLISION_WATER_BOXES).contains(&c))
    };
    by_retail_type
        .into_iter()
        .chain([0xC, 0xA, 0x8].map(fixed))
        .find(is_command)
        .unwrap_or(fixed(0xC))
}

fn find_triangle_lengths(
    data: &[u8],
    at: usize,
    vertex_count: usize,
    layout: GroupLayout,
    lengths: &mut BTreeMap<u16, usize>,
    budget: &mut usize,
) -> bool {
    let Some(left) = budget.checked_sub(1) else {
        return false;
    };
    *budget = left;
    let half = |at| be16_at(data, at).ok();
    let Ok(kind) = layout.kind(data, at) else {
        return false;
    };
    if kind == COLLISION_TRIANGLES_END {
        return half(at + layout.kind_size * 2 - 2).is_some_and(|next| {
            matches!(
                next,
                COLLISION_END | COLLISION_SPECIAL_OBJECTS | COLLISION_WATER_BOXES
            )
        });
    }
    let first = at + layout.header;
    let Some(count) = half(first - 2) else {
        return false;
    };
    let is_vertex = |at| half(at).is_some_and(|i| usize::from(i) < vertex_count);
    let known = lengths.get(&kind).copied();
    for length in [6, 8].into_iter().filter(|l| known.is_none_or(|k| k == *l)) {
        let end = first + usize::from(count) * length;
        let mut triangles = (first..end).step_by(length);
        if count == 0 || !triangles.all(|t| (0..3).all(|i| is_vertex(t + i * 2))) {
            continue;
        }
        lengths.insert(kind, length);
        if find_triangle_lengths(data, end, vertex_count, layout, lengths, budget) {
            return true;
        }
        if known.is_none() {
            lengths.remove(&kind);
        }
    }
    false
}

pub(crate) fn collision_surfaces(
    data: &[u8],
    at: usize,
    triangle_len: impl Fn(u16) -> usize,
) -> Result<(Vec<CollisionTriangles>, usize)> {
    collision_groups(data, at, COLLISION_GROUP, triangle_len)
}

fn collision_groups(
    data: &[u8],
    mut at: usize,
    layout: GroupLayout,
    triangle_len: impl Fn(u16) -> usize,
) -> Result<(Vec<CollisionTriangles>, usize)> {
    let mut surfaces = Vec::new();
    loop {
        let kind = layout.kind(data, at)?;
        if kind == COLLISION_TRIANGLES_END {
            return Ok((surfaces, at + layout.kind_size));
        }
        let count = be16_at(data, at + layout.header - 2)? as usize;
        at += layout.header;
        let mut indices = Vec::with_capacity(count);
        for _ in 0..count {
            let raw = slice(data, at, 6)?;
            indices.push([be16(raw, 0), be16(raw, 2), be16(raw, 4)]);
            at += triangle_len(kind);
        }
        surfaces.push(CollisionTriangles { kind, indices });
    }
}

pub fn parse_level(rom: &RomDescriptor, banks: &mut SegmentBanks, level_id: u16) -> Result<Level> {
    parse_level_from(&rom.data, banks.preset_tables(rom.region), banks, level_id)
}

pub fn parse_level_from(
    rom: &[u8],
    tables: PresetTables,
    banks: &mut SegmentBanks,
    level_id: u16,
) -> Result<Level> {
    banks.clear_level();
    let mut builder = Builder {
        rom,
        tables,
        areas: Vec::new(),
        current_area_id: 1,
        presets_8: Vec::new(),
        presets_10: Vec::new(),
        presets_12: Vec::new(),
    };
    let (segment, offset) = split_segmented(banks.script_entry());
    let script = parse_level_script_visit(rom, banks, level_id, segment, offset, &mut |v| {
        builder.visit(v)
    })?;
    let current_area_id = builder
        .areas
        .first()
        .map_or(builder.current_area_id, |a| a.area_id as u16);
    Ok(Level {
        level_id,
        current_area_id,
        macro_object_presets: macro_presets(rom, tables)?,
        areas: builder.areas,
        special_object_presets_8: builder.presets_8,
        special_object_presets_10: builder.presets_10,
        special_object_presets_12: builder.presets_12,
        script,
    })
}

pub fn parse_all_levels(rom: &RomDescriptor) -> Result<Vec<Level>> {
    let mut banks = SegmentBanks::for_rom(rom)?;
    let startup = load_startup_script(&rom.data, &mut banks.clone())?;
    level_ids(&startup)
        .into_iter()
        .map(|id| parse_level(rom, &mut banks, id))
        .collect()
}

struct Builder<'a> {
    rom: &'a [u8],
    tables: PresetTables,
    areas: Vec<Area>,
    current_area_id: u16,
    presets_8: Vec<PresetMacroEntry>,
    presets_10: Vec<PresetMacroEntry>,
    presets_12: Vec<PresetMacroEntry>,
}

impl Builder<'_> {
    fn current(&mut self, seg_address: u32) -> Result<&mut Area> {
        let i = current_index(&self.areas, self.current_area_id).ok_or_else(|| {
            Quad64CoreError::InvalidData(format!(
                "object command at 0x{seg_address:08X} outside of any area"
            ))
        })?;
        Ok(&mut self.areas[i])
    }

    fn visit(&mut self, v: CommandVisit) -> Result<()> {
        match &v.command.kind {
            CommandKind::Area { area, geo_layout } => {
                self.areas.push(Area::new(*area, *geo_layout));
                self.current_area_id = *area as u16;
            }
            CommandKind::Object {
                acts,
                model,
                position,
                rotation,
                behavior_params,
                behavior,
            } => {
                let (seg, off) = split_segmented(v.seg_address);
                let mut data = ObjectData {
                    model_id: *model,
                    behavior: *behavior,
                    behavior_params: *behavior_params,
                    position: *position,
                    rotation: *rotation,
                    ..ObjectData::default()
                };
                data.set_act_mask(*acts);
                let address = v.banks.resolve_parts(seg, off, v.area).ok();
                self.current(v.seg_address)?.objects.push(Object3D {
                    address,
                    length: v.command.len() as u8,
                    data,
                });
            }
            CommandKind::TerrainType { terrain } => {
                self.current(v.seg_address)?.terrain_type = *terrain;
            }
            CommandKind::MacroObjects { address } if self.tables.macro_count > 0 => {
                self.macro_objects(&v, *address)?
            }
            CommandKind::Terrain { address } if *address != 0 => {
                self.special_objects(&v, *address)?
            }
            _ => {}
        }
        Ok(())
    }

    fn macro_objects(&mut self, v: &CommandVisit, mut pos: u32) -> Result<()> {
        let (rom, macro_table) = (self.rom, self.tables.macro_table);
        let area = self.current(v.seg_address)?;
        area.macro_objects.clear();
        loop {
            let data = v.banks.read_padded(pos, 10, None);
            let first = be16(&data, 0);
            let id = first & 0x1FF;
            if id == 0 || id == MACRO_END_ID {
                break;
            }
            let address = v.banks.resolve(pos, v.area).ok();
            let entry_at = macro_table.wrapping_add((id as u32).wrapping_sub(0x1F).wrapping_mul(8));
            let entry = padded(rom, entry_at as usize, 8);
            let pick = |own: u8, default: u8| if own != 0 { own } else { default };
            area.macro_objects.push(MacroObject {
                address,
                preset_id: id,
                data: ObjectData {
                    model_id: be16(&entry, 4),
                    behavior: be32(&entry, 0),
                    behavior_params: [pick(data[8], entry[6]), pick(data[9], entry[7]), 0, 0],
                    position: [
                        be16(&data, 2) as i16,
                        be16(&data, 4) as i16,
                        be16(&data, 6) as i16,
                    ],
                    rotation: [0, ((first >> 9) as f64 * 2.8125) as i16, 0],
                    ..ObjectData::default()
                },
            });
            pos = pos.wrapping_add(10);
        }
        Ok(())
    }

    fn special_objects(&mut self, v: &CommandVisit, address: u32) -> Result<()> {
        let (segment, mut off) = split_segmented(address);
        let data = v
            .banks
            .data(segment, v.area)
            .ok_or(Quad64CoreError::UnmappedSegment { segment })?;
        let mut off_u = off as usize;
        let is_wide = v.banks.decomp().is_some()
            && be16_at(data, off_u)? == 0
            && be16_at(data, off_u + 2)? == COLLISION_START;
        let command_padding = if is_wide { 2 } else { 0 };
        off_u += command_padding;
        if be16_at(data, off_u)? != COLLISION_START {
            return Ok(());
        }
        let num_verts = be16_at(data, off_u + 2)? as usize;
        off_u += 4;
        let mut map = std::mem::take(&mut self.current(v.seg_address)?.collision);
        for _ in 0..num_verts {
            let raw = slice(data, off_u, 6)?;
            map.vertices
                .push([be16(raw, 0), be16(raw, 2), be16(raw, 4)].map(|c| c as i16));
            off_u += 6;
        }
        let has_special_objects = self.tables.special_table.is_some();
        let dialect = v.banks.dialect();
        let (surfaces, end) = if is_wide {
            let layout = WIDE_COLLISION_GROUP;
            renumbered_collision_surfaces(data, off_u, num_verts, layout)
                .map_or_else(|| collision_groups(data, off_u, layout, |_| 6), Ok)?
        } else {
            dialect.collision_surfaces(data, off_u, num_verts)?
        };
        map.surfaces.extend(surfaces);
        self.current(v.seg_address)?.collision = map;
        off_u = end;
        loop {
            off_u += command_padding;
            match be16_at(data, off_u)? {
                COLLISION_END => break,
                COLLISION_TRIANGLES_END => off_u += 2,
                COLLISION_SPECIAL_OBJECTS if has_special_objects => {
                    let num_obj = be16_at(data, off_u + 2)?;
                    off_u += 4;
                    for _ in 0..num_obj {
                        off = off_u as u32;
                        let preset_id = be16_at(data, off_u)?;
                        let entry = special_preset_entry(
                            self.rom,
                            dialect,
                            self.tables.special_table,
                            preset_id as u8,
                        )?;
                        let length = entry
                            .length
                            .unwrap_or_else(|| special_object_length(preset_id));
                        let rec = slice(data, off_u, length as usize)?;
                        let behavior = entry.behavior;
                        let mut obj = SpecialObject {
                            address: v.banks.resolve_parts(segment, off, v.area).ok(),
                            preset_id,
                            length,
                            data: ObjectData {
                                model_id: entry.model_id,
                                behavior,
                                behavior_params: [
                                    entry.behavior_params[0],
                                    entry.behavior_params[1],
                                    0,
                                    0,
                                ],
                                position: [
                                    be16(rec, 2) as i16,
                                    be16(rec, 4) as i16,
                                    be16(rec, 6) as i16,
                                ],
                                ..ObjectData::default()
                            },
                        };
                        let preset = |bp1, bp2| PresetMacroEntry {
                            preset_id,
                            model_id: entry.model_id,
                            behavior,
                            behavior_param1: bp1,
                            behavior_param2: bp2,
                        };
                        if matches!(length, 10 | 12) {
                            obj.data.rotation[1] = (be16(rec, 8) as f64 * 1.40625) as i32 as i16;
                            if length > 10 {
                                obj.data.behavior_params[0] = rec[10];
                                obj.data.behavior_params[1] = rec[11];
                                self.presets_12.push(preset(rec[10], rec[11]));
                            } else {
                                self.presets_10.push(preset(0, 0));
                            }
                        } else {
                            self.presets_8.push(preset(0, 0));
                        }
                        if behavior != 0 {
                            self.current(v.seg_address)?.special_objects.push(obj);
                        }
                        off_u += length as usize;
                    }
                }
                COLLISION_SPECIAL_OBJECTS => {
                    let count = be16_at(data, off_u + 2)? as usize;
                    off_u = after_unknown_special_objects(data, off_u + 4, count, command_padding);
                }
                COLLISION_WATER_BOXES => {
                    let count = be16_at(data, off_u + 2)?;
                    off_u += 4;
                    for _ in 0..count {
                        if let Ok(raw) = slice(data, off_u, WATER_BOX_SIZE) {
                            let water = WaterBox::parse(raw);
                            self.current(v.seg_address)?.water_boxes.push(water);
                        }
                        off_u += WATER_BOX_SIZE;
                    }
                }
                other => {
                    return Err(Quad64CoreError::InvalidData(format!(
                        "unknown collision sub-command 0x{other:04X} at 0x{segment:02X}{off_u:06X}"
                    )));
                }
            }
        }
        Ok(())
    }
}

fn slice(data: &[u8], o: usize, len: usize) -> Result<&[u8]> {
    data.get(o..o + len)
        .ok_or(Quad64CoreError::OutOfBounds { offset: o, len })
}

fn padded(data: &[u8], o: usize, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    if o < data.len() {
        let src = &data[o..(o + len).min(data.len())];
        out[..src.len()].copy_from_slice(src);
    }
    out
}

fn be16(d: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([d[o], d[o + 1]])
}

fn be16_at(d: &[u8], o: usize) -> Result<u16> {
    slice(d, o, 2).map(|b| be16(b, 0))
}

fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn put(rom: &mut [u8], at: usize, s: &str) {
        let b = hex(s);
        rom[at..at + b.len()].copy_from_slice(&b);
    }

    fn fixture() -> Vec<u8> {
        let mut rom = vec![0u8; 0x80_0000];
        rom[0] = 0x80;
        rom[1] = 0x37;
        rom[0x3E] = 0x50;
        let seg15 = 0x28CEE0;
        put(&mut rom, seg15, "0C0C0002 00000009 15000010 02040000");
        put(
            &mut rom,
            seg15 + 0x10,
            "170C0007 00400000 00401000
             1F080100 0E000000
             24181F36 05B00300 01BE0000 01460000 00030000 13004868
             2418033C FF000000 00000000 00000000 00000000 13003AA4
             2E080000 07000100
             39080000 07000200
             1F080200 0E000100
             20040000
             02040000",
        );
        put(
            &mut rom,
            0x40_0100,
            "0040 0001 0000 0000 0000
             0000 0001 0000 0000 0000
             0041
             0043 0003
             0079 0010 0020 0030
             0065 FFFF 0002 0003 0040
             0099 0001 0001 0001
             0044 0001 000000000000000000000000
             0042",
        );
        put(
            &mut rom,
            0x40_0200,
            "2020 0001 0002 0003 0005 2021 FFFF 0000 0000 0707 001E",
        );
        put(&mut rom, 0xBD590 + 8, "13003000 0033 4455");
        put(&mut rom, 0xBD590 + 16, "13003100 0034 0000");
        put(&mut rom, 0xBE100, "79AABB1C 13001000 650000 22 13002000 FF");
        rom
    }

    fn level() -> Level {
        let rom = fixture();
        let mut banks = SegmentBanks::for_rom_bytes(&rom, RomRegion::Europe).unwrap();
        parse_level_from(
            &rom,
            PresetTables::for_region(RomRegion::Europe),
            &mut banks,
            9,
        )
        .unwrap()
    }

    #[test]
    fn parses_areas_and_regular_objects() {
        let l = level();
        assert_eq!(l.level_id, 9);
        assert_eq!(l.current_area_id, 1);
        assert_eq!(l.areas.len(), 2);
        assert_eq!(l.areas[1].area_id, 2);
        let a = &l.areas[0];
        assert_eq!(a.geo_layout, 0x0E00_0000);
        assert_eq!(a.objects.len(), 2);
        let o = &a.objects[0];
        assert_eq!(o.address, Some(0x28CEE0 + 0x10 + 0x14));
        assert_eq!(o.data.model_id, 0x36);
        assert_eq!(o.data.behavior, 0x1300_4868);
        assert_eq!(o.data.position, [1456, 768, 446]);
        assert_eq!(o.data.rotation, [0, 326, 0]);
        assert_eq!(o.data.behavior_params, [0, 3, 0, 0]);
        assert!(o.data.all_acts);
        assert_eq!(o.data.act_mask(), 0x1F);
        assert_eq!(o.hidden_flags(), ObjectFlags::ACTS_1_TO_6);
        let o = &a.objects[1];
        assert!(!o.data.all_acts);
        assert_eq!(o.data.acts, [true, true, false, false, false, false]);
        assert_eq!(o.data.position, [-256, 0, 0]);
        assert_eq!(o.source(), ObjectSource::Cmd24);
    }

    #[test]
    fn parses_macro_objects_with_preset_defaults() {
        let l = level();
        let m = &l.areas[0].macro_objects;
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].address, Some(0x40_0200));
        assert_eq!(m[0].preset_id, 0x20);
        assert_eq!(m[0].data.model_id, 0x33);
        assert_eq!(m[0].data.behavior, 0x1300_3000);
        assert_eq!(m[0].data.position, [1, 2, 3]);
        assert_eq!(m[0].data.rotation, [0, 45, 0]);
        assert_eq!(m[0].data.behavior_params, [0x44, 0x05, 0, 0]);
        assert_eq!(m[1].preset_id, 0x21);
        assert_eq!(m[1].data.behavior_params, [0x07, 0x07, 0, 0]);
        assert_eq!(m[1].data.position, [-1, 0, 0]);
        assert_eq!(l.macro_object_presets.len(), MACRO_PRESET_COUNT);
        assert_eq!(l.macro_object_presets[1].preset_id, 0x20);
        assert_eq!(l.macro_object_presets[1].behavior_param1, 0x44);
    }

    #[test]
    fn parses_special_objects_after_collision() {
        let l = level();
        let s = &l.areas[0].special_objects;
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].preset_id, 0x79);
        assert_eq!(s[0].length, 8);
        assert_eq!(s[0].address, Some(0x40_0100 + 0x1A));
        assert_eq!(s[0].data.model_id, 0x1C);
        assert_eq!(s[0].data.behavior, 0x1300_1000);
        assert_eq!(s[0].data.behavior_params, [0xAA, 0xBB, 0, 0]);
        assert_eq!(s[0].data.position, [0x10, 0x20, 0x30]);
        assert_eq!(s[0].source(), ObjectSource::Cmd2E8);
        assert!(s[0].hidden_flags().contains(ObjectFlags::ROTATION_Y));
        assert_eq!(s[1].preset_id, 0x65);
        assert_eq!(s[1].length, 10);
        assert_eq!(s[1].data.rotation, [0, 90, 0]);
        assert_eq!(s[1].data.position, [-1, 2, 3]);
        assert_eq!(s[1].source(), ObjectSource::Cmd2E10);
        assert_eq!(l.special_object_presets_8.len(), 2);
        assert_eq!(l.special_object_presets_10.len(), 1);
        assert_eq!(l.special_object_presets_8[1].behavior, 0);
    }

    #[test]
    fn special_lengths_match_original_table() {
        assert_eq!(special_object_length(0x00), 10);
        assert_eq!(special_object_length(0x40), 10);
        assert_eq!(special_object_length(0x64), 12);
        assert_eq!(special_object_length(0x78), 10);
        assert_eq!(special_object_length(0x7D), 8);
        assert_eq!(special_object_length(0x89), 10);
        assert_eq!(special_object_length(0x88), 12);
        assert_eq!(special_object_length(0xCD), 12);
        assert_eq!(special_object_length(0xC0), 8);
        assert_eq!(special_object_length(0x1234), 8);
    }

    #[test]
    fn unknown_collision_subcommand_is_an_error() {
        let mut rom = fixture();
        put(&mut rom, 0x40_0100 + 0x34, "0050");
        let mut banks = SegmentBanks::for_rom_bytes(&rom, RomRegion::Europe).unwrap();
        assert!(
            parse_level_from(
                &rom,
                PresetTables::for_region(RomRegion::Europe),
                &mut banks,
                9
            )
            .is_err()
        );
    }

    fn terrain(stride: usize, kinds: &[(u16, u16)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (kind, count) in kinds {
            out.extend([*kind, *count].map(u16::to_be_bytes).concat());
            for i in 0..*count {
                out.extend([i, i + 1, i + 2].map(u16::to_be_bytes).concat());
                if stride == 8 || collision_triangle_len(*kind) == 8 {
                    let force = if collision_triangle_len(*kind) == 8 {
                        0x0102u16
                    } else {
                        0
                    };
                    out.extend(force.to_be_bytes());
                }
            }
        }
        out.extend(
            [COLLISION_TRIANGLES_END, COLLISION_END]
                .map(u16::to_be_bytes)
                .concat(),
        );
        out
    }

    #[test]
    fn decomp_collision_accepts_both_triangle_sizes() {
        for stride in [6, 8] {
            let data = terrain(stride, &[(0, 5), (0x2D, 3), (0x14, 7)]);
            let (surfaces, end) = decomp_collision_surfaces(&data, 0, 9).unwrap();
            assert_eq!(end, data.len() - 2, "{stride}");
            let counts: Vec<usize> = surfaces.iter().map(|s| s.indices.len()).collect();
            assert_eq!(counts, [5, 3, 7]);
            assert_eq!(surfaces[2].indices[6], [6, 7, 8]);
        }
    }

    #[test]
    fn roms_without_special_objects_store_water_boxes_in_their_place() {
        let mut rom = fixture();
        put(
            &mut rom,
            0x40_0100 + 0x16,
            "0043 0001 0000 FF00 FF01 0100 0101 0020 0042",
        );
        let tables = PresetTables {
            special_table: None,
            ..PresetTables::for_region(RomRegion::Europe)
        };
        let mut banks = SegmentBanks::for_rom_bytes(&rom, RomRegion::Europe).unwrap();
        let level = parse_level_from(&rom, tables, &mut banks, 9).unwrap();
        assert!(level.areas[0].special_objects.is_empty());
    }

    #[test]
    fn collision_of_hacks_with_other_surface_formats() {
        let kinds = |found: Option<(Vec<CollisionTriangles>, usize)>| {
            let (surfaces, end) = found.unwrap();
            let surfaces: Vec<_> = surfaces.iter().map(|s| (s.kind, s.indices.len())).collect();
            (surfaces, end)
        };
        let renumbered = hex("0030 0002 0000 0001 0002 0014 0003 0004 0005 0028
             0001 0001 0006 0007 0008 0041 0042");
        let found = decomp_collision_surfaces(&renumbered, 0, 9).ok();
        assert_eq!(kinds(found), (vec![(0x30, 2), (1, 1)], 0x20));

        let tagged = hex("0076 0000 0001 0001 0001 0000 0001 0002 0FCE
             0000 0002 0003 0006 0001 0003 0004 0005 0002 0041 0042");
        let found = decomp_collision_surfaces(&tagged, 0, 9).ok();
        assert_eq!(kinds(found), (vec![(0x76, 1), (0, 1)], 0x26));

        let wide = hex(
            "6000 8015 0001 0000 0001 0002 0000 000E 0001 0003 0004 0005 1234
             0000 0041 0000 0042",
        );
        let found = renumbered_collision_surfaces(&wide, 0, 9, WIDE_COLLISION_GROUP);
        assert_eq!(kinds(found), (vec![(0x15, 1), (0x0E, 1)], 0x1E));
        assert!(renumbered_collision_surfaces(&wide, 0, 5, WIDE_COLLISION_GROUP).is_none());
    }

    #[test]
    fn special_objects_without_a_table_have_the_lengths_of_retail() {
        let retail =
            hex("0000 0001 0002 0003 0000 001D 0001 0002 0003 0065 0001 0002 0003 0000 0042");
        assert_eq!(after_unknown_special_objects(&retail, 0, 3, 0), 0x1C);
        let wide = hex("0065 0001 0002 0003 0000 0000 0042");
        assert_eq!(after_unknown_special_objects(&wide, 0, 1, 2), 0x0A);
        let fixed = hex("001D 0001 0002 0003 0000 0000 0042");
        assert_eq!(after_unknown_special_objects(&fixed, 0, 1, 0), 0x0C);
    }
}
