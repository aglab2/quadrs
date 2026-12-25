use crate::viewer::picking::Ray;
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

pub const HANDLE_PIXELS: f32 = 90.0;
const GRAB_PIXELS: f32 = 9.0;
const RING_SEGMENTS: usize = 48;
const MIN_FACING: f32 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoMode {
    #[default]
    Move,
    Rotate,
}

impl GizmoMode {
    pub const ALL: [Self; 2] = [Self::Move, Self::Rotate];

    pub fn label(self) -> &'static str {
        match self {
            Self::Move => "Move",
            Self::Rotate => "Rotate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projector {
    pub view: Mat4,
    pub projection: Mat4,
    pub near: f32,
    pub far: f32,
    pub size: Vec2,
}

impl Projector {
    pub fn project(&self, point: Vec3) -> Option<Vec2> {
        let clip = self.projection * self.view * point.extend(1.0);
        if clip.w <= 0.0 {
            return None;
        }
        let ndc = Vec2::new(clip.x, clip.y) / clip.w;
        Some(Vec2::new(ndc.x + 1.0, 1.0 - ndc.y) * 0.5 * self.size)
    }

    pub fn ray(&self, pixel: Vec2) -> Ray {
        let ndc = pixel / self.size * 2.0 - 1.0;
        Ray::through(self.view, self.projection, Vec2::new(ndc.x, -ndc.y))
    }

    pub fn world_per_pixel(&self, point: Vec3) -> f32 {
        let clip = self.projection * self.view * point.extend(1.0);
        2.0 * clip.w / (self.projection.y_axis.y * self.size.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gizmo {
    pub mode: GizmoMode,
    pub origin: Vec3,
    pub axes: [Vec3; 3],
    pub enabled: [bool; 3],
    pub length: f32,
}

pub fn rotation_axes(rotation: [i16; 3]) -> [Vec3; 3] {
    let [x, y, _] = rotation.map(|r| f32::from(r).to_radians());
    let rx = Mat4::from_rotation_x(x);
    [
        Vec3::X,
        rx.transform_vector3(Vec3::Y),
        (rx * Mat4::from_rotation_y(y)).transform_vector3(Vec3::Z),
    ]
}

fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab == Vec2::ZERO {
        0.0
    } else {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    };
    p.distance(a + ab * t)
}

impl Gizmo {
    pub fn new(
        mode: GizmoMode,
        position: [i16; 3],
        rotation: [i16; 3],
        enabled: [bool; 3],
        projector: &Projector,
    ) -> Self {
        let origin = Vec3::from(position.map(f32::from));
        Self {
            mode,
            origin,
            axes: match mode {
                GizmoMode::Move => Vec3::AXES,
                GizmoMode::Rotate => rotation_axes(rotation),
            },
            enabled,
            length: projector.world_per_pixel(origin) * HANDLE_PIXELS,
        }
    }

    fn basis(&self, axis: usize) -> (Vec3, Vec3) {
        let n = self.axes[axis];
        let u = n.any_orthonormal_vector();
        (u, n.cross(u))
    }

    pub fn handle(&self, axis: usize) -> Vec<Vec3> {
        match self.mode {
            GizmoMode::Move => {
                vec![self.origin, self.origin + self.axes[axis] * self.length]
            }
            GizmoMode::Rotate => {
                let (u, v) = self.basis(axis);
                (0..=RING_SEGMENTS)
                    .map(|i| {
                        let (s, c) = (i as f32 / RING_SEGMENTS as f32 * TAU).sin_cos();
                        self.origin + (u * c + v * s) * self.length
                    })
                    .collect()
            }
        }
    }

    pub fn hit(&self, projector: &Projector, pointer: Vec2) -> Option<usize> {
        (0..3)
            .filter(|axis| self.enabled[*axis])
            .filter_map(|axis| {
                let points: Option<Vec<Vec2>> = self
                    .handle(axis)
                    .into_iter()
                    .map(|p| projector.project(p))
                    .collect();
                let points = points?;
                let first = usize::from(self.mode == GizmoMode::Move);
                let distance = points
                    .windows(2)
                    .map(|w| {
                        let start = w[0] + (w[1] - w[0]) * 0.15 * first as f32;
                        distance_to_segment(pointer, start, w[1])
                    })
                    .fold(f32::INFINITY, f32::min);
                (distance <= GRAB_PIXELS).then_some((axis, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(axis, _)| axis)
    }

    fn along(&self, axis: usize, ray: &Ray) -> Option<f32> {
        let a = self.axes[axis];
        let d = ray.direction.normalize();
        let dot = a.dot(d);
        let denominator = 1.0 - dot * dot;
        if denominator < 1e-3 {
            return None;
        }
        let w = ray.origin - self.origin;
        Some((a.dot(w) - dot * d.dot(w)) / denominator)
    }

    fn angle(&self, axis: usize, ray: &Ray) -> Option<f32> {
        let n = self.axes[axis];
        let facing = n.dot(ray.direction);
        if facing.abs() < MIN_FACING * ray.direction.length() {
            return None;
        }
        let depth = n.dot(self.origin - ray.origin) / facing;
        let p = ray.at(depth) - self.origin;
        let (u, v) = self.basis(axis);
        Some(p.dot(v).atan2(p.dot(u)))
    }

    pub fn delta(
        &self,
        axis: usize,
        projector: &Projector,
        press: Vec2,
        from: Vec2,
        to: Vec2,
    ) -> f32 {
        let (a, b) = (projector.ray(from), projector.ray(to));
        match self.mode {
            GizmoMode::Move => match (self.along(axis, &a), self.along(axis, &b)) {
                (Some(a), Some(b)) => b - a,
                _ => 0.0,
            },
            GizmoMode::Rotate => match (self.angle(axis, &a), self.angle(axis, &b)) {
                (Some(a), Some(b)) => (b - a + PI).rem_euclid(TAU).to_degrees() - 180.0,
                _ => {
                    let turn = (to - from).dot(self.edge_on(axis, projector, press));
                    (turn / HANDLE_PIXELS).to_degrees()
                }
            },
        }
    }

    fn edge_on(&self, axis: usize, projector: &Projector, press: Vec2) -> Vec2 {
        let segments: Vec<(f32, f32, Vec2)> = self
            .handle(axis)
            .windows(2)
            .filter_map(|w| {
                let (a, b) = (projector.project(w[0])?, projector.project(w[1])?);
                let depth = -projector.view.transform_point3(w[0].midpoint(w[1])).z;
                let direction = (b - a).normalize_or_zero();
                Some((distance_to_segment(press, a, b), depth, direction))
            })
            .collect();
        let closest = segments.iter().map(|s| s.0).fold(f32::INFINITY, f32::min);
        segments
            .into_iter()
            .filter(|s| s.0 <= closest + 1.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(Vec2::ZERO, |s| s.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera::rh::proj::directx::perspective;
    use glam::camera::rh::view::look_at_mat4;

    fn projector() -> Projector {
        Projector {
            view: look_at_mat4(Vec3::new(1200.0, 900.0, 1500.0), Vec3::ZERO, Vec3::Y),
            projection: perspective(1.0, 1.5, 100.0, 100_000.0),
            near: 100.0,
            far: 100_000.0,
            size: Vec2::new(900.0, 600.0),
        }
    }

    fn gizmo(mode: GizmoMode) -> Gizmo {
        Gizmo::new(mode, [10, -20, 30], [20, 40, 0], [true; 3], &projector())
    }

    #[test]
    fn handles_are_hit_where_they_are_drawn() {
        let p = projector();
        for mode in GizmoMode::ALL {
            let g = gizmo(mode);
            for axis in 0..3 {
                let handle = g.handle(axis);
                let end = p.project(handle[handle.len() - 1]).unwrap();
                assert_eq!(g.hit(&p, end), Some(axis), "{mode:?} {axis}");
            }
            assert_eq!(g.hit(&p, Vec2::new(5.0, 5.0)), None);
        }
        let mut g = gizmo(GizmoMode::Move);
        g.enabled[0] = false;
        let end = p.project(g.handle(0)[1]).unwrap();
        assert_eq!(g.hit(&p, end), None);
    }

    #[test]
    fn dragging_a_move_handle_travels_along_its_axis() {
        let p = projector();
        let g = gizmo(GizmoMode::Move);
        for axis in 0..3 {
            let from = g.origin + g.axes[axis] * 50.0;
            let to = g.origin + g.axes[axis] * 350.0;
            let d = g.delta(
                axis,
                &p,
                Vec2::ZERO,
                p.project(from).unwrap(),
                p.project(to).unwrap(),
            );
            assert!((d - 300.0).abs() < 1.0, "{axis}: {d}");
        }
    }

    #[test]
    fn dragging_a_ring_turns_by_the_swept_angle() {
        let p = projector();
        let g = gizmo(GizmoMode::Rotate);
        for axis in 0..3 {
            let points = g.handle(axis);
            let at = |i: usize| p.project(points[i]).unwrap();
            let d = g.delta(axis, &p, at(0), at(0), at(6));
            assert!((d - 45.0).abs() < 1.0, "{axis}: {d}");
            let back = g.delta(axis, &p, at(6), at(6), at(0));
            assert!((back + 45.0).abs() < 1.0, "{axis}: {back}");
        }
    }

    #[test]
    fn edge_on_rings_still_turn_in_the_right_direction() {
        let p = Projector {
            view: look_at_mat4(Vec3::new(0.0, 0.0, 2000.0), Vec3::ZERO, Vec3::Y),
            ..projector()
        };
        let g = Gizmo::new(GizmoMode::Rotate, [0; 3], [0; 3], [true; 3], &p);
        let front = p.project(Vec3::new(0.0, 0.0, g.length)).unwrap();
        let turned = Mat4::from_rotation_y(10f32.to_radians())
            .transform_point3(Vec3::new(0.0, 0.0, g.length));
        let d = g.delta(1, &p, front, front, p.project(turned).unwrap());
        assert!((5.0..15.0).contains(&d), "{d}");

        let tilted = Projector {
            view: look_at_mat4(Vec3::new(0.0, 200.0, 2000.0), Vec3::ZERO, Vec3::Y),
            ..projector()
        };
        for side in [1.0, -1.0] {
            let at = |degrees: f32| {
                let turn = Mat4::from_rotation_y(degrees.to_radians());
                let point = turn.transform_point3(Vec3::new(0.0, 0.0, side * g.length));
                tilted.project(point).unwrap()
            };
            let d = g.delta(1, &tilted, at(0.0), at(0.0), at(10.0));
            assert!((5.0..15.0).contains(&d), "{side}: {d}");
        }
    }

    #[test]
    fn rotation_axes_are_the_gimbal_axes_of_the_original_transform() {
        let r = [30i16, 50, 70];
        let matrix = |r: [i16; 3]| {
            let [x, y, z] = r.map(|v| f32::from(v).to_radians());
            Mat4::from_rotation_x(x) * Mat4::from_rotation_y(y) * Mat4::from_rotation_z(z)
        };
        for (axis, direction) in rotation_axes(r).into_iter().enumerate() {
            let mut turned = r;
            turned[axis] += 5;
            let want = Mat4::from_axis_angle(direction, 5f32.to_radians()) * matrix(r);
            assert!(want.abs_diff_eq(matrix(turned), 1e-4), "{axis}");
        }
    }
}
