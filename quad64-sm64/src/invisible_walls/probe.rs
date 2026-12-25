use super::engine::{CollisionEngine, SurfaceChoice, WallRoutine, column_of};
use super::leaks::find_leak;
use super::merge::merge;
use super::partition::{Partition, Push, Rules, boundary_of};
use super::surface::{CAMERA_BOUNDARY, INTANGIBLE, Surface, SurfaceKind, ascending, length, round};
use super::{Column, InvisibleWall, WallKind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const MARIO_HEIGHT: f64 = 160.0;
const LEAVE_GROUND: f64 = 100.0;
const WALL_RADIUS: f64 = 50.0;
const CEILING_OFFSET: f64 = 80.0;
const SIDE_OFFSET: f64 = 1.5;
const MAX_SAMPLES: f64 = 32_768.0;
const STEEP_CEILING: f64 = -0.5;
const MAX_CRACK: i32 = 16;
const MAX_CRACK_WALLS: usize = 8;
const AIR_LIFT: f64 = 2.0;
const SHORT_EDGE: f64 = 1e-6;
const EDGE_REACH: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Region {
    pub x: [i32; 2],
    pub z: [i32; 2],
}

impl Region {
    pub fn contains(&self, x: i32, z: i32) -> bool {
        (self.x[0]..=self.x[1]).contains(&x) && (self.z[0]..=self.z[1]).contains(&z)
    }

    pub fn meets(&self, other: &Self) -> bool {
        let overlap = |a: [i32; 2], b: [i32; 2]| a[0] <= b[1] && b[0] <= a[1];
        overlap(self.x, other.x) && overlap(self.z, other.z)
    }

    pub fn union(&self, other: &Self) -> Self {
        let join = |a: [i32; 2], b: [i32; 2]| [a[0].min(b[0]), a[1].max(b[1])];
        Self {
            x: join(self.x, other.x),
            z: join(self.z, other.z),
        }
    }

    pub fn grown(&self, by: i32) -> Self {
        let grow = |[low, high]: [i32; 2]| [low - by, high + by];
        Self {
            x: grow(self.x),
            z: grow(self.z),
        }
    }

    pub fn around(surface: &Surface, reach: i32) -> Self {
        let [x, z] = [0, 2].map(|axis| surface.extent(axis));
        Self { x, z }.grown(reach)
    }
}

pub(super) fn wall_radius(engine: &CollisionEngine) -> f64 {
    WALL_RADIUS / engine.scale()
}

pub(super) fn reach(engine: &CollisionEngine) -> i32 {
    (3.0 * wall_radius(engine) + 10.0 + f64::from(MAX_CRACK)).ceil() as i32
}

pub(super) fn sky_cap(level: &[Surface], engine: &CollisionEngine) -> f64 {
    let height = MARIO_HEIGHT / engine.scale();
    let ys = || level.iter().map(|s| s.extent(1));
    match (ys().map(|y| y[0]).min(), ys().map(|y| y[1]).max()) {
        (Some(low), Some(high)) => f64::from(high) + (f64::from(high - low) * 0.05).max(height),
        _ => height,
    }
}

struct Block<'a> {
    kind: WallKind,
    range: [f64; 2],
    blocker: Option<u32>,
    floor: Option<&'a Surface>,
}

struct Found<'a> {
    block: Block<'a>,
    column: [i32; 2],
    stands_at: Option<f64>,
}

struct Solid<'a> {
    region: Region,
    surfaces: Vec<&'a Surface>,
}

#[derive(Clone, Copy)]
enum Approach<'b, 'a> {
    Inside,
    Outside,
    HiddenFloors(&'b [&'a Surface]),
}

#[derive(Clone, Copy)]
struct Pushes {
    offsets: [f64; 2],
    radii: [f64; 2],
}

pub(super) struct Probe<'a> {
    surfaces: Vec<&'a Surface>,
    walls: Vec<&'a Surface>,
    floors: Vec<&'a Surface>,
    solids: Vec<Solid<'a>>,
    partition: Partition<'a>,
    region: Option<Region>,
    engine: CollisionEngine,
    height: f64,
    leave_ground: f64,
    radius: f64,
    ground: Pushes,
    air: Pushes,
    sky: f64,
}

impl<'a> Probe<'a> {
    pub fn new(
        surfaces: Vec<&'a Surface>,
        engine: CollisionEngine,
        boundary: f64,
        sky: f64,
        region: Option<Region>,
    ) -> Self {
        let scale = engine.scale();
        let radius = wall_radius(&engine);
        let first_wins = engine.floors == SurfaceChoice::FirstInList;
        let of_kind = |kind| surfaces.iter().copied().filter(move |s| s.kind == kind);
        Self {
            walls: of_kind(SurfaceKind::Wall).collect(),
            floors: of_kind(SurfaceKind::Floor)
                .filter(|s| first_wins && ![CAMERA_BOUNDARY, INTANGIBLE].contains(&s.material))
                .collect(),
            solids: solids(&surfaces),
            partition: Partition::new(
                &surfaces,
                Rules {
                    boundary,
                    walls: engine.walls,
                    floors: engine.floors,
                    ceilings: engine.ceilings,
                    wall_reach: radius,
                    edge_margin: 1.0 / scale,
                },
            ),
            surfaces,
            region,
            engine,
            height: MARIO_HEIGHT / scale,
            leave_ground: LEAVE_GROUND / scale,
            radius,
            ground: Pushes {
                offsets: [30.0 / scale, 60.0 / scale],
                radii: [24.0 / 50.0 * radius, radius],
            },
            air: Pushes {
                offsets: [150.0 / scale, 30.0 / scale],
                radii: [radius; 2],
            },
            sky,
        }
    }

    pub fn of_level(level: &'a [Surface], engine: CollisionEngine) -> Self {
        let boundary = level_boundary(level, &engine);
        let sky = sky_cap(level, &engine);
        Self::new(level.iter().collect(), engine, boundary, sky, None)
    }

    pub fn run(&self, cancelled: &AtomicBool) -> Option<Vec<InvisibleWall>> {
        let next = AtomicUsize::new(0);
        let march = || {
            let mut found = Vec::new();
            while !cancelled.load(Ordering::Relaxed) {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(surface) = self.surfaces.get(index) else {
                    break;
                };
                let mut walls = Vec::new();
                self.march_surface(surface, &mut walls);
                if !walls.is_empty() {
                    found.push((index, walls));
                }
            }
            found
        };
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(self.surfaces.len().max(1));
        let mut found: Vec<_> = std::thread::scope(|scope| {
            let running: Vec<_> = (0..threads).map(|_| scope.spawn(march)).collect();
            running
                .into_iter()
                .flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        });
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        found.sort_by_key(|(index, _)| *index);
        Some(merge(found.into_iter().flat_map(|(_, walls)| walls)))
    }

    fn reports(&self, x: i32, z: i32) -> bool {
        self.region.is_none_or(|r| r.contains(x, z))
    }

    fn march_surface(&self, surface: &'a Surface, out: &mut Vec<InvisibleWall>) {
        let is_wall = surface.kind == SurfaceKind::Wall;
        let reach = if is_wall {
            self.radius + 2.0
        } else {
            f64::from(EDGE_REACH)
        };
        let outside = self.region.is_some_and(|r| {
            let [xs, zs] = [0, 2].map(|axis| surface.extent(axis).map(f64::from));
            let apart = |[low, high]: [f64; 2], range: [i32; 2]| {
                f64::from(range[1]) < low - reach || f64::from(range[0]) > high + reach
            };
            apart(xs, r.x) || apart(zs, r.z)
        });
        if outside || surface.material == CAMERA_BOUNDARY {
            return;
        }
        match surface.kind {
            SurfaceKind::Wall => out.extend(find_leak(
                &self.partition,
                surface,
                self.radius,
                &self.walls,
                |x, z| self.reports(x, z),
            )),
            SurfaceKind::Ceiling => self.march_edges(surface, Approach::Outside, out),
            SurfaceKind::Floor if surface.material == INTANGIBLE => {}
            SurfaceKind::Floor => {
                self.march_edges(surface, Approach::Inside, out);
                let hidden = self.hidden_by(surface);
                if !hidden.is_empty() {
                    self.march_edges(surface, Approach::HiddenFloors(&hidden), out);
                }
            }
        }
    }

    fn hidden_by(&self, surface: &Surface) -> Vec<&'a Surface> {
        let first = surface.vertices[0][1];
        let area = Region::around(surface, 0);
        self.floors
            .iter()
            .copied()
            .filter(|f| {
                f.vertices[0][1] <= first
                    && f.upper_y > surface.lower_y
                    && Region::around(f, 0).meets(&area)
                    && f.id != surface.id
                    && higher_somewhere(f, surface)
            })
            .collect()
    }

    fn march_edges(
        &self,
        surface: &Surface,
        approach: Approach<'_, 'a>,
        out: &mut Vec<InvisibleWall>,
    ) {
        for i in 0..3 {
            let corner = |k: usize| surface.vertices[(i + k) % 3].map(f64::from);
            self.march_edge(surface, [corner(0), corner(1), corner(2)], approach, out);
        }
    }

    fn march_edge(
        &self,
        surface: &Surface,
        [a, b, c]: [[f64; 3]; 3],
        approach: Approach<'_, 'a>,
        out: &mut Vec<InvisibleWall>,
    ) {
        let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
        let long = length(dx, dz);
        if long < SHORT_EDGE {
            return;
        }
        let normal = [-dz / long, dx / long];
        let inwards = normal[0] * (c[0] - a[0]) + normal[1] * (c[2] - a[2]);
        if inwards == 0.0 {
            return;
        }
        let towards_walkable = (inwards < 0.0) != !matches!(approach, Approach::Inside);
        let [px, pz] = normal.map(|n| if towards_walkable { -n } else { n });
        let samples = long.ceil().clamp(1.0, MAX_SAMPLES);
        let mut previous = None;
        for i in 0..=samples as usize {
            let at = i as f64;
            let edge = [a[0] + dx * at / samples, a[2] + dz * at / samples];
            let from = [
                round(edge[0] + px * SIDE_OFFSET),
                round(edge[1] + pz * SIDE_OFFSET),
            ];
            let mut targets: Vec<[i32; 2]> = Vec::with_capacity(3);
            for k in [0.0, 1.0, 2.0] {
                let target = [round(edge[0] - px * k), round(edge[1] - pz * k)];
                if target != from && !targets.contains(&target) {
                    targets.push(target);
                }
            }
            if !targets.iter().any(|t| self.reports(t[0], t[1])) {
                continue;
            }
            let Some(found) = self.sample(surface, approach, from, &targets) else {
                continue;
            };
            let Found { block, column, .. } = found;
            let column = Column {
                x: column[0],
                z: column[1],
                range: block.range,
            };
            let continues = previous.is_some_and(|p| p + 1 == i);
            previous = Some(i);
            match out.last_mut() {
                Some(wall)
                    if continues && (wall.kind, wall.blocker) == (block.kind, block.blocker) =>
                {
                    wall.ends[1] = edge;
                    wall.add(column);
                }
                _ => out.push(InvisibleWall {
                    kind: block.kind,
                    blocker: block.blocker,
                    ends: [edge; 2],
                    columns: vec![column],
                    leak: None,
                }),
            }
        }
    }

    fn sample(
        &self,
        surface: &Surface,
        approach: Approach<'_, 'a>,
        from: [i32; 2],
        targets: &[[i32; 2]],
    ) -> Option<Found<'a>> {
        let above = |s: &Surface| s.plane_height(from[0].into(), from[1].into()).trunc();
        let mut stands_at = None;
        let mut found = match approach {
            Approach::HiddenFloors(floors) => self.step_off_hidden(surface, floors, from, targets),
            Approach::Inside | Approach::Outside => {
                let off_a_floor = matches!(approach, Approach::Inside);
                let seed = if off_a_floor {
                    above(surface) + 1.0
                } else {
                    above(surface) - 79.0
                };
                stands_at = self.standing(from, seed).map(|(height, _)| height);
                stands_at.and_then(|y| self.step_from(y, from, targets, off_a_floor))
            }
        };
        let steep = surface.kind == SurfaceKind::Ceiling && surface.normal[1] > STEEP_CEILING;
        let air_height = f64::from(surface.extent(1)[1]) + AIR_LIFT;
        if found.is_none() && matches!(approach, Approach::Outside) && steep {
            found = targets
                .iter()
                .find_map(|t| Some((self.air_step(*t, from, air_height)?, *t)))
                .filter(|_| self.can_be_at(from, air_height, self.air))
                .map(|(block, column)| Found {
                    block,
                    column,
                    stands_at,
                });
        }
        found.filter(|f| {
            let [x, z] = f.column;
            self.reports(x, z)
                && !self.enters_solid(from, f.column, f.block.range)
                && !self.inside_object(from, f.stands_at.unwrap_or(air_height) + 1.0)
        })
    }

    fn step_off_hidden(
        &self,
        surface: &Surface,
        floors: &[&'a Surface],
        from: [i32; 2],
        targets: &[[i32; 2]],
    ) -> Option<Found<'a>> {
        let height = |s: &Surface, [x, z]: [i32; 2]| s.plane_height(x.into(), z.into());
        floors.iter().find_map(|high| {
            if !high.covers(from[0], from[1]) {
                return None;
            }
            let (y, _) = self
                .standing(from, height(high, from).trunc() + 1.0)
                .filter(|(_, floor)| floor.id == high.id)?;
            targets.iter().find_map(|t| {
                if height(surface, *t) >= height(high, *t) || !high.covers(t[0], t[1]) {
                    return None;
                }
                let block = self.ground_step(y, *t, direction(from, *t))?;
                let falls = block.kind == WallKind::ExposedCeiling
                    && block.floor.is_some_and(|f| f.id == surface.id);
                falls.then_some(Found {
                    block,
                    column: *t,
                    stands_at: Some(y),
                })
            })
        })
    }

    fn step_from(
        &self,
        y: f64,
        from: [i32; 2],
        targets: &[[i32; 2]],
        off_a_floor: bool,
    ) -> Option<Found<'a>> {
        let ground = || {
            targets
                .iter()
                .find_map(|t| Some((self.ground_step(y, *t, direction(from, *t))?, *t)))
        };
        let above = || {
            targets
                .iter()
                .filter(|_| off_a_floor)
                .find_map(|t| Some((self.crack_above(y, from, *t)?, *t)))
        };
        ground()
            .or_else(above)
            .filter(|_| self.can_be_at(from, y, self.ground))
            .map(|(block, column)| Found {
                block,
                column,
                stands_at: Some(y),
            })
    }

    fn standing(&self, [x, z]: [i32; 2], y: f64) -> Option<(f64, &'a Surface)> {
        let (x, z) = (x.into(), z.into());
        let floor = self.partition.floor(x, y, z);
        let surface = floor.surface?;
        let ceiling = self.partition.ceiling(x, floor.height + CEILING_OFFSET, z);
        (ceiling.height - floor.height > self.height).then_some((floor.height, surface))
    }

    fn pushed(&self, x: f64, y: f64, z: f64, pushes: Pushes) -> (Push, Option<i32>) {
        let [first, second] = pushes.offsets;
        let a = self.partition.push(x, y + first, z, pushes.radii[0]);
        let b = self.partition.push(a.x, y + second, a.z, pushes.radii[1]);
        (b, a.top.max(b.top))
    }

    fn pushed_column(&self, [x, z]: [i32; 2], y: f64, pushes: Pushes) -> ([i32; 2], Option<i32>) {
        let (push, top) = self.pushed(x.into(), y, z.into(), pushes);
        ([self.column(push.x), self.column(push.z)], top)
    }

    fn column(&self, coordinate: f64) -> i32 {
        column_of(coordinate, self.engine.scale())
    }

    fn can_be_at(&self, [x, z]: [i32; 2], y: f64, pushes: Pushes) -> bool {
        if self.engine.walls == WallRoutine::Vanilla {
            return true;
        }
        let (x, z) = (f64::from(x), f64::from(z));
        let (push, _) = self.pushed(x, y, z, pushes);
        (push.x - x).abs() < 0.01 && (push.z - z).abs() < 0.01
    }

    fn crack(&self, y: f64, [x, z]: [i32; 2], direction: [f64; 2]) -> Option<Block<'a>> {
        let whole_y = f64::from(self.column(y));
        let (tx, tz) = (f64::from(x), f64::from(z));
        (2..=MAX_CRACK).step_by(2).map(f64::from).find(|ahead| {
            let x = round(tx + direction[0] * ahead);
            let z = round(tz + direction[1] * ahead);
            let floor = self.partition.floor(x.into(), whole_y, z.into());
            floor.surface.is_some()
        })?;
        let mut high = self.floor_above([x, z], y);
        let ceiling = self.partition.ceiling(tx, y + 1.0, tz);
        if ceiling.surface.is_some() && ceiling.height > y && ceiling.height < high {
            high = ceiling.height;
        }
        Some(Block {
            kind: WallKind::OutOfBounds,
            range: [y, high],
            blocker: None,
            floor: None,
        })
    }

    fn crack_above(&self, floor: f64, from: [i32; 2], target: [i32; 2]) -> Option<Block<'a>> {
        let is_missing = |[x, z]: [i32; 2], y: f64| {
            let y = f64::from(self.column(y));
            self.partition
                .floor(x.into(), y, z.into())
                .surface
                .is_none()
        };
        let (landed, _) = self.pushed_column(target, floor, self.ground);
        if landed == target || !is_missing(target, floor) {
            return None;
        }
        let mut y = floor;
        for _ in 0..MAX_CRACK_WALLS {
            if y >= self.sky {
                return None;
            }
            let (landed, top) = self.pushed_column(target, y, self.air);
            if is_missing(landed, y) {
                let (x, z) = (from[0].into(), from[1].into());
                let below = self.partition.floor(x, self.column(y).into(), z);
                below.surface?;
                let ceiling = self.partition.ceiling(x, below.height + CEILING_OFFSET, z);
                if ceiling.surface.is_some() && y + self.height > ceiling.height {
                    return None;
                }
                return self.crack(y, landed, direction(from, target));
            }
            y = Some(f64::from(top?) - self.air.offsets[1] + 1.0).filter(|next| *next > y)?;
        }
        None
    }

    fn ground_step(&self, y: f64, target: [i32; 2], direction: [f64; 2]) -> Option<Block<'a>> {
        let (target, _) = self.pushed_column(target, y, self.ground);
        let (x, z) = (target[0].into(), target[1].into());
        let floor = self.partition.floor(x, self.column(y).into(), z);
        if floor.surface.is_none() {
            return self.crack(y, target, direction);
        }
        let ceiling = self.partition.ceiling(x, floor.height + CEILING_OFFSET, z);
        let feet = if y > floor.height + self.leave_ground {
            y
        } else {
            floor.height
        };
        if feet + self.height < ceiling.height {
            return None;
        }
        Some(Block {
            kind: WallKind::ExposedCeiling,
            range: self.above_ceiling(target, floor.height, ceiling.height),
            blocker: Some(ceiling.surface?.id),
            floor: floor.surface,
        })
    }

    fn air_step(&self, target: [i32; 2], from: [i32; 2], y: f64) -> Option<Block<'a>> {
        let blocked_at = |[x, z]: [i32; 2]| {
            let (x, z) = (x.into(), z.into());
            let floor = self.partition.floor(x, y, z);
            floor.surface?;
            let ceiling = self.partition.ceiling(x, floor.height + CEILING_OFFSET, z);
            let blocker = ceiling.surface.filter(|_| y + self.height > ceiling.height);
            Some((floor.height, ceiling.height, blocker))
        };
        let (_, _, None) = blocked_at(from)? else {
            return None;
        };
        let (target, _) = self.pushed_column(target, y, self.air);
        let (floor, ceiling, Some(blocker)) = blocked_at(target)? else {
            return None;
        };
        if blocker.normal[1] <= STEEP_CEILING {
            return None;
        }
        let range = self.above_ceiling(target, floor, ceiling);
        let top = f64::from(blocker.extent(1)[1]) + self.height;
        (range[1] == self.sky || range[1] > top).then_some(Block {
            kind: WallKind::ExposedCeiling,
            range,
            blocker: Some(blocker.id),
            floor: None,
        })
    }

    fn above_ceiling(&self, column: [i32; 2], floor: f64, ceiling: f64) -> [f64; 2] {
        let low = if floor + self.height >= ceiling {
            floor
        } else {
            ceiling
        };
        [low, self.floor_above(column, ceiling)]
    }

    fn floor_above(&self, [x, z]: [i32; 2], y: f64) -> f64 {
        let mut above: Vec<f64> = self
            .partition
            .floors_at(x, z)
            .into_iter()
            .filter(|(f, height)| *height > y && f.material != INTANGIBLE)
            .map(|(_, height)| height)
            .collect();
        above.sort_by(|a, b| ascending(*a, *b));
        above
            .into_iter()
            .find(|height| {
                self.engine.floors == SurfaceChoice::Extreme || {
                    let found = self.partition.floor(x.into(), height + 1.0, z.into());
                    found.surface.is_some() && found.height >= height - 0.01
                }
            })
            .unwrap_or(self.sky)
    }

    fn enters_solid(&self, from: [i32; 2], to: [i32; 2], range: [f64; 2]) -> bool {
        let middle = (range[0] + range[1]) / 2.0;
        let nearby = Region {
            x: [to[0] - 1, to[0] + 1],
            z: [to[1] - 1, to[1] + 1],
        };
        self.partition.walls_at(to[0], to[1]).any(|w| {
            let in_front = |[x, z]: [i32; 2]| {
                let base = middle * w.normal[1] + w.origin_offset;
                f64::from(x) * w.normal[0] + f64::from(z) * w.normal[2] + base > 0.0
            };
            f64::from(w.upper_y) >= range[0]
                && f64::from(w.lower_y) <= range[1]
                && w.material != CAMERA_BOUNDARY
                && Region::around(w, 0).meets(&nearby)
                && in_front(from)
                && !in_front(to)
        })
    }

    fn inside_object(&self, [x, z]: [i32; 2], y: f64) -> bool {
        self.solids
            .iter()
            .filter(|o| o.region.contains(x, z))
            .any(|o| {
                let (mut above, mut below) = (None, None);
                let (mut above_y, mut below_y) = (f64::INFINITY, f64::NEG_INFINITY);
                for s in o.surfaces.iter().filter(|s| s.covers(x, z)) {
                    let height = s.plane_height(x.into(), z.into());
                    if height > y {
                        if height < above_y {
                            (above, above_y) = (Some(s.kind), height);
                        }
                    } else if height > below_y {
                        (below, below_y) = (Some(s.kind), height);
                    }
                }
                (above, below) == (Some(SurfaceKind::Floor), Some(SurfaceKind::Ceiling))
            })
    }
}

pub(super) fn level_boundary(level: &[Surface], engine: &CollisionEngine) -> f64 {
    engine.boundary.unwrap_or_else(|| boundary_of(level))
}

fn direction(from: [i32; 2], to: [i32; 2]) -> [f64; 2] {
    let [dx, dz] = [0, 1].map(|i| f64::from(to[i] - from[i]));
    let long = (dx * dx + dz * dz).sqrt().max(1.0);
    [dx / long, dz / long]
}

fn higher_somewhere(floor: &Surface, other: &Surface) -> bool {
    let [xs, zs] = [0, 2].map(|axis| {
        let (a, b) = (floor.extent(axis), other.extent(axis));
        [a[0].max(b[0]) - 3, a[1].min(b[1]) + 3].map(f64::from)
    });
    xs.into_iter()
        .flat_map(|x| zs.map(|z| (x, z)))
        .any(|(x, z)| floor.plane_height(x, z) - other.plane_height(x, z) > 0.5)
}

fn solids<'a>(surfaces: &[&'a Surface]) -> Vec<Solid<'a>> {
    surfaces
        .chunk_by(|a, b| a.object == b.object)
        .filter(|of_object| of_object[0].object.is_some())
        .filter_map(|of_object| {
            let surfaces: Vec<_> = of_object
                .iter()
                .copied()
                .filter(|s| s.kind != SurfaceKind::Wall)
                .collect();
            let region = surfaces
                .iter()
                .map(|s| Region::around(s, 0))
                .reduce(|a, b| a.union(&b))?;
            Some(Solid { region, surfaces })
        })
        .collect()
}
