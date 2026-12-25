use crate::service::RomService;
use crate::viewer::gizmo::Projector;
use crate::viewer::picking::hit_triangle;
use crate::viewer::walls::StripVertex;
use glam::{Vec2, Vec3};
use quad64_sm64::{Floor, FloorEffect, Steepness};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const OPACITY: u8 = 0xF0;
const HARD_SATURATION: f32 = 0.5;
const LIFT: [f32; 3] = [0.0, 30.0, 0.0];

pub(crate) fn effect_color(effect: FloorEffect) -> [u8; 3] {
    match effect {
        FloorEffect::Default => [0xB8, 0xB8, 0xB8],
        FloorEffect::NotSlippery => [0x5B, 0xE0, 0x2E],
        FloorEffect::Slippery => [0x4F, 0xD8, 0xFF],
        FloorEffect::VerySlippery => [0x3F, 0x73, 0xFF],
        FloorEffect::SuperSlippery => [0xB5, 0xA2, 0xFE],
        FloorEffect::Burning => [0xFF, 0x3B, 0x0A],
        FloorEffect::Quicksand => [0xC9, 0x93, 0x00],
        FloorEffect::Death => [0xFF, 0x3F, 0x98],
        FloorEffect::Warp => [0xB2, 0x3C, 0xFF],
        FloorEffect::HorizontalWind => [0xD6, 0xFF, 0xC8],
        FloorEffect::VerticalWind => [0xFF, 0xC2, 0x1A],
        FloorEffect::FlowingWater => [0x1F, 0xB8, 0xA6],
        FloorEffect::Slow => [0xFF, 0xF0, 0x7A],
        FloorEffect::Hard => [0xE2, 0xB4, 0x84],
    }
}

pub(crate) fn hard_color(color: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = color.map(f32::from);
    let gray = 0.299 * r + 0.587 * g + 0.114 * b;
    [r, g, b].map(|c| (gray + (c - gray) * HARD_SATURATION).round() as u8)
}

pub fn is_hard(floor: &Floor) -> bool {
    floor.second_effect == Some(FloorEffect::Hard)
}

pub fn floor_color(effect: FloorEffect, is_hard: bool, steepness: Steepness) -> [u8; 3] {
    let brightness = match steepness {
        Steepness::Stand => 1.0,
        Steepness::SteepJump => 0.72,
        Steepness::Slide => 0.46,
    };
    let color = effect_color(effect);
    let color = if is_hard { hard_color(color) } else { color };
    color.map(|c| (f32::from(c) * brightness) as u8)
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloorMesh {
    pub id: u64,
    pub floors: Vec<Floor>,
    pub effects: BTreeSet<(FloorEffect, bool)>,
    pub vertices: Vec<StripVertex>,
}

fn corners(floor: &Floor) -> [[f32; 3]; 3] {
    floor.corners.map(|c| c.map(f32::from))
}

impl FloorMesh {
    pub fn new(floors: Vec<Floor>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let vertices = floors
            .iter()
            .flat_map(|floor| {
                let [r, g, b] = floor_color(floor.effect, is_hard(floor), floor.steepness);
                corners(floor).map(|position| StripVertex {
                    position,
                    lift: LIFT,
                    color: [r, g, b, OPACITY],
                })
            })
            .collect();
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            effects: floors.iter().map(|f| (f.effect, is_hard(f))).collect(),
            floors,
            vertices,
        }
    }
}

#[derive(Default)]
pub struct FloorOverlay {
    pub enabled: bool,
    known: Option<(u16, u8, Option<u8>, u64)>,
    mesh: Option<Arc<FloorMesh>>,
}

impl FloorOverlay {
    pub fn shown(&self) -> Option<&Arc<FloorMesh>> {
        self.mesh.as_ref().filter(|_| self.enabled)
    }

    pub fn update(&mut self, service: &RomService, act: Option<u8>) {
        let place = service.current_level_id().zip(service.current_area_id());
        let (true, Some(session), Some((level, area))) = (self.enabled, service.session(), place)
        else {
            self.known = None;
            self.mesh = None;
            return;
        };
        let known = Some((level, area, act, session.revision()));
        if self.known == known {
            return;
        }
        self.known = known;
        let scene = session.wall_scene(area, act).ok();
        let floors = scene.map(|s| s.floors().collect());
        self.mesh = floors.map(|f| Arc::new(FloorMesh::new(f)));
    }

    pub fn floor_at(&self, service: &RomService, view: &Projector, pointer: Vec2) -> Option<Floor> {
        let mesh = self.shown()?;
        let session = service.session()?;
        let area = session
            .level()
            .ok()?
            .area(session.current_area_id().ok()?)?;
        let ray = view.ray(pointer);
        let hit = |triangle: [[f32; 3]; 3]| hit_triangle(&ray, triangle.map(Vec3::from), view.near);
        let (floor, depth) = mesh
            .floors
            .iter()
            .filter_map(|f| Some((f, hit(corners(f))?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let nearer = depth - depth.abs() * 0.001;
        let hidden = area
            .collision
            .triangles()
            .filter_map(hit)
            .any(|d| d < nearer);
        (!hidden).then_some(*floor)
    }
}
