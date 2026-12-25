use crate::viewer::scene::Bounds;
use glam::{Mat4, Vec2, Vec3};

pub fn is_parallel(projection: Mat4) -> bool {
    projection.w_axis.w != 0.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    pub fn through(view: Mat4, projection: Mat4, ndc: Vec2) -> Self {
        let camera = view.inverse();
        let slope = Vec3::new(
            ndc.x / projection.x_axis.x,
            ndc.y / projection.y_axis.y,
            -1.0,
        );
        if is_parallel(projection) {
            return Self {
                origin: camera.transform_point3(slope.with_z(0.0)),
                direction: camera.transform_vector3(Vec3::NEG_Z),
            };
        }
        Self {
            origin: camera.transform_point3(Vec3::ZERO),
            direction: camera.transform_vector3(slope),
        }
    }

    pub fn at(&self, depth: f32) -> Vec3 {
        self.origin + self.direction * depth
    }
}

pub fn hit_box(ray: &Ray, transform: Mat4, bounds: Bounds, near: f32) -> Option<f32> {
    let local = transform.inverse();
    let origin = local.transform_point3(ray.origin);
    let direction = local.transform_vector3(ray.direction);
    let a = (bounds.lower - origin) / direction;
    let b = (bounds.upper - origin) / direction;
    let enter = a.min(b).max_element();
    let exit = a.max(b).min_element();
    if enter > exit {
        return None;
    }
    [enter, exit].into_iter().find(|t| *t >= near)
}

pub fn hit_triangle(ray: &Ray, [a, b, c]: [Vec3; 3], near: f32) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = ray.direction.cross(ac);
    let det = ab.dot(p);
    if det == 0.0 {
        return None;
    }
    let s = ray.origin - a;
    let u = s.dot(p) / det;
    let q = s.cross(ab);
    let v = ray.direction.dot(q) / det;
    if u < 0.0 || v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(ac.dot(q) / det).filter(|t| *t >= near)
}

pub fn nearest<T>(
    ray: &Ray,
    near: f32,
    far: f32,
    boxes: impl IntoIterator<Item = (T, Mat4, Bounds)>,
    walls: impl IntoIterator<Item = [Vec3; 3]>,
) -> Option<T> {
    let (item, depth) = boxes
        .into_iter()
        .filter_map(|(item, transform, bounds)| {
            Some((item, hit_box(ray, transform, bounds, near)?))
        })
        .filter(|(_, depth)| *depth <= far)
        .reduce(|best, next| if next.1 <= best.1 { next } else { best })?;
    let hidden = walls
        .into_iter()
        .filter_map(|t| hit_triangle(ray, t, near))
        .any(|wall| wall < depth);
    (!hidden).then_some(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera::rh::proj::directx::perspective;
    use glam::camera::rh::view::look_at_mat4;

    const UNIT: Bounds = Bounds {
        lower: Vec3::NEG_ONE,
        upper: Vec3::ONE,
    };

    fn ray() -> Ray {
        Ray {
            origin: Vec3::new(0.0, 0.0, 10.0),
            direction: Vec3::NEG_Z,
        }
    }

    #[test]
    fn center_ray_follows_the_view_direction() {
        let view = look_at_mat4(Vec3::new(5.0, 6.0, 7.0), Vec3::new(5.0, 6.0, -1.0), Vec3::Y);
        let projection = perspective(1.0, 2.0, 1.0, 100.0);
        let r = Ray::through(view, projection, Vec2::ZERO);
        assert!((r.origin - Vec3::new(5.0, 6.0, 7.0)).length() < 1e-4);
        assert!((r.direction - Vec3::NEG_Z).length() < 1e-5);
        let corner = Vec2::new(0.5, -0.25);
        let p = Ray::through(view, projection, corner).at(20.0);
        let back = (projection * view).project_point3(p);
        assert!((Vec2::new(back.x, back.y) - corner).length() < 1e-4);
    }

    #[test]
    fn boxes_report_entry_exit_and_misses() {
        assert_eq!(hit_box(&ray(), Mat4::IDENTITY, UNIT, 1.0), Some(9.0));
        assert_eq!(hit_box(&ray(), Mat4::IDENTITY, UNIT, 10.0), Some(11.0));
        assert_eq!(hit_box(&ray(), Mat4::IDENTITY, UNIT, 12.0), None);
        let aside = Mat4::from_translation(Vec3::X * 5.0);
        assert_eq!(hit_box(&ray(), aside, UNIT, 1.0), None);
        let turned = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4);
        let t = hit_box(&ray(), turned, UNIT, 1.0).unwrap();
        assert!((t - (10.0 - 2f32.sqrt())).abs() < 1e-4);
    }

    #[test]
    fn the_nearest_visible_box_wins() {
        let at = |z: f32| Mat4::from_translation(Vec3::Z * z);
        let boxes = [("far", at(-20.0), UNIT), ("close", at(-5.0), UNIT)];
        let wall =
            |z: f32| [[-9.0, -9.0], [9.0, -9.0], [0.0, 9.0]].map(|[x, y]| Vec3::new(x, y, z));
        assert_eq!(nearest(&ray(), 1.0, 100.0, boxes, []), Some("close"));
        assert_eq!(
            nearest(&ray(), 1.0, 100.0, boxes, [wall(-10.0)]),
            Some("close")
        );
        assert_eq!(nearest(&ray(), 1.0, 100.0, boxes, [wall(3.0)]), None);
        assert_eq!(nearest(&ray(), 1.0, 5.0, boxes, []), None);
        let tied = [("first", at(-5.0), UNIT), ("last", at(-5.0), UNIT)];
        assert_eq!(nearest(&ray(), 1.0, 100.0, tied, []), Some("last"));
    }
}
