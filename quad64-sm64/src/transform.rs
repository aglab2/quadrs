use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub linear: [[f32; 3]; 3],
    pub translation: [f32; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0; 3],
        }
    }
}

impl Transform {
    pub fn translate(translation: [i16; 3]) -> Self {
        Self::rotate_translate([0; 3], translation)
    }

    pub fn scale(factor: f32) -> Self {
        Self {
            linear: Self::default().linear.map(|row| row.map(|c| c * factor)),
            ..Self::default()
        }
    }

    pub fn rotate_translate(degrees: [i16; 3], translation: [i16; 3]) -> Self {
        Self::from_angles(
            degrees.map(|d| ((i32::from(d) << 15) / 180) as i16),
            translation.map(f32::from),
        )
    }

    pub fn from_angles(angles: [i16; 3], translation: [f32; 3]) -> Self {
        let [(sx, cx), (sy, cy), (sz, cz)] =
            angles.map(|a| (f64::from(a) * PI / 32768.0).sin_cos());
        let linear = [
            [sy * sz * sx + cy * cz, sy * cz * sx - cy * sz, cx * sy],
            [cx * sz, cx * cz, -sx],
            [cy * sz * sx - sy * cz, cy * cz * sx + sy * sz, cx * cy],
        ];
        Self {
            linear: linear.map(|row| row.map(|c| c as f32)),
            translation,
        }
    }

    /// The game turns animated parts around x first, then y and z, unlike everything else.
    pub fn turned_part(angles: [i16; 3], translation: [f32; 3]) -> Self {
        let [(sx, cx), (sy, cy), (sz, cz)] =
            angles.map(|a| (f64::from(a) * PI / 32768.0).sin_cos());
        let linear = [
            [cy * cz, sx * sy * cz - cx * sz, cx * sy * cz + sx * sz],
            [cy * sz, sx * sy * sz + cx * cz, cx * sy * sz - sx * cz],
            [-sy, sx * cy, cx * cy],
        ];
        Self {
            linear: linear.map(|row| row.map(|c| c as f32)),
            translation,
        }
    }

    pub fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        let rotated = self.rotate(p);
        [0, 1, 2].map(|i| rotated[i] + self.translation[i])
    }

    pub fn then_local(&self, local: &Self) -> Self {
        Self {
            linear: [0, 1, 2].map(|row| {
                [0, 1, 2].map(|column| {
                    (0..3)
                        .map(|k| self.linear[row][k] * local.linear[k][column])
                        .sum()
                })
            }),
            translation: self.apply(local.translation),
        }
    }

    pub(crate) fn rotate(&self, p: [f32; 3]) -> [f32; 3] {
        self.linear
            .map(|row| row[0] * p[0] + row[1] * p[1] + row[2] * p[2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) {
        assert!(
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3),
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn rotates_around_z_then_x_then_y_like_the_engine() {
        close(
            Transform::rotate_translate([90, 0, 0], [0; 3]).apply([1.0, 2.0, 3.0]),
            [1.0, -3.0, 2.0],
        );
        close(
            Transform::rotate_translate([0, 90, 0], [0; 3]).apply([1.0, 2.0, 3.0]),
            [3.0, 2.0, -1.0],
        );
        close(
            Transform::rotate_translate([90, 90, 90], [10, 0, 0]).apply([1.0, 2.0, 3.0]),
            [11.0, -3.0, 2.0],
        );
    }

    #[test]
    fn turns_animated_parts_around_x_then_y_then_z() {
        let quarter = 0x4000;
        for (angles, want) in [
            ([quarter, 0, 0], [1.0, -3.0, 2.0]),
            ([quarter, quarter, 0], [2.0, -3.0, -1.0]),
            ([quarter, quarter, quarter], [3.0, 2.0, -1.0]),
        ] {
            close(
                Transform::turned_part(angles, [0.0; 3]).apply([1.0, 2.0, 3.0]),
                want,
            );
        }
    }

    #[test]
    fn nests_children_in_their_parent() {
        let parent = Transform::rotate_translate([0, 90, 0], [100, 0, 0]);
        let child = parent
            .then_local(&Transform::translate([0, 0, 10]))
            .then_local(&Transform::scale(2.0));
        close(child.apply([0.0, 0.0, 1.0]), [112.0, 0.0, 0.0]);
    }
}
