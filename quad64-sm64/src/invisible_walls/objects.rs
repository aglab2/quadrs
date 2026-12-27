use super::engine::{CollisionEngine, GameCode, SurfaceChoice, world_to_collision};
use super::partition::{Partition, Rules};
use super::probe::{Region, level_boundary, wall_radius};
use super::surface::{Surface, to_s16};
use crate::behavior::BehaviorCommandKind;
use crate::level::{Area, ObjectData};
use crate::mutation::{
    decode_macro_rotation, decode_special_rotation, encode_macro_rotation, encode_special_rotation,
};
use crate::segments::{Segments, split_segmented};
use std::collections::HashMap;

const OBJECT_IDS: u32 = 0x10_0000;
const IDS_PER_OBJECT: u32 = 0x4000;
const LOAD_VERTICES: [u8; 2] = [0x00, 0x40];
const MAX_VERTICES: usize = 0x1000;
const MAX_COMMANDS: usize = 512;
const MAX_CALLS: usize = 8;
const DROP_FROM: f64 = 200.0;
const NO_FLOOR: f32 = -11_000.0;
const RAM: u8 = 0x80;
const QUARTER_TURN: usize = 0x400;

#[derive(Debug, Clone, Copy, PartialEq)]
struct SolidBehavior {
    collision: u32,
    scale: f32,
    drops: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Placement {
    behavior: u32,
    position: [i16; 3],
    angle: [i16; 3],
}

struct Memory<'a> {
    code: &'a GameCode<'a>,
    banks: Segments<'a>,
    area: u8,
}

impl<'a> Memory<'a> {
    fn data(&self, address: u32) -> Option<&'a [u8]> {
        let (segment, offset) = split_segmented(address);
        let bank = self.banks.data(segment, Some(self.area));
        let loaded = bank.and_then(|b| b.get(offset as usize..));
        if segment == 0 || segment == RAM {
            let ram = u32::from(RAM) << 24 | offset;
            return self.code.data(ram).or(loaded);
        }
        loaded
    }
}

fn solid_behavior(memory: &Memory, behavior: u32) -> Option<SolidBehavior> {
    use BehaviorCommandKind as K;
    let format = memory.banks.dialect().behavior_format();
    let mut solid = SolidBehavior {
        collision: 0,
        scale: 1.0,
        drops: false,
    };
    let mut returns = Vec::new();
    let mut at = behavior;
    let mut in_loop = false;
    for _ in 0..MAX_COMMANDS {
        let data = memory.data(at)?;
        let size = format.command_length(*data.first()?);
        let next = at + size as u32;
        at = match format.parse(data.get(..size)?).ok()? {
            K::Call { .. } if returns.len() >= MAX_CALLS => return None,
            K::Call { target } => {
                returns.push(next);
                target
            }
            K::Goto { target } => target,
            K::Return => match returns.pop() {
                Some(back) => back,
                None => break,
            },
            K::EndLoop | K::Break | K::Deactivate => break,
            other => {
                match other {
                    K::BeginLoop => in_loop = true,
                    K::LoadCollisionData { address } => solid.collision = address,
                    K::ScaleUniform { percent } => {
                        solid.scale = f32::from(percent as i16) / 100.0;
                    }
                    K::DropToFloor if !in_loop => solid.drops = true,
                    _ => {}
                }
                next
            }
        };
    }
    (solid.collision != 0).then_some(solid)
}

fn byte_angle(raw: i16) -> i16 {
    let angle = u16::from(raw as u8) << 8;
    let nearly_quarter = angle & 0x3FFF == 0x3F00;
    angle.wrapping_add(if nearly_quarter { 0x100 } else { 0 }) as i16
}

fn stored_angle(degrees: i16, encode: fn(i16) -> i16, decode: fn(u16) -> i16) -> i16 {
    let raw = encode(degrees);
    if decode(raw as u16) != degrees && decode(raw as u16 + 1) == degrees {
        raw + 1
    } else {
        raw
    }
}

fn placements(area: &Area, act: u8, five_acts_are_all: bool) -> impl Iterator<Item = Placement> {
    let turned = |data: &ObjectData, yaw| Placement {
        behavior: data.behavior,
        position: data.position,
        angle: [0, byte_angle(yaw), 0],
    };
    let regular = area
        .objects
        .iter()
        .filter(move |o| o.data.is_in_act(act, five_acts_are_all))
        .map(|o| Placement {
            behavior: o.data.behavior,
            position: o.data.position,
            angle: o
                .data
                .rotation
                .map(|degrees| (i32::from(degrees) * 0x8000 / 180) as i16),
        });
    let macros = area.macro_objects.iter().map(move |o| {
        let encode = |degrees| encode_macro_rotation(degrees) as i16;
        let decode = |raw: u16| decode_macro_rotation(raw << 9);
        let raw = stored_angle(o.data.rotation[1], encode, decode);
        turned(&o.data, raw << 1)
    });
    let specials = area.special_objects.iter().map(move |o| {
        let yaw = o.data.rotation[1];
        let raw = stored_angle(yaw, encode_special_rotation, decode_special_rotation);
        turned(&o.data, raw)
    });
    regular.chain(macros).chain(specials)
}

fn transform(position: [f32; 3], angle: [i16; 3], scale: f32, sines: &[f32]) -> [[f32; 3]; 4] {
    let turns = angle.map(|a| usize::from(a as u16 >> 4));
    let [sx, sy, sz] = turns.map(|t| sines[t]);
    let [cx, cy, cz] = turns.map(|t| sines[t + QUARTER_TURN]);
    let rows = [
        [cy * cz + sx * sy * sz, cx * sz, -sy * cz + sx * cy * sz],
        [-cy * sz + sx * sy * cz, cx * cz, sy * sz + sx * cy * cz],
        [cx * sy, -sx, cx * cy],
    ]
    .map(|row| row.map(|v| v * scale));
    [rows[0], rows[1], rows[2], position]
}

fn stored_coordinate(value: f32) -> i16 {
    let value = f64::from(value).trunc();
    if value.abs() <= 2_147_483_648.0 && value != 2_147_483_648.0 {
        to_s16(value)
    } else {
        -1
    }
}

fn object_surfaces(
    banks: Segments,
    data: &[u8],
    matrix: [[f32; 3]; 4],
    object: u32,
    engine: &CollisionEngine,
) -> Option<Vec<Surface>> {
    let read = |bytes: &[u8]| i16::from_be_bytes([bytes[0], bytes[1]]);
    let count = usize::from(read(data.get(2..4)?) as u16);
    if !data.starts_with(&LOAD_VERTICES) || count > MAX_VERTICES {
        return None;
    }
    let end = 4 + count * 6;
    let vertices: Vec<[i16; 3]> = data
        .get(4..end)?
        .as_chunks::<6>()
        .0
        .iter()
        .map(|v| {
            let [x, y, z] = [0, 2, 4].map(|i| f32::from(read(&v[i..])));
            [0, 1, 2].map(|i| {
                stored_coordinate(
                    x * matrix[0][i] + y * matrix[1][i] + z * matrix[2][i] + matrix[3][i],
                )
            })
        })
        .collect();
    let (surfaces, _) = banks.dialect().collision_surfaces(data, end, count).ok()?;
    let first_id = OBJECT_IDS + object * IDS_PER_OBJECT;
    Some(Surface::build(
        &vertices,
        &surfaces,
        Some(object),
        first_id,
        engine,
    ))
}

/// What the surfaces of the solid objects were made from.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct SolidObjects {
    behaviors: HashMap<u32, Option<SolidBehavior>>,
    placements: Vec<Placement>,
}

impl SolidObjects {
    pub fn are_same_in(&self, area: &Area, act: u8, five_acts_are_all: bool) -> bool {
        placements(area, act, five_acts_are_all)
            .filter(|p| self.behaviors.get(&p.behavior) != Some(&None))
            .eq(self.placements.iter().cloned())
    }
}

pub(super) fn solid_objects(
    code: &GameCode,
    banks: Segments,
    area: &Area,
    act: u8,
    level: &[Surface],
    engine: &CollisionEngine,
) -> (SolidObjects, Vec<Surface>) {
    let ground = Partition::new(
        &level.iter().collect::<Vec<_>>(),
        Rules {
            boundary: level_boundary(level, engine),
            walls: engine.walls,
            floors: engine.floors,
            ceilings: SurfaceChoice::FirstInList,
            wall_reach: wall_radius(engine),
            edge_margin: 0.0,
        },
    );
    let memory = Memory {
        code,
        banks,
        area: area.area_id,
    };
    let sines = code.sines();
    let scale = engine.scale();
    let mut solids = SolidObjects::default();
    let mut out = Vec::new();
    let mut objects = 0..;
    for placement in placements(area, act, banks.dialect().five_acts_are_all()) {
        let solid = *solids
            .behaviors
            .entry(placement.behavior)
            .or_insert_with(|| solid_behavior(&memory, placement.behavior));
        let Some(solid) = solid else { continue };
        solids.placements.push(placement.clone());
        let Some(data) = memory.data(solid.collision) else {
            continue;
        };
        let mut position = placement.position.map(f32::from);
        if solid.drops {
            let [x, y, z] = position.map(f64::from);
            let [x, y, z] = [x, y + DROP_FROM, z].map(|c| world_to_collision(c, scale));
            let floor = ground.floor(x, y, z);
            position[1] = floor
                .surface
                .map_or(NO_FLOOR, |_| (floor.height * scale) as f32);
        }
        let matrix = transform(position, placement.angle, solid.scale, &sines);
        let Some(object) = objects.next() else { break };
        out.extend(object_surfaces(banks, data, matrix, object, engine).unwrap_or_default());
    }
    (solids, out)
}

pub(super) struct ObjectGroup {
    pub region: Region,
    pub surfaces: Vec<Surface>,
}

pub(super) fn object_groups(objects: &[Surface], reach: i32) -> Vec<ObjectGroup> {
    let mut groups: Vec<(Region, Vec<&[Surface]>)> = objects
        .chunk_by(|a, b| a.object == b.object)
        .filter_map(|surfaces| {
            let area = surfaces
                .iter()
                .map(|s| Region::around(s, reach))
                .reduce(|a, b| a.union(&b))?;
            Some((area, vec![surfaces]))
        })
        .collect();
    loop {
        let before = groups.len();
        let mut fused: Vec<(Region, Vec<&[Surface]>)> = Vec::new();
        for (region, surfaces) in groups {
            match fused.iter_mut().find(|(r, _)| r.meets(&region)) {
                Some((known, list)) => {
                    *known = known.union(&region);
                    list.extend(surfaces);
                }
                None => fused.push((region, surfaces)),
            }
        }
        groups = fused;
        if groups.len() == before {
            break;
        }
    }
    groups
        .into_iter()
        .map(|(region, mut lists)| {
            lists.sort_by_key(|l| l[0].object);
            ObjectGroup {
                region,
                surfaces: lists.concat(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearly_quarter_turns_are_exact() {
        for (raw, angle) in [(0x3F, 0x4000), (0x7F, 0x8000), (0xBF, 0xC000), (0xFF, 0)] {
            assert_eq!(byte_angle(raw) as u16, angle);
        }
        assert_eq!(byte_angle(0x20), 0x2000);
    }

    #[test]
    fn angles_survive_being_shown_in_degrees() {
        for raw in 0..0x100u16 {
            let degrees = decode_special_rotation(raw);
            let stored = stored_angle(degrees, encode_special_rotation, decode_special_rotation);
            assert_eq!(stored, raw as i16);
        }
        assert_eq!(
            stored_angle(48, encode_special_rotation, decode_special_rotation),
            34
        );
    }

    #[test]
    fn a_quarter_turn_moves_z_to_x() {
        let sines = GameCode::new(&[]).sines();
        let m = transform([10.0, 20.0, 30.0], [0, 0x4000, 0], 2.0, &sines);
        assert_eq!(m[2].map(f32::round), [2.0, 0.0, 0.0]);
        assert_eq!(m[3], [10.0, 20.0, 30.0]);
    }
}
