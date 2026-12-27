use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollisionTriangles {
    pub kind: u16,
    pub indices: Vec<[u16; 3]>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollisionMap {
    pub vertices: Vec<[i16; 3]>,
    pub surfaces: Vec<CollisionTriangles>,
}

fn height_at(p: [[f32; 3]; 3], x: f32, z: f32) -> f32 {
    let [a, b, c] = p;
    let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
    let l1 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / det;
    let l2 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / det;
    let l3 = 1.0 - l1 - l2;
    l1 * a[1] + l2 * b[1] + l3 * c[1]
}

fn is_floor(p: [[f32; 3]; 3]) -> bool {
    let [a, b, c] = p.map(|v| v.map(f64::from));
    let [u, v] = [b, c].map(|p| [p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
    let normal = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
    normal[1] > 0.01 * length
}

fn floor_covers(p: [[f32; 3]; 3], x: f32, z: f32) -> bool {
    let [x, z] = [x, z].map(f64::from);
    let [a, b, c] = p.map(|v| v.map(f64::from));
    [(a, b), (b, c), (c, a)]
        .into_iter()
        .all(|(p, q)| (q[2] - p[2]) * (x - p[0]) - (q[0] - p[0]) * (z - p[2]) >= 0.0)
}

impl CollisionMap {
    pub fn triangle_count(&self) -> usize {
        self.surfaces.iter().map(|s| s.indices.len()).sum()
    }

    pub fn triangles(&self) -> impl Iterator<Item = [[f32; 3]; 3]> + '_ {
        self.surfaces
            .iter()
            .flat_map(|s| &s.indices)
            .filter_map(|t| {
                let [a, b, c] = t.map(|i| self.vertices.get(i as usize).copied());
                Some([a?, b?, c?].map(|v| v.map(f32::from)))
            })
    }

    pub fn drop_to_ground(&self, position: [i16; 3]) -> i16 {
        let [x, y, z] = position.map(f32::from);
        self.triangles()
            .filter(|t| is_floor(*t) && floor_covers(*t, x, z))
            .map(|t| height_at(t, x, z))
            .fold(None, |best: Option<f32>, h| match best {
                Some(b) if (y - b).abs() <= (y - h).abs() => Some(b),
                _ => Some(h),
            })
            .map_or(position[1], |h| h as i32 as i16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floors() -> CollisionMap {
        CollisionMap {
            vertices: vec![
                [-100, 0, -100],
                [100, 0, -100],
                [0, 0, 100],
                [-100, 500, -100],
                [100, 500, -100],
                [0, 500, 100],
            ],
            surfaces: vec![CollisionTriangles {
                kind: 0,
                indices: vec![[0, 2, 1], [3, 5, 4], [0, 1, 99]],
            }],
        }
    }

    #[test]
    fn drops_to_the_nearest_floor_in_either_direction() {
        let map = floors();
        assert_eq!(map.drop_to_ground([0, 100, 0]), 0);
        assert_eq!(map.drop_to_ground([0, 400, 0]), 500);
        assert_eq!(map.drop_to_ground([0, -900, 0]), 0);
    }

    #[test]
    fn ceilings_are_not_ground() {
        let mut map = floors();
        map.surfaces[0].indices[1] = [3, 4, 5];
        assert_eq!(map.drop_to_ground([0, 400, 0]), 0);
    }

    #[test]
    fn edges_shared_by_two_floors_have_no_gap() {
        let map = CollisionMap {
            vertices: vec![
                [-100, 500, -100],
                [100, 500, -100],
                [100, 500, 100],
                [-100, 500, 100],
                [-1000, 0, -1000],
                [0, 0, 1000],
                [1000, 0, -1000],
            ],
            surfaces: vec![CollisionTriangles {
                kind: 0,
                indices: vec![[0, 2, 1], [0, 3, 2], [4, 5, 6]],
            }],
        };
        for at in [-100, -50, 0, 50, 100] {
            assert_eq!(map.drop_to_ground([at, 500, at]), 500);
        }
    }

    #[test]
    fn keeps_height_outside_the_map() {
        assert_eq!(floors().drop_to_ground([5000, 123, 0]), 123);
        assert_eq!(CollisionMap::default().drop_to_ground([0, -7, 0]), -7);
    }

    #[test]
    fn triangles_with_bad_indices_are_ignored() {
        assert_eq!(floors().triangle_count(), 3);
        assert_eq!(floors().triangles().count(), 2);
    }
}
