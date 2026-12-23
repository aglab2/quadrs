use glam::camera::rh::proj::directx::perspective;
use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec3};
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
    Look(LookDirection),
}

impl CameraMode {
    pub fn all() -> impl Iterator<Item = Self> {
        [Self::Fly, Self::Orbit]
            .into_iter()
            .chain(LookDirection::ALL.map(Self::Look))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fly => "Fly",
            Self::Orbit => "Orbit",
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
            look_positions: LookDirection::ALL.map(|d| d.forward() * -12500.0),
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

    pub fn projection(fov_degrees: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        perspective(fov_degrees.to_radians(), aspect, near, far)
    }

    fn update_view(&mut self, target: Vec3) {
        self.view = look_at_mat4(self.position, target, Vec3::Y);
    }

    fn aim(&mut self) {
        let (yaw, pitch) = (self.yaw as f64, self.pitch as f64);
        let direction = Vec3::new(sin(yaw) * sin(-pitch), cos(pitch), -cos(yaw) * sin(-pitch));
        self.look_at = self.position - direction * 100.0;
    }

    fn sideways(&self) -> Vec3 {
        let yaw = self.yaw as f64 - FRAC_PI_2;
        Vec3::new(sin(yaw), 0.0, -cos(yaw))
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
        self.update_view(self.position + direction.forward() * 12500.0 + direction.tilt() * 12.5);
        self.look_positions[direction as usize] = self.position;
    }

    pub fn drag_look(&mut self, dx: f32, dy: f32, target: Option<OrbitTarget>) {
        match (self.mode, target) {
            (CameraMode::Orbit, Some(target)) => self.orbit_drag(dx, dy, target),
            (CameraMode::Look(direction), _) => self.slide(direction, dx, dy),
            _ => {
                self.yaw += 0.01 * dx;
                if self.yaw > TAU {
                    self.yaw -= TAU;
                } else if self.yaw < 0.0 {
                    self.yaw += TAU;
                }
                self.pitch = (self.pitch + 0.01 * dy).clamp(-3.1399, -0.0001);
                self.aim();
                self.update_view(self.look_at);
            }
        }
    }

    pub fn drag_pan(&mut self, dx: f32, dy: f32, target: Option<OrbitTarget>) {
        match (self.mode, target) {
            (CameraMode::Orbit, Some(target)) => self.orbit_drag(dx, dy, target),
            (CameraMode::Look(direction), _) => self.slide(direction, dx, dy),
            _ => {
                self.position += self.sideways() * (dx * self.speed * 6.0);
                self.position.y -= dy * self.speed * 6.0;
                self.aim();
                self.update_view(self.look_at);
            }
        }
    }

    pub fn advance(&mut self, amount: f32, target: Option<OrbitTarget>) {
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
