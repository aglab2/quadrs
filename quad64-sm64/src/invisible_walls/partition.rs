use super::engine::{SurfaceChoice, WallRoutine};
use super::surface::{CAMERA_BOUNDARY, INTANGIBLE, Surface, SurfaceKind, to_s16};

const CELLS: usize = 16;
const BINS: usize = 8;
const CELL_MARGIN: f64 = 50.0;
const VANILLA_BOUNDARY: f64 = 8192.0;
const STANDARD_BOUNDARIES: [f64; 3] = [8192.0, 16384.0, 32768.0];
const NO_FLOOR: f64 = -11_000.0;
const NO_CEILING: f64 = 20_000.0;
const HEIGHT_BUFFER: f64 = 78.0;
const INTANGIBLE_DROP: f64 = 200.0;
const MAX_WALL_RADIUS: f64 = 200.0;
const MAX_TOUCHED_WALLS: usize = 4;
const FRAME_CORNER: f64 = -0.9;
const FRAME_MARGIN_GROWTH: f64 = 0.01;

#[derive(Debug, Clone, Copy)]
pub(super) struct Rules {
    pub boundary: f64,
    pub walls: WallRoutine,
    pub floors: SurfaceChoice,
    pub ceilings: SurfaceChoice,
    pub wall_reach: f64,
    pub edge_margin: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Hit<'a> {
    pub surface: Option<&'a Surface>,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Push {
    pub x: f64,
    pub z: f64,
    pub touched: usize,
    pub top: Option<i32>,
}

impl Push {
    fn touch(&mut self, wall: &Surface) {
        if self.touched < MAX_TOUCHED_WALLS {
            self.touched += 1;
            self.top = self.top.max(Some(wall.upper_y));
        }
    }
}

#[derive(Clone, Default)]
struct SurfaceList<'a> {
    all: Vec<&'a Surface>,
    bins: Vec<Vec<&'a Surface>>,
}

type Cell<'a> = [SurfaceList<'a>; 3];

#[derive(Clone, Copy)]
struct Spot {
    cell: usize,
    bin: usize,
}

pub(super) struct Partition<'a> {
    rules: Rules,
    cell_size: f64,
    statics: Vec<Cell<'a>>,
    dynamics: Vec<Cell<'a>>,
}

pub(super) fn boundary_of<'a>(surfaces: impl IntoIterator<Item = &'a Surface>) -> f64 {
    let furthest = surfaces
        .into_iter()
        .flat_map(|s| s.vertices)
        .map(|v| v[0].abs().max(v[2].abs()))
        .max()
        .unwrap_or(0);
    let [.., largest] = STANDARD_BOUNDARIES;
    STANDARD_BOUNDARIES
        .into_iter()
        .find(|b| f64::from(furthest) <= *b)
        .unwrap_or(largest)
}

fn bin_of(offset: f64, cell_size: f64) -> usize {
    ((offset / (cell_size / BINS as f64)).max(0.0) as usize).min(BINS - 1)
}

impl<'a> Partition<'a> {
    pub fn new(surfaces: &[&'a Surface], rules: Rules) -> Self {
        Self::with_cells(surfaces, rules, |_| [true; CELLS * CELLS])
    }

    /// Finds surfaces only in the cells of the given columns.
    pub fn at_columns(surfaces: &[&'a Surface], rules: Rules, columns: &[[i16; 2]]) -> Self {
        Self::with_cells(surfaces, rules, |partition| {
            let mut used = [false; CELLS * CELLS];
            for spot in columns.iter().filter_map(|[x, z]| partition.spot(*x, *z)) {
                used[spot.cell] = true;
            }
            used
        })
    }

    fn with_cells(
        surfaces: &[&'a Surface],
        rules: Rules,
        used: impl FnOnce(&Self) -> [bool; CELLS * CELLS],
    ) -> Self {
        let mut partition = Self {
            rules,
            cell_size: 2.0 * rules.boundary / CELLS as f64,
            statics: Vec::new(),
            dynamics: Vec::new(),
        };
        let used = used(&partition);
        let of_level = surfaces.iter().filter(|s| s.object.is_none());
        partition.statics = partition.file(of_level, &used);
        if surfaces.iter().any(|s| s.object.is_some()) {
            let of_objects = surfaces.iter().filter(|s| s.object.is_some());
            partition.dynamics = partition.file(of_objects, &used);
        }
        partition
    }

    fn file<'b>(
        &self,
        surfaces: impl Iterator<Item = &'b &'a Surface>,
        used: &[bool; CELLS * CELLS],
    ) -> Vec<Cell<'a>>
    where
        'a: 'b,
    {
        let mut cells = vec![Cell::default(); CELLS * CELLS];
        for surface in surfaces {
            let [xs, zs] = [0, 2].map(|axis| {
                let [low, high] = surface.extent(axis).map(f64::from);
                self.lower_cell(low)..=self.upper_cell(high)
            });
            for z in zs {
                for cell in xs.clone().map(|x| z * CELLS + x).filter(|c| used[*c]) {
                    cells[cell][surface.kind as usize].all.push(surface);
                }
            }
        }
        for (index, cell) in cells.iter_mut().enumerate() {
            let first = |s: &&Surface| s.vertices[0][1];
            cell[SurfaceKind::Floor as usize]
                .all
                .sort_by_key(|s| std::cmp::Reverse(first(s) as i16));
            cell[SurfaceKind::Ceiling as usize]
                .all
                .sort_by_key(|s| std::cmp::Reverse((-first(s)) as i16));
            for list in cell.iter_mut().filter(|l| !l.all.is_empty()) {
                list.bins = self.scatter(&list.all, index);
            }
        }
        cells
    }

    fn scatter(&self, surfaces: &[&'a Surface], cell: usize) -> Vec<Vec<&'a Surface>> {
        let mut bins = vec![Vec::new(); BINS * BINS];
        for surface in surfaces {
            let reach = self.reach(surface);
            let [xs, zs] = [(0, cell % CELLS), (2, cell / CELLS)].map(|(axis, index)| {
                let start = index as f64 * self.cell_size - self.rules.boundary;
                let [low, high] = surface.extent(axis).map(f64::from);
                let bin = |at: f64| bin_of(at - start, self.cell_size);
                bin(low - reach[axis / 2])..=bin(high + reach[axis / 2])
            });
            for z in zs {
                for x in xs.clone() {
                    bins[z * BINS + x].push(*surface);
                }
            }
        }
        bins
    }

    fn reach(&self, surface: &Surface) -> [f64; 2] {
        if surface.kind != SurfaceKind::Wall {
            return [0.0; 2];
        }
        let radius = self.rules.wall_reach;
        if self.rules.walls == WallRoutine::Frame {
            return [2.0 * radius + 2.0; 2];
        }
        let along = |normal: f64| (radius / normal.abs() + 1.0).min(self.cell_size);
        if surface.x_projection {
            [along(surface.normal[0]), 1.0]
        } else {
            [1.0, along(surface.normal[2])]
        }
    }

    fn cell_offset(&self, coordinate: f64) -> f64 {
        let offset = coordinate + self.rules.boundary;
        if self.rules.boundary == VANILLA_BOUNDARY {
            f64::from(to_s16(offset)).max(0.0)
        } else {
            offset.max(0.0)
        }
    }

    fn lower_cell(&self, coordinate: f64) -> usize {
        let offset = self.cell_offset(coordinate);
        let index = (offset / self.cell_size) as usize;
        index.saturating_sub(usize::from(offset % self.cell_size < CELL_MARGIN))
    }

    fn upper_cell(&self, coordinate: f64) -> usize {
        let offset = self.cell_offset(coordinate);
        let index = (offset / self.cell_size) as usize;
        let near_end = offset % self.cell_size > self.cell_size - CELL_MARGIN;
        (index + usize::from(near_end)).min(CELLS - 1)
    }

    fn spot(&self, x: i16, z: i16) -> Option<Spot> {
        let boundary = self.rules.boundary;
        let [x, z] = [x, z].map(|c| f64::from(c) + boundary);
        let inside = |c: f64| c > 0.0 && c < 2.0 * boundary;
        if !inside(x) || !inside(z) {
            return None;
        }
        let split = |c: f64| {
            let cell = (c / self.cell_size) as usize & (CELLS - 1);
            (
                cell,
                bin_of(c - cell as f64 * self.cell_size, self.cell_size),
            )
        };
        let ((cell_x, bin_x), (cell_z, bin_z)) = (split(x), split(z));
        Some(Spot {
            cell: cell_z * CELLS + cell_x,
            bin: bin_z * BINS + bin_x,
        })
    }

    fn candidates<'b>(cells: &'b [Cell<'a>], kind: SurfaceKind, spot: Spot) -> &'b [&'a Surface] {
        cells
            .get(spot.cell)
            .and_then(|c| c[kind as usize].bins.get(spot.bin))
            .map_or(&[], Vec::as_slice)
    }

    pub fn floor(&self, x: f64, y: f64, z: f64) -> Hit<'a> {
        let nothing = Hit {
            surface: None,
            height: NO_FLOOR,
        };
        let [x, y, z] = [x, y, z].map(to_s16);
        let Some(spot) = self.spot(x, z) else {
            return nothing;
        };
        let find = |list: &[&'a Surface], y: f64| {
            let mut best = nothing;
            for surface in list.iter().copied() {
                if best.surface.is_some() && f64::from(surface.upper_y) <= best.height
                    || !surface.floor_contains(x.into(), z.into())
                    || surface.material == CAMERA_BOUNDARY
                {
                    continue;
                }
                let height = surface.plane_height(x.into(), z.into());
                if y - (height - HEIGHT_BUFFER) < 0.0 {
                    continue;
                }
                if best.surface.is_none() || height > best.height {
                    best = Hit {
                        surface: Some(surface),
                        height,
                    };
                }
                if self.rules.floors == SurfaceChoice::FirstInList {
                    break;
                }
            }
            best
        };
        let statics = Self::candidates(&self.statics, SurfaceKind::Floor, spot);
        let mut hit = find(statics, y.into());
        if hit.surface.is_some_and(|s| s.material == INTANGIBLE) {
            let below = find(statics, (hit.height - INTANGIBLE_DROP).trunc());
            hit = Hit {
                surface: below.surface,
                height: below.surface.map_or(hit.height, |_| below.height),
            };
        }
        let dynamic = find(
            Self::candidates(&self.dynamics, SurfaceKind::Floor, spot),
            y.into(),
        );
        if dynamic.height > hit.height {
            dynamic
        } else {
            hit
        }
    }

    pub fn ceiling(&self, x: f64, y: f64, z: f64) -> Hit<'a> {
        let nothing = Hit {
            surface: None,
            height: NO_CEILING,
        };
        let [x, y, z] = [x, y, z].map(to_s16);
        let Some(spot) = self.spot(x, z) else {
            return nothing;
        };
        let find = |list: &[&'a Surface]| {
            let mut best = nothing;
            for surface in list.iter().copied() {
                if best.surface.is_some() && f64::from(surface.lower_y) >= best.height
                    || !surface.ceiling_contains(x.into(), z.into())
                    || surface.material == CAMERA_BOUNDARY
                {
                    continue;
                }
                let height = surface.plane_height(x.into(), z.into());
                if f64::from(y) - (height + HEIGHT_BUFFER) > 0.0 {
                    continue;
                }
                if best.surface.is_none() || height < best.height {
                    best = Hit {
                        surface: Some(surface),
                        height,
                    };
                }
                if self.rules.ceilings == SurfaceChoice::FirstInList {
                    break;
                }
            }
            best
        };
        let hit = find(Self::candidates(&self.statics, SurfaceKind::Ceiling, spot));
        let dynamic = find(Self::candidates(&self.dynamics, SurfaceKind::Ceiling, spot));
        if dynamic.height < hit.height {
            dynamic
        } else {
            hit
        }
    }

    pub fn floors_at(&self, x: i32, z: i32) -> Vec<(&'a Surface, f64)> {
        let [x, z] = [x, z].map(|c| c as i16);
        let Some(spot) = self.spot(x, z) else {
            return Vec::new();
        };
        [&self.dynamics, &self.statics]
            .into_iter()
            .flat_map(|cells| Self::candidates(cells, SurfaceKind::Floor, spot))
            .filter(|s| s.material != CAMERA_BOUNDARY && s.floor_contains(x.into(), z.into()))
            .map(|s| (*s, s.plane_height(x.into(), z.into())))
            .collect()
    }

    pub fn walls_at(&self, x: i32, z: i32) -> impl Iterator<Item = &'a Surface> {
        let spot = self.spot(x as i16, z as i16);
        [&self.statics, &self.dynamics]
            .into_iter()
            .filter_map(move |cells| Some(Self::candidates(cells, SurfaceKind::Wall, spot?)))
            .flatten()
            .copied()
    }

    pub fn push(&self, x: f64, y: f64, z: f64, radius: f64) -> Push {
        let mut push = Push {
            x,
            z,
            touched: 0,
            top: None,
        };
        let Some(spot) = self.spot(to_s16(x), to_s16(z)) else {
            return push;
        };
        let mut binned = radius <= self.rules.wall_reach;
        for cells in [&self.dynamics, &self.statics] {
            let Some(cell) = cells.get(spot.cell) else {
                continue;
            };
            let all = &cell[SurfaceKind::Wall as usize].all;
            let near = Self::candidates(cells, SurfaceKind::Wall, spot);
            let list = if binned { near } else { all };
            let pushes = match self.rules.walls {
                WallRoutine::Vanilla => push_out(list, &mut push, y, radius),
                WallRoutine::Frame => {
                    let before = push;
                    let pushes = self.frame_push_out(list, &mut push, y, radius);
                    if binned && pushes > 1 {
                        push = before;
                        self.frame_push_out(all, &mut push, y, radius)
                    } else {
                        pushes
                    }
                }
            };
            binned &= pushes == 0;
        }
        push
    }

    fn frame_push_out(&self, walls: &[&Surface], push: &mut Push, y: f64, radius: f64) -> usize {
        let mut margin = radius - self.rules.edge_margin;
        let radius = radius.min(MAX_WALL_RADIUS);
        let mut pushes = 0;
        for wall in walls {
            if y < f64::from(wall.lower_y) || y > f64::from(wall.upper_y) {
                continue;
            }
            let offset = wall.plane_distance(push.x, y, push.z);
            if offset < 0.0 || offset > radius || wall.material == CAMERA_BOUNDARY {
                continue;
            }
            let [a, b, c] = wall.vertices.map(|v| v.map(f64::from));
            let point = [push.x, y, push.z];
            if on_face([a, b, c], point) {
                push.x += wall.normal[0] * (radius - offset);
                push.z += wall.normal[2] * (radius - offset);
                push.touch(wall);
                pushes += 1;
                continue;
            }
            let edge = [(a, b), (a, c), (b, c)]
                .into_iter()
                .find_map(|(from, to)| edge_push(from, to, point, margin, wall.normal));
            let Some(([dx, dz], touches)) = edge else {
                continue;
            };
            push.x += dx;
            push.z += dz;
            margin += FRAME_MARGIN_GROWTH;
            if touches {
                push.touch(wall);
            }
            pushes += 1;
        }
        pushes
    }
}

fn push_out(walls: &[&Surface], push: &mut Push, y: f64, radius: f64) -> usize {
    let Push { x, z, .. } = *push;
    let radius = radius.min(MAX_WALL_RADIUS);
    let mut pushes = 0;
    for wall in walls {
        if y < f64::from(wall.lower_y) || y > f64::from(wall.upper_y) {
            continue;
        }
        let offset = wall.plane_distance(x, y, z);
        if offset < -radius || offset > radius {
            continue;
        }
        let (corners, at, front) = if wall.x_projection {
            (wall.vertices.map(|v| -v[2]), -z, wall.normal[0] > 0.0)
        } else {
            (wall.vertices.map(|v| v[0]), x, wall.normal[2] > 0.0)
        };
        let misses = (0..3).any(|i| {
            let next = (i + 1) % 3;
            let [y1, y2] = [i, next].map(|v| f64::from(wall.vertices[v][1]));
            let [w1, w2] = [i, next].map(|v| f64::from(corners[v]));
            let turn = (y1 - y) * (w2 - w1) - (w1 - at) * (y2 - y1);
            if front { turn > 0.0 } else { turn < 0.0 }
        });
        if misses || wall.material == CAMERA_BOUNDARY {
            continue;
        }
        push.x += wall.normal[0] * (radius - offset);
        push.z += wall.normal[2] * (radius - offset);
        push.touch(wall);
        pushes += 1;
    }
    pushes
}

fn on_face([a, b, c]: [[f64; 3]; 3], point: [f64; 3]) -> bool {
    let from_a = |p: [f64; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let [e0, e1, to_point] = [b, c, point].map(from_a);
    let (d00, d01, d11) = (dot(e0, e0), dot(e0, e1), dot(e1, e1));
    let (d20, d21) = (dot(to_point, e0), dot(to_point, e1));
    let inverse = 1.0 / (d00 * d11 - d01 * d01);
    let v = (d11 * d20 - d01 * d21) * inverse;
    let w = (d00 * d21 - d01 * d20) * inverse;
    v >= 0.0 && w >= 0.0 && v + w <= 1.0
}

fn edge_push(
    from: [f64; 3],
    to: [f64; 3],
    point: [f64; 3],
    margin: f64,
    normal: [f64; 3],
) -> Option<([f64; 2], bool)> {
    let edge = [0, 1, 2].map(|i| to[i] - from[i]);
    let offset = [0, 1, 2].map(|i| point[i] - from[i]);
    if edge[1] == 0.0 {
        return None;
    }
    let t = offset[1] / edge[1];
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let [dx, dz] = [0, 2].map(|i| edge[i] * t - offset[i]);
    let distance = (dx * dx + dz * dz).sqrt();
    let excess = distance - margin;
    if excess > 0.0 {
        return None;
    }
    if distance == 0.0 {
        return Some(([normal[0] * margin, normal[2] * margin], true));
    }
    let [dx, dz] = [dx, dz].map(|d| d * (excess / distance));
    let glancing = dx * normal[0] + dz * normal[2] < FRAME_CORNER * excess;
    Some(([dx, dz], !glancing))
}
