use super::engine::CollisionEngine;
use crate::collision::{CollisionMap, CollisionTriangles};
use std::cmp::Ordering;

pub(super) const CAMERA_BOUNDARY: u16 = 0x72;
pub(super) const INTANGIBLE: u16 = 0x12;
const X_PROJECTION_NORMAL: f64 = 0.707;
const WIDEST_WALL_THRESHOLD: f64 = 0.05;
const DEGENERATE_LENGTH: f64 = 0.0001;
const HEIGHT_BUFFER: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SurfaceKind {
    Floor,
    Ceiling,
    Wall,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Surface {
    pub id: u32,
    pub object: Option<u32>,
    pub material: u16,
    pub kind: SurfaceKind,
    pub x_projection: bool,
    pub lower_y: i32,
    pub upper_y: i32,
    pub corners: [[i16; 3]; 3],
    pub vertices: [[i32; 3]; 3],
    pub normal: [f64; 3],
    pub origin_offset: f64,
}

pub(super) fn to_s16(value: f64) -> i16 {
    value as i64 as i16
}

pub(super) fn round(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

pub(super) fn length(x: f64, z: f64) -> f64 {
    let largest = x.abs().max(z.abs());
    if largest == 0.0 {
        return 0.0;
    }
    let (mut sum, mut lost) = (0.0, 0.0);
    for part in [x, z].map(|v| v.abs() / largest) {
        let term = part * part - lost;
        let next = sum + term;
        lost = (next - sum) - term;
        sum = next;
    }
    f64::sqrt(sum) * largest
}

impl Surface {
    fn new(
        id: u32,
        object: Option<u32>,
        material: u16,
        corners: [[i16; 3]; 3],
        engine: &CollisionEngine,
    ) -> Option<Self> {
        let vertices = corners.map(|v| v.map(|c| i32::from(c >> engine.shift)));
        let edge = |a: usize, b: usize| [0, 1, 2].map(|i| vertices[b][i] - vertices[a][i]);
        let (first, second) = (edge(0, 1), edge(1, 2));
        let cross = |a: usize, b: usize| {
            first[a]
                .wrapping_mul(second[b])
                .wrapping_sub(first[b].wrapping_mul(second[a])) as f32
        };
        let normal = [cross(1, 2), cross(2, 0), cross(0, 1)];
        let [x, y, z] = normal;
        let size = (x * x + y * y + z * z).sqrt();
        if f64::from(size) < DEGENERATE_LENGTH {
            return None;
        }
        let normal = normal.map(|n| n * (1.0 / size));
        let at = vertices[0].map(|c| c as f32);
        let origin_offset = -(normal[0] * at[0] + normal[1] * at[1] + normal[2] * at[2]);
        let heights = vertices.map(|v| v[1]);
        let low = heights.into_iter().min()? - HEIGHT_BUFFER;
        let high = heights.into_iter().max()? + HEIGHT_BUFFER;
        let normal = normal.map(f64::from);
        Some(Self {
            id,
            object,
            material,
            kind: if normal[1] > engine.wall_threshold {
                SurfaceKind::Floor
            } else if normal[1] < -engine.wall_threshold {
                SurfaceKind::Ceiling
            } else {
                SurfaceKind::Wall
            },
            x_projection: normal[1].abs() <= WIDEST_WALL_THRESHOLD
                && normal[0].abs() > X_PROJECTION_NORMAL,
            lower_y: i32::from(low as i16),
            upper_y: i32::from(high as i16),
            corners,
            vertices,
            normal,
            origin_offset: origin_offset.into(),
        })
    }

    pub fn build(
        vertices: &[[i16; 3]],
        surfaces: &[CollisionTriangles],
        object: Option<u32>,
        first_id: u32,
        engine: &CollisionEngine,
    ) -> Vec<Self> {
        surfaces
            .iter()
            .flat_map(|s| s.indices.iter().map(|t| (s.kind, t)))
            .filter_map(|(kind, t)| {
                let [a, b, c] = t.map(|i| vertices.get(usize::from(i)).copied());
                Self::new(0, object, kind, [a?, b?, c?], engine)
            })
            .zip(first_id..)
            .map(|(surface, id)| Self { id, ..surface })
            .collect()
    }

    pub fn of_map(map: &CollisionMap, engine: &CollisionEngine) -> Vec<Self> {
        Self::build(&map.vertices, &map.surfaces, None, 0, engine)
    }

    pub fn plane_height(&self, x: f64, z: f64) -> f64 {
        let [nx, ny, nz] = self.normal;
        -(x * nx + z * nz + self.origin_offset) / ny
    }

    pub fn plane_distance(&self, x: f64, y: f64, z: f64) -> f64 {
        let [nx, ny, nz] = self.normal;
        nx * x + ny * y + nz * z + self.origin_offset
    }

    pub fn extent(&self, axis: usize) -> [i32; 2] {
        let [a, b, c] = self.vertices.map(|v| v[axis]);
        [a.min(b).min(c), a.max(b).max(c)]
    }

    fn all_turns(&self, x: i32, z: i32, inside: impl Fn(i32) -> bool) -> bool {
        (0..3).all(|i| {
            let ([ax, _, az], [bx, _, bz]) = (self.vertices[i], self.vertices[(i + 1) % 3]);
            inside(
                (az - z)
                    .wrapping_mul(bx - ax)
                    .wrapping_sub((ax - x).wrapping_mul(bz - az)),
            )
        })
    }

    pub fn floor_contains(&self, x: i32, z: i32) -> bool {
        self.all_turns(x, z, |turn| turn >= 0)
    }

    pub fn ceiling_contains(&self, x: i32, z: i32) -> bool {
        self.all_turns(x, z, |turn| turn <= 0)
    }

    pub fn covers(&self, x: i32, z: i32) -> bool {
        let turns = [0, 1, 2].map(|i| {
            let [[ax, _, az], [bx, _, bz]] =
                [i, (i + 1) % 3].map(|v| self.vertices[v].map(i64::from));
            (bx - ax) * (i64::from(z) - az) - (bz - az) * (i64::from(x) - ax)
        });
        turns.iter().all(|t| *t >= 0) || turns.iter().all(|t| *t <= 0)
    }
}

pub(super) fn ascending(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(vertices: [[i16; 3]; 3]) -> Option<Surface> {
        Surface::new(0, None, 0, vertices, &CollisionEngine::default())
    }

    #[test]
    fn surfaces_are_sorted_by_their_normal() {
        let floor = surface([[0, 7, 0], [0, 7, 100], [100, 7, 0]]).unwrap();
        assert_eq!(
            (floor.kind, floor.lower_y, floor.upper_y),
            (SurfaceKind::Floor, 2, 12)
        );
        assert_eq!(floor.plane_height(10.0, 10.0), 7.0);
        assert!(floor.floor_contains(10, 10) && !floor.floor_contains(90, 90));
        let ceiling = surface([[0, 7, 0], [100, 7, 0], [0, 7, 100]]).unwrap();
        assert_eq!(ceiling.kind, SurfaceKind::Ceiling);
        assert!(ceiling.ceiling_contains(10, 10));
        let wall = surface([[0, 0, 0], [0, 100, 0], [0, 0, 100]]).unwrap();
        assert_eq!((wall.kind, wall.x_projection), (SurfaceKind::Wall, true));
        assert!(surface([[0, 0, 0], [1, 1, 1], [2, 2, 2]]).is_none());
    }

    #[test]
    fn lengths_of_whole_triangles_are_whole() {
        assert_eq!(length(3.0, -4.0), 5.0);
        assert_eq!(length(0.0, 0.0), 0.0);
    }
}
