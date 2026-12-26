use glam::camera::rh::proj::directx::{orthographic, perspective};
use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use std::f64::consts::FRAC_PI_2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookDirection {
    Top,
    Bottom,
    Left,
    Right,
    Front,
    Back,
}

impl LookDirection {
    pub const ALL: [Self; 6] = [
        Self::Top,
        Self::Bottom,
        Self::Left,
        Self::Right,
        Self::Front,
        Self::Back,
    ];

    fn forward(self) -> Vec3 {
        match self {
            Self::Top => Vec3::NEG_Y,
            Self::Bottom => Vec3::Y,
            Self::Left => Vec3::X,
            Self::Right => Vec3::NEG_X,
            Self::Front => Vec3::NEG_Z,
            Self::Back => Vec3::Z,
        }
    }

    fn tilt(self) -> Vec3 {
        match self {
            Self::Top => Vec3::NEG_Z,
            Self::Bottom => Vec3::Z,
            _ => Vec3::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraMode {
    #[default]
    Fly,
    Orbit,
    Isometric,
    Look(LookDirection),
}

impl CameraMode {
    pub fn all() -> impl Iterator<Item = Self> {
        [Self::Fly, Self::Orbit, Self::Isometric]
            .into_iter()
            .chain(LookDirection::ALL.map(Self::Look))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fly => "Fly",
            Self::Orbit => "Orbit",
            Self::Isometric => "Isometric",
            Self::Look(LookDirection::Top) => "Top",
            Self::Look(LookDirection::Bottom) => "Bottom",
            Self::Look(LookDirection::Left) => "Left",
            Self::Look(LookDirection::Right) => "Right",
            Self::Look(LookDirection::Front) => "Front",
            Self::Look(LookDirection::Back) => "Back",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitTarget {
    pub position: [i16; 3],
    pub y_rotation: i16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    pub projection: Mat4,
    pub near: f32,
    pub far: f32,
}

const LOOK_DISTANCE: f32 = 12500.0;
const ISOMETRIC_REACH: f32 = 60_000.0;
const ISOMETRIC_ZOOM: std::ops::RangeInclusive<f32> = 0.05..=100.0;
const ISOMETRIC_ZOOM_STEP: f32 = 0.001;
const PITCH_LIMITS: std::ops::RangeInclusive<f32> = -3.1399..=-0.0001;

#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    mode: CameraMode,
    position: Vec3,
    look_at: Vec3,
    yaw: f32,
    pitch: f32,
    pub speed: f32,
    orbit_distance: f32,
    orbit_theta: f32,
    orbit_phi: f32,
    look_positions: [Vec3; 6],
    isometric_center: Vec3,
    isometric_yaw: f32,
    isometric_pitch: f32,
    units_per_pixel: f32,
    view: Mat4,
}

fn sin(a: f64) -> f32 {
    a.sin() as f32
}

fn cos(a: f64) -> f32 {
    a.cos() as f32
}

impl Default for Camera {
    fn default() -> Self {
        let mut camera = Self {
            mode: CameraMode::Fly,
            position: Vec3::new(-5000.0, 3000.0, 4000.0),
            look_at: Vec3::ZERO,
            yaw: 0.0,
            pitch: -PI / 2.0,
            speed: 1.0,
            orbit_distance: 500.0,
            orbit_theta: 0.0,
            orbit_phi: 0.0,
            look_positions: LookDirection::ALL.map(|d| d.forward() * -LOOK_DISTANCE),
            isometric_center: Vec3::ZERO,
            isometric_yaw: PI * 0.75,
            isometric_pitch: -(1.0 / 3f32.sqrt()).acos(),
            units_per_pixel: 20.0,
            view: Mat4::IDENTITY,
        };
        camera.angles_from_look_at();
        camera.update_view(camera.look_at);
        camera
    }
}

impl Camera {
    pub fn mode(&self) -> CameraMode {
        self.mode
    }

    pub fn position(&self) -> Vec3 {
        self.position
    }

    pub fn look_at(&self) -> Vec3 {
        self.look_at
    }

    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    pub fn view(&self) -> Mat4 {
        self.view
    }

    pub fn lens(&self, fov_degrees: f32, size: Vec2, near: f32, far: f32) -> Lens {
        if self.mode != CameraMode::Isometric {
            return Lens {
                projection: perspective(fov_degrees.to_radians(), size.x / size.y, near, far),
                near,
                far,
            };
        }
        let half = size * 0.5 * self.units_per_pixel;
        let level_depth = -self.view.w_axis.z;
        let near = level_depth - ISOMETRIC_REACH;
        let far = level_depth + ISOMETRIC_REACH;
        Lens {
            projection: orthographic(-half.x, half.x, -half.y, half.y, near, far),
            near,
            far,
        }
    }

    fn update_isometric(&mut self) {
        self.yaw = self.isometric_yaw;
        self.pitch = self.isometric_pitch;
        self.look_at = self.isometric_center;
        self.position = self.isometric_center + self.backward() * LOOK_DISTANCE;
        self.update_view(self.look_at);
    }

    fn turn(&mut self, dx: f32, dy: f32) {
        self.yaw += 0.01 * dx;
        if self.yaw > TAU {
            self.yaw -= TAU;
        } else if self.yaw < 0.0 {
            self.yaw += TAU;
        }
        self.pitch = (self.pitch + 0.01 * dy).clamp(*PITCH_LIMITS.start(), *PITCH_LIMITS.end());
    }

    fn turn_isometric(&mut self, dx: f32, dy: f32) {
        self.turn(dx, dy);
        self.isometric_yaw = self.yaw;
        self.isometric_pitch = self.pitch;
        self.update_isometric();
    }

    pub fn slide_view(&mut self, right: f32, up: f32) {
        self.slide_isometric(-right, up);
    }

    fn slide_isometric(&mut self, dx: f32, dy: f32) {
        let camera = self.view.inverse();
        let step = Vec3::new(-dx, dy, 0.0) * self.units_per_pixel * self.speed;
        self.isometric_center += camera.transform_vector3(step);
        self.update_isometric();
    }

    fn update_view(&mut self, target: Vec3) {
        self.view = look_at_mat4(self.position, target, Vec3::Y);
    }

    fn backward(&self) -> Vec3 {
        let (yaw, pitch) = (self.yaw as f64, self.pitch as f64);
        Vec3::new(sin(yaw) * sin(-pitch), cos(pitch), -cos(yaw) * sin(-pitch))
    }

    fn aim(&mut self) {
        self.look_at = self.position - self.backward() * 100.0;
    }

    fn sideways(&self) -> Vec3 {
        let yaw = self.yaw as f64 - FRAC_PI_2;
        Vec3::new(sin(yaw), 0.0, -cos(yaw))
    }

    fn upward(&self) -> Vec3 {
        self.backward().cross(self.sideways())
    }

    fn angles_from_look_at(&mut self) {
        let mut d = self.look_at - self.position;
        let distance = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
        if d.z == 0.0 {
            d.z = 0.001;
        }
        let ratio = (-d.x / d.z) as f64;
        self.yaw = if d.z < 0.0 {
            (ratio.atan() + std::f64::consts::PI) as f32
        } else {
            ratio.atan() as f32
        };
        self.pitch = -3.1459 - (((d.y / distance) as f64).asin() as f32 - 1.57);
    }

    pub fn set_mode(&mut self, mode: CameraMode, target: Option<OrbitTarget>) {
        self.mode = mode;
        match mode {
            CameraMode::Fly => {}
            CameraMode::Isometric => self.update_isometric(),
            CameraMode::Orbit => {
                self.reset_orbit(target);
            }
            CameraMode::Look(direction) => {
                self.position = self.look_positions[direction as usize];
                self.look_at = match direction {
                    LookDirection::Top => {
                        Vec3::new(self.position.x, -25000.0, self.position.z - 1.0)
                    }
                    LookDirection::Bottom => {
                        Vec3::new(self.position.x, 25000.0, self.position.z + 1.0)
                    }
                    LookDirection::Left => Vec3::new(25000.0, self.position.y, self.position.z),
                    LookDirection::Right => Vec3::new(-25000.0, self.position.y, self.position.z),
                    LookDirection::Front => Vec3::new(self.position.x, self.position.y, -25000.0),
                    LookDirection::Back => Vec3::new(self.position.x, self.position.y, 25000.0),
                };
                self.update_view(self.look_at);
                self.angles_from_look_at();
            }
        }
    }

    pub fn reset_orbit(&mut self, target: Option<OrbitTarget>) {
        if let Some(t) = target {
            self.orbit_theta = -(t.y_rotation as f32 * (PI / 180.0));
            self.orbit_phi = -0.3;
            self.orbit_distance = 1200.0;
        }
        self.follow(target);
    }

    pub fn follow(&mut self, target: Option<OrbitTarget>) {
        let (CameraMode::Orbit, Some(target)) = (self.mode, target) else {
            return;
        };
        let (theta, phi) = (self.orbit_theta as f64, self.orbit_phi as f64);
        let distance = self.orbit_distance as f64;
        let center = Vec3::from(target.position.map(f32::from));
        self.position = center
            + Vec3::new(
                (phi.cos() * -theta.sin() * distance) as f32,
                (-phi.sin() * distance) as f32,
                (phi.cos() * theta.cos() * distance) as f32,
            );
        self.look_at = center;
        self.update_view(center);
        self.angles_from_look_at();
    }

    fn orbit_drag(&mut self, dx: f32, dy: f32, target: OrbitTarget) {
        self.orbit_theta -= dx * 0.01 * self.speed;
        self.orbit_phi = (self.orbit_phi + dy * 0.01 * self.speed).clamp(-1.57, 1.57);
        self.follow(Some(target));
    }

    fn slide(&mut self, direction: LookDirection, dx: f32, dy: f32) {
        let side = self.sideways();
        let (x, y) = (dx * self.speed, dy * self.speed);
        let step = 8.0;
        match direction {
            LookDirection::Top => {
                self.position.x -= x * side.x * step + y * side.z * step;
                self.position.z -= x * side.z * step + y * side.x * step;
            }
            LookDirection::Bottom => {
                self.position.x -= x * side.x * step - y * side.z * step;
                self.position.z -= x * side.z * step - y * side.x * step;
            }
            _ => {
                self.position -= side * x * step;
                self.position.y += y * step;
            }
        }
        self.update_view(
            self.position + direction.forward() * LOOK_DISTANCE + direction.tilt() * 12.5,
        );
        self.look_positions[direction as usize] = self.position;
    }

    pub fn drag_look(&mut self, dx: f32, dy: f32, target: Option<OrbitTarget>) {
        match (self.mode, target) {
            (CameraMode::Orbit, Some(target)) => self.orbit_drag(dx, dy, target),
            (CameraMode::Look(direction), _) => self.slide(direction, dx, dy),
            (CameraMode::Isometric, _) => self.turn_isometric(dx, dy),
            _ => {
                self.turn(dx, dy);
                self.aim();
                self.update_view(self.look_at);
            }
        }
    }

    pub fn drag_pan(&mut self, dx: f32, dy: f32, target: Option<OrbitTarget>) {
        match (self.mode, target) {
            (CameraMode::Orbit, Some(target)) => self.orbit_drag(dx, dy, target),
            (CameraMode::Look(direction), _) => self.slide(direction, dx, dy),
            (CameraMode::Isometric, _) => self.slide_isometric(dx, dy),
            _ => {
                let step = self.sideways() * dx - self.upward() * dy;
                self.position += step * self.speed * 6.0;
                self.aim();
                self.update_view(self.look_at);
            }
        }
    }

    pub fn advance(&mut self, amount: f32, target: Option<OrbitTarget>) {
        if self.mode == CameraMode::Isometric {
            let zoom = (-amount * self.speed * ISOMETRIC_ZOOM_STEP).exp();
            self.units_per_pixel =
                (self.units_per_pixel * zoom).clamp(*ISOMETRIC_ZOOM.start(), *ISOMETRIC_ZOOM.end());
            return;
        }
        if let (CameraMode::Orbit, Some(_)) = (self.mode, target) {
            self.orbit_distance = (self.orbit_distance - amount).max(300.0);
            self.follow(target);
            return;
        }
        let pitch = self.pitch as f64 - FRAC_PI_2;
        let yaw = self.yaw as f64;
        let forward = Vec3::new(sin(yaw) * cos(-pitch), sin(pitch), -cos(yaw) * cos(-pitch));
        self.position += forward * amount * self.speed;
        self.aim();
        let tilt = match self.mode {
            CameraMode::Look(direction) => direction.tilt(),
            _ => Vec3::ZERO,
        };
        self.update_view(self.look_at + tilt);
    }

    pub fn strafe(&mut self, amount: f32) {
        self.position += self.sideways() * (amount * self.speed);
        self.aim();
        self.update_view(self.look_at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewer::picking::{Ray, is_parallel};

    const SIZE: Vec2 = Vec2::new(900.0, 600.0);

    fn ndc_and_depth(camera: &Camera, point: Vec3) -> (Mat4, Vec3) {
        let projection = camera.lens(45.0, SIZE, 100.0, 100_000.0).projection;
        (
            projection,
            (projection * camera.view()).project_point3(point),
        )
    }

    #[test]
    fn projected_points_lie_on_their_ray() {
        let points = [[100.0, 200.0, 300.0], [-8000.0, 50.0, 7000.0], [0.0; 3]];
        for mode in CameraMode::all() {
            let mut camera = Camera::default();
            camera.set_mode(mode, None);
            for point in points.map(Vec3::from) {
                let (projection, ndc) = ndc_and_depth(&camera, point);
                assert_eq!(is_parallel(projection), mode == CameraMode::Isometric);
                let ray = Ray::through(camera.view(), projection, Vec2::new(ndc.x, ndc.y));
                let depth = -camera.view().transform_point3(point).z;
                assert!(ray.at(depth).distance(point) < 1.0, "{mode:?}: {point}");
            }
        }
    }

    #[test]
    fn nothing_in_a_level_is_cut_off_in_the_isometric_view() {
        let mut camera = Camera::default();
        camera.set_mode(CameraMode::Isometric, None);
        for zoom in [0.0, 1e6, -2e6, 0.0, 0.0] {
            camera.advance(zoom, None);
            camera.drag_pan(300.0, -200.0, None);
            camera.drag_look(110.0, -40.0, None);
            for corner in 0..8 {
                let side = |bit: u32| {
                    if corner >> bit & 1 == 0 {
                        -32768.0
                    } else {
                        32767.0
                    }
                };
                let point = Vec3::new(side(0), side(1), side(2));
                let (_, ndc) = ndc_and_depth(&camera, point);
                assert!((0.0..=1.0).contains(&ndc.z), "{point}: {ndc}");
            }
        }
    }

    #[test]
    fn panning_the_fly_camera_stays_in_the_plane_of_the_screen() {
        for tilt in [0.0, 60.0, -90.0, 1000.0, -1000.0] {
            let mut camera = Camera::default();
            camera.drag_look(70.0, tilt, None);
            let before = camera.clone();
            camera.drag_pan(40.0, -25.0, None);
            let moved = before.view().transform_point3(camera.position());
            let expected = Vec3::new(240.0, 150.0, 0.0);
            assert!(moved.distance(expected) < 0.5, "{tilt}: {moved}");
            assert_eq!(
                [camera.yaw(), camera.pitch()],
                [before.yaw(), before.pitch()]
            );
        }
    }

    #[test]
    fn the_isometric_view_turns_like_the_fly_camera_and_keeps_its_place() {
        let mut camera = Camera::default();
        camera.set_mode(CameraMode::Isometric, None);
        let start = camera.position().normalize();
        assert!(start.distance(Vec3::ONE.normalize()) < 1e-4, "{start}");
        let mut fly = camera.clone();
        fly.set_mode(CameraMode::Fly, None);
        for (dx, dy) in [
            (40.0, -25.0),
            (-900.0, 10.0),
            (0.0, 5000.0),
            (30.0, -9000.0),
        ] {
            camera.drag_look(dx, dy, None);
            fly.drag_look(dx, dy, None);
            assert_eq!([camera.yaw(), camera.pitch()], [fly.yaw(), fly.pitch()]);
            let (_, center) = ndc_and_depth(&camera, Vec3::ZERO);
            assert!(center.truncate().length() < 1e-3, "{center}");
            let up = camera.view().transform_vector3(Vec3::Y);
            assert!(up.y > 0.0, "{up}");
        }
        camera.drag_look(0.0, 80.0, None);
        camera.drag_pan(50.0, 60.0, None);
        camera.advance(500.0, None);
        let view = (camera.view(), camera.lens(45.0, SIZE, 1.0, 2.0));
        camera.set_mode(CameraMode::Look(LookDirection::Top), None);
        camera.set_mode(CameraMode::Isometric, None);
        assert_eq!(view, (camera.view(), camera.lens(45.0, SIZE, 1.0, 2.0)));
    }
}
