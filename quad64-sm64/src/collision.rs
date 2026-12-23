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

fn covers(p: [[f32; 3]; 3], x: f32, z: f32) -> bool {
    let [a, b, c] = p;
    let mut s = a[2] * c[0] - a[0] * c[2] + (c[2] - a[2]) * x + (a[0] - c[0]) * z;
    let mut t = a[0] * b[2] - a[2] * b[0] + (a[2] - b[2]) * x + (b[0] - a[0]) * z;
    if (s < 0.0) != (t < 0.0) {
        return false;
    }
    let mut area = -b[2] * c[0] + a[2] * (c[0] - b[0]) + a[0] * (b[2] - c[2]) + b[0] * c[2];
    if area < 0.0 {
        s = -s;
        t = -t;
        area = -area;
    }
    s > 0.0 && t > 0.0 && s + t <= area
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
            .filter(|t| covers(*t, x, z))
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
                indices: vec![[0, 1, 2], [3, 5, 4], [0, 1, 99]],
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
