use super::partition::Partition;
use super::surface::{Surface, ascending, length};
use super::{Column, InvisibleWall, Leak, WallKind};

const MIN_HORIZONTAL_NORMAL: f64 = 0.5;
const MIN_STRIP_WIDTH: f64 = 0.75;
const MIN_DEPTH_SHARE: f64 = 0.2;
const MIN_ALONG: f64 = 1e-3;
const MIN_CROSS_SECTION: f64 = 0.5;
const SAME_FACE_NORMAL: f64 = 0.998;
const SAME_FACE_DISTANCE: f64 = 2.0;
const MAX_FACE_GAP: f64 = 1.0;
const MAX_LEVELS: f64 = 8.0;
const STRIP_PIECES: usize = 4;
const VERTEX_NUDGE: f64 = 1e-3;
const STRIP_LIFT: f64 = 3.0;
const MAX_UNEVENNESS: f64 = 3.0;

struct Strip {
    end: [f64; 2],
    into: [f64; 2],
    length: f64,
    along: f64,
}

struct LeakyWall<'a> {
    wall: &'a Surface,
    outwards: [f64; 2],
    lean: f64,
}

fn cross_section(wall: &Surface, y: f64) -> Option<[[f64; 2]; 2]> {
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(3);
    for i in 0..3 {
        let [a, b] = [i, (i + 1) % 3].map(|v| wall.vertices[v].map(f64::from));
        if (a[1] - y) * (b[1] - y) > 0.0 || a[1] == b[1] {
            continue;
        }
        let t = (y - a[1]) / (b[1] - a[1]);
        points.push([a[0] + t * (b[0] - a[0]), a[2] + t * (b[2] - a[2])]);
    }
    let mut best = None;
    let mut longest = 0.0;
    for (i, a) in points.iter().enumerate() {
        for b in &points[i + 1..] {
            let long = length(b[0] - a[0], b[1] - a[1]);
            if long > longest {
                longest = long;
                best = Some([*a, *b]);
            }
        }
    }
    best.filter(|_| longest > MIN_CROSS_SECTION)
}

fn same_face<'a>(wall: &'a Surface, walls: &[&'a Surface]) -> Vec<&'a Surface> {
    let center =
        [0, 1, 2].map(|i| f64::from(wall.vertices.iter().map(|v| v[i]).sum::<i32>()) / 3.0);
    let [nx, ny, nz] = wall.normal;
    walls
        .iter()
        .copied()
        .filter(|w| {
            let [mx, my, mz] = w.normal;
            w.id == wall.id
                || nx * mx + ny * my + nz * mz >= SAME_FACE_NORMAL
                    && w.plane_distance(center[0], center[1], center[2]).abs() <= SAME_FACE_DISTANCE
        })
        .collect()
}

impl Strip {
    fn at(&self, into: f64, outwards: [f64; 2], out: f64) -> [f64; 2] {
        [0, 1].map(|i| self.end[i] + self.into[i] * into + outwards[i] * out)
    }

    fn face_length(&self, face: &[&Surface], y: f64) -> f64 {
        let mut spans: Vec<[f64; 2]> = face
            .iter()
            .filter_map(|w| cross_section(w, y))
            .map(|points| {
                let [a, b] = points.map(|p| {
                    (p[0] - self.end[0]) * self.into[0] + (p[1] - self.end[1]) * self.into[1]
                });
                [a.min(b), a.max(b)]
            })
            .collect();
        spans.sort_by(|a, b| ascending(a[0], b[0]));
        let mut end = 0.0;
        for [from, to] in spans {
            if from > end + MAX_FACE_GAP {
                break;
            }
            end = f64::max(end, to);
        }
        end
    }
}

impl<'a> LeakyWall<'a> {
    fn new(wall: &'a Surface, radius: f64) -> Option<Self> {
        let [nx, _, nz] = wall.normal;
        let horizontal = length(nx, nz);
        if horizontal < MIN_HORIZONTAL_NORMAL {
            return None;
        }
        let outwards = [nx / horizontal, nz / horizontal];
        let lean = outwards[usize::from(wall.x_projection)];
        (lean.abs() * radius >= MIN_STRIP_WIDTH).then_some(Self {
            wall,
            outwards,
            lean,
        })
    }

    fn strip(&self, y: f64) -> Option<Strip> {
        let [a, b] = cross_section(self.wall, y)?;
        let axis = usize::from(self.wall.x_projection);
        let first_is_end = self.lean.signum() * (a[axis] - b[axis]) > 0.0;
        let (end, far) = if first_is_end { (a, b) } else { (b, a) };
        let long = length(far[0] - end[0], far[1] - end[1]);
        let into = [(far[0] - end[0]) / long, (far[1] - end[1]) / long];
        let along = into[axis].abs();
        (along >= MIN_ALONG).then_some(Strip {
            end,
            into,
            length: long,
            along,
        })
    }

    fn is_suspect(&self, partition: &Partition, radius: f64, low: f64, high: f64) -> bool {
        [1.0 / 3.0, 2.0 / 3.0].into_iter().any(|share| {
            let y = low + share * (high - low);
            let Some(strip) = self.strip(y) else {
                return false;
            };
            [0.3, 0.6, 0.9].into_iter().any(|depth| {
                let out = depth * radius;
                let into = strip.length.min(0.5 * out * self.lean.abs() / strip.along);
                let [x, z] = strip.at(into, self.outwards, out);
                partition.push(x, y, z, radius).touched == 0
            })
        })
    }

    fn drawn(&self, face: &[&Surface], width: f64, range: [f64; 2]) -> Leak {
        let line = |cut: f64, y: f64| {
            let strip = self.strip(cut)?;
            let shown = width.min(strip.length.max(strip.face_length(face, cut)));
            let far = strip.at(shown, [0.0; 2], 0.0);
            Some([strip.end, far].map(|[x, z]| [x, y, z]))
        };
        let mut cuts = range.to_vec();
        cuts.extend(
            self.wall
                .vertices
                .iter()
                .map(|v| f64::from(v[1]))
                .filter(|y| *y > range[0] && *y < range[1]),
        );
        cuts.sort_by(|a, b| ascending(*a, *b));
        let mut triangles = Vec::new();
        for band in cuts.windows(2) {
            let (low, tall) = (band[0], band[1] - band[0]);
            if tall < VERTEX_NUDGE * 4.0 {
                continue;
            }
            for k in 0..STRIP_PIECES {
                let height = |k: usize| low + tall * k as f64 / STRIP_PIECES as f64;
                let (bottom, top) = (height(k), height(k + 1));
                let above_vertex = if k == 0 { VERTEX_NUDGE } else { 0.0 };
                let below_vertex = if k + 1 == STRIP_PIECES {
                    VERTEX_NUDGE
                } else {
                    0.0
                };
                let (Some([a, b]), Some([d, c])) = (
                    line(bottom + above_vertex, bottom),
                    line(top - below_vertex, top),
                ) else {
                    continue;
                };
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        let unevenness = triangles
            .iter()
            .flatten()
            .flat_map(|p| face.iter().map(|w| -w.plane_distance(p[0], p[1], p[2])))
            .fold(0.0, f64::max);
        let lift = unevenness.min(MAX_UNEVENNESS) + STRIP_LIFT;
        Leak {
            share: 0.0,
            triangles,
            lift: self.wall.normal.map(|n| n * lift),
        }
    }
}

pub(super) fn find_leak(
    partition: &Partition,
    wall: &Surface,
    radius: f64,
    walls: &[&Surface],
    reports: impl Fn(i32, i32) -> bool,
) -> Option<InvisibleWall> {
    let leaky = LeakyWall::new(wall, radius)?;
    let [low, high] = wall.extent(1).map(f64::from);
    let tall = high - low;
    if tall < 1.0 || !leaky.is_suspect(partition, radius, low, high) {
        return None;
    }
    let outwards = leaky.outwards;
    let across = outwards[usize::from(!wall.x_projection)].abs();
    let width = radius * leaky.lean.abs() / across;
    let levels = (tall / radius).ceil().clamp(2.0, MAX_LEVELS);
    let half_band = tall / levels / 2.0;
    let face = same_face(wall, walls);
    let mut leak = InvisibleWall {
        kind: WallKind::LeakyWall,
        blocker: Some(wall.id),
        ends: [[0.0; 2]; 2],
        columns: Vec::new(),
        leak: None,
    };
    let (mut deepest, mut share) = (0.0, 0.0);
    for level in 0..levels as usize {
        let y = low + (level as f64 + 0.5) / levels * tall;
        let Some(strip) = leaky.strip(y) else {
            continue;
        };
        leak.ends = [strip.end; 2];
        let reach = strip
            .length
            .min(radius * leaky.lean.abs() / strip.along + 1.0);
        let corners = [(0.0, 0.0), (reach, 0.0), (0.0, radius), (reach, radius)]
            .map(|(into, out)| strip.at(into, outwards, out));
        let [xs, zs] = [0, 1].map(|axis| {
            let values = corners.map(|c| c[axis]);
            let low = values.into_iter().fold(f64::INFINITY, f64::min);
            let high = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
            low.floor() as i32..=high.floor() as i32
        });
        let mut leaks_here = false;
        for x in xs {
            for z in zs.clone() {
                let [px, pz] = [x, z].map(|c| f64::from(c) + 0.5);
                let offset = wall.plane_distance(px, y, pz);
                let foot =
                    (px - strip.end[0]) * strip.into[0] + (pz - strip.end[1]) * strip.into[1];
                if !reports(x, z)
                    || offset <= 0.0
                    || offset >= radius
                    || foot < 0.0
                    || foot > strip.length
                    || partition.floor(x.into(), y, z.into()).surface.is_none()
                    || partition.push(px, y, pz, radius).touched > 0
                {
                    continue;
                }
                leaks_here = true;
                deepest = f64::max(deepest, radius - offset);
                leak.columns.push(Column {
                    x,
                    z,
                    range: [low.max(y - half_band), high.min(y + half_band)],
                });
            }
        }
        if leaks_here {
            let run = strip.face_length(&face, y);
            let covered = if run > 0.0 {
                (width / run).min(1.0)
            } else {
                1.0
            };
            share = f64::max(share, covered);
        }
    }
    if leak.columns.is_empty() || deepest < radius * MIN_DEPTH_SHARE {
        return None;
    }
    leak.join_columns();
    let ranges = || leak.columns.iter().map(|c| c.range);
    let range = [
        ranges().map(|r| r[0]).fold(f64::INFINITY, f64::min),
        ranges().map(|r| r[1]).fold(f64::NEG_INFINITY, f64::max),
    ];
    leak.leak = Some(Leak {
        share,
        ..leaky.drawn(&face, width, range)
    });
    Some(leak)
}
