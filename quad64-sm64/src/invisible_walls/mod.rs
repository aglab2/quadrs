mod engine;
mod leaks;
mod merge;
mod objects;
mod partition;
mod probe;
mod surface;

pub use engine::{CollisionEngine, GameCode, SurfaceChoice, WallRoutine};

use crate::floor_effect::{Floor, FloorRules};
use crate::level::Area;
use crate::segments::SegmentBanks;
use engine::world_to_collision;
use merge::splice;
use objects::{ObjectGroup, SolidObjects, object_groups, solid_objects};
use partition::Partition;
use probe::{Probe, Region, level_boundary, reach, rules, sky_cap};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use surface::{CAMERA_BOUNDARY, INTANGIBLE, Surface, SurfaceKind, to_s16};

pub const MILD_LEAK_SHARE: f64 = 1.0 / 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WallKind {
    ExposedCeiling,
    OutOfBounds,
    LeakyWall,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Column {
    pub x: i32,
    pub z: i32,
    pub range: [f64; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Leak {
    pub share: f64,
    pub triangles: Vec<[[f64; 3]; 3]>,
    pub lift: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct InvisibleWall {
    pub kind: WallKind,
    pub blocker: Option<u32>,
    pub ends: [[f64; 2]; 2],
    pub columns: Vec<Column>,
    pub leak: Option<Leak>,
}

impl Column {
    fn widen(&mut self, range: [f64; 2]) {
        self.range = [self.range[0].min(range[0]), self.range[1].max(range[1])];
    }

    fn span(cell: i32, scale: f64) -> [f64; 2] {
        let first = f64::from(cell) * scale;
        let last = first + scale - 1.0;
        [
            if first > 0.0 { first } else { first - 1.0 },
            if last >= 0.0 { last + 1.0 } else { last },
        ]
    }
}

impl InvisibleWall {
    fn add(&mut self, column: Column) {
        match self.columns.last_mut() {
            Some(last) if (last.x, last.z) == (column.x, column.z) => last.widen(column.range),
            _ => self.columns.push(column),
        }
    }

    fn join_columns(&mut self) {
        let mut places = HashMap::new();
        let mut joined: Vec<Column> = Vec::with_capacity(self.columns.len());
        for column in &self.columns {
            let place = *places.entry((column.x, column.z)).or_insert(joined.len());
            match joined.get_mut(place) {
                Some(known) => known.widen(column.range),
                None => joined.push(*column),
            }
        }
        self.columns = joined;
    }

    pub fn is_mild(&self) -> bool {
        self.leak
            .as_ref()
            .is_some_and(|l| l.share < MILD_LEAK_SHARE)
    }

    pub fn boxes(&self, scale: f64) -> Vec<[[f64; 3]; 2]> {
        let runs = |cells: &mut Vec<i32>| {
            cells.sort_unstable();
            cells.dedup();
            cells
                .chunk_by(|a, b| a + 1 == *b)
                .map(|run| [run[0], run[run.len() - 1]])
                .collect::<Vec<_>>()
        };
        let mut rows: BTreeMap<_, Vec<i32>> = BTreeMap::new();
        for column in &self.columns {
            let range = column.range.map(f64::to_bits);
            rows.entry((column.z, range)).or_default().push(column.x);
        }
        let mut strips: BTreeMap<_, Vec<i32>> = BTreeMap::new();
        for ((z, range), mut xs) in rows {
            for run in runs(&mut xs) {
                strips.entry((run, range)).or_default().push(z);
            }
        }
        let mut boxes = Vec::new();
        for ((xs, range), mut zs) in strips {
            let [low, high] = range.map(|y| f64::from_bits(y) * scale);
            for zs in runs(&mut zs) {
                let [[x0, _], [_, x1]] = xs.map(|c| Column::span(c, scale));
                let [[z0, _], [_, z1]] = zs.map(|c| Column::span(c, scale));
                boxes.push([[x0, low, z0], [x1, high, z1]]);
            }
        }
        boxes
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WallScene {
    pub engine: CollisionEngine,
    rules: FloorRules,
    terrain: u16,
    level: Vec<Surface>,
    objects: Vec<Surface>,
    solids: SolidObjects,
}

impl WallScene {
    pub fn new(rom: &[u8], banks: &SegmentBanks, area: &Area, act: Option<u8>) -> Self {
        let code = GameCode::new(rom);
        let engine = code.collision_engine();
        let level = Surface::of_map(&area.collision, &engine);
        let (solids, objects) = act
            .map(|act| solid_objects(&code, banks.with_rom(rom), area, act, &level, &engine))
            .unwrap_or_default();
        Self {
            engine,
            rules: banks.dialect().floor_rules(),
            terrain: area.terrain_type,
            level,
            objects,
            solids,
        }
    }

    pub fn floors(&self) -> impl Iterator<Item = Floor> + '_ {
        self.level_floors().chain(self.object_floors())
    }

    pub fn level_floors(&self) -> impl Iterator<Item = Floor> + '_ {
        self.floors_of(&self.level)
    }

    pub fn object_floors(&self) -> impl Iterator<Item = Floor> + '_ {
        self.floors_of(&self.objects)
    }

    fn floors_of<'a>(&'a self, surfaces: &'a [Surface]) -> impl Iterator<Item = Floor> + 'a {
        surfaces
            .iter()
            .filter(|s| s.kind == SurfaceKind::Floor)
            .filter(|s| ![CAMERA_BOUNDARY, INTANGIBLE].contains(&s.material))
            .map(|s| {
                let normal_y = s.normal[1] as f32;
                self.rules
                    .floor(s.corners, s.material, self.terrain, normal_y)
            })
    }

    pub fn object_surface_count(&self) -> usize {
        self.objects.len()
    }
}

/// The floors of an area with the solid objects of an act.
pub(crate) struct Ground {
    engine: CollisionEngine,
    boundary: f64,
    floors: Vec<Surface>,
    solids: SolidObjects,
}

impl Ground {
    pub fn new(scene: WallScene) -> Self {
        let boundary = level_boundary(&scene.level, &scene.engine);
        let surfaces = scene.level.into_iter().chain(scene.objects);
        Self {
            engine: scene.engine,
            boundary,
            floors: surfaces.filter(|s| s.kind == SurfaceKind::Floor).collect(),
            solids: scene.solids,
        }
    }

    pub fn has_solids_of(&self, area: &Area, act: Option<u8>, five_acts_are_all: bool) -> bool {
        act.is_none_or(|act| self.solids.are_same_in(area, act, five_acts_are_all))
    }

    /// The height of the floor that the game finds for each point.
    pub fn below(&self, points: &[[f64; 3]]) -> Vec<Option<f64>> {
        let scale = self.engine.scale();
        let points: Vec<_> = points
            .iter()
            .map(|point| point.map(|c| world_to_collision(c, scale)))
            .collect();
        let columns: Vec<_> = points
            .iter()
            .map(|[x, _, z]| [x, z].map(|c| to_s16(*c)))
            .collect();
        let is_near = |s: &&Surface| {
            let mut columns = columns.iter().map(|column| column.map(i32::from));
            columns.any(|[x, z]| s.floor_contains(x, z))
        };
        let floors: Vec<_> = self.floors.iter().filter(is_near).collect();
        let partition =
            Partition::at_columns(&floors, rules(&self.engine, self.boundary), &columns);
        let ground = |[x, y, z]: &[f64; 3]| {
            let hit = partition.floor(*x, *y, *z);
            hit.surface.map(|_| hit.height * scale)
        };
        points.iter().map(ground).collect()
    }
}

#[derive(Default)]
pub struct WallFinder {
    known: Option<Known>,
}

struct Known {
    engine: CollisionEngine,
    level: Vec<Surface>,
    walls: Vec<InvisibleWall>,
    groups: Vec<(Vec<Surface>, Region, Vec<InvisibleWall>)>,
}

impl WallFinder {
    pub fn find(
        &mut self,
        scene: &WallScene,
        cancelled: &AtomicBool,
    ) -> Option<Vec<InvisibleWall>> {
        let is_current = |k: &Known| k.engine == scene.engine && k.level == scene.level;
        if !self.known.as_ref().is_some_and(is_current) {
            self.known = Some(Known {
                engine: scene.engine,
                level: scene.level.clone(),
                walls: Probe::of_level(&scene.level, scene.engine).run(cancelled)?,
                groups: Vec::new(),
            });
        }
        let known = self.known.as_mut()?;
        let mut groups = Vec::new();
        for group in object_groups(&scene.objects, reach(&scene.engine)) {
            let same = known.groups.iter().position(|(s, ..)| *s == group.surfaces);
            groups.push(match same {
                Some(index) => known.groups.swap_remove(index),
                None => {
                    let walls = object_walls(scene, &group, cancelled)?;
                    (group.surfaces, group.region, walls)
                }
            });
        }
        known.groups = groups;
        let patches: Vec<_> = known
            .groups
            .iter()
            .map(|(_, region, walls)| (*region, walls.clone()))
            .collect();
        Some(splice(&known.walls, &patches))
    }
}

fn object_walls(
    scene: &WallScene,
    group: &ObjectGroup,
    cancelled: &AtomicBool,
) -> Option<Vec<InvisibleWall>> {
    let near = group.region.grown(reach(&scene.engine));
    let surfaces = scene
        .level
        .iter()
        .filter(|s| Region::around(s, 0).meets(&near))
        .chain(&group.surfaces)
        .collect();
    let boundary = level_boundary(&scene.level, &scene.engine);
    let sky = sky_cap(&scene.level, &scene.engine);
    Probe::new(surfaces, scene.engine, boundary, sky, Some(group.region)).run(cancelled)
}
