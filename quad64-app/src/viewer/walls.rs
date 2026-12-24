use crate::service::RomService;
use bytemuck::{Pod, Zeroable};
use eframe::egui;
use glam::DVec3;
use quad64_sm64::{InvisibleWall, WallFinder, WallKind, WallScene};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

const OPACITY: u8 = 0x99;
const STILL: Duration = Duration::from_millis(400);
const MAIN_COURSES: std::ops::RangeInclusive<u8> = 1..=15;

pub const WALL_KINDS: [WallKind; 3] = [
    WallKind::ExposedCeiling,
    WallKind::OutOfBounds,
    WallKind::LeakyWall,
];

pub fn wall_label(kind: WallKind) -> &'static str {
    match kind {
        WallKind::ExposedCeiling => "Exposed ceiling",
        WallKind::OutOfBounds => "Out of bounds",
        WallKind::LeakyWall => "Leaky wall edge",
    }
}

pub fn wall_color(kind: WallKind) -> [u8; 3] {
    match kind {
        WallKind::ExposedCeiling => [0xFF, 0x2D, 0x6F],
        WallKind::OutOfBounds => [0x36, 0xD6, 0xE0],
        WallKind::LeakyWall => [0xB8, 0xF0, 0x3C],
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct WallBox {
    pub low: [f32; 3],
    pub high: [f32; 3],
    pub color: [u8; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct StripVertex {
    pub position: [f32; 3],
    pub lift: [f32; 3],
    pub color: [u8; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct WallLayer {
    pub kind: WallKind,
    pub mild: bool,
    pub count: usize,
    pub boxes: Vec<WallBox>,
    pub strips: Vec<StripVertex>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WallMesh {
    pub id: u64,
    pub engine_known: bool,
    pub layers: Vec<WallLayer>,
}

#[derive(Debug, Clone)]
pub struct ShownWalls {
    pub mesh: Arc<WallMesh>,
    pub layers: Vec<usize>,
}

fn boxes(wall: &InvisibleWall, scale: f64) -> impl Iterator<Item = WallBox> {
    let [r, g, b] = wall_color(wall.kind);
    let boxes = match wall.leak {
        Some(_) => Vec::new(),
        None => wall.boxes(scale),
    };
    boxes.into_iter().map(move |[low, high]| WallBox {
        low: DVec3::from(low).as_vec3().into(),
        high: DVec3::from(high).as_vec3().into(),
        color: [r, g, b, OPACITY],
    })
}

fn strip(wall: &InvisibleWall, scale: f64) -> impl Iterator<Item = StripVertex> {
    let [r, g, b] = wall_color(wall.kind);
    wall.leak.iter().flat_map(move |leak| {
        let lift = (DVec3::from(leak.lift) * scale).as_vec3().into();
        leak.triangles.iter().flatten().map(move |p| StripVertex {
            position: (DVec3::from(*p) * scale).as_vec3().into(),
            lift,
            color: [r, g, b, OPACITY],
        })
    })
}

impl WallMesh {
    pub fn new(walls: &[InvisibleWall], scale: f64, engine_known: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let layers = WALL_KINDS
            .into_iter()
            .flat_map(|kind| [(kind, false), (kind, true)])
            .map(|(kind, mild)| {
                let walls = || {
                    walls
                        .iter()
                        .filter(move |w| w.kind == kind && w.is_mild() == mild)
                };
                WallLayer {
                    kind,
                    mild,
                    count: walls().count(),
                    boxes: walls().flat_map(|w| boxes(w, scale)).collect(),
                    strips: walls().flat_map(|w| strip(w, scale)).collect(),
                }
            })
            .filter(|layer| layer.count > 0)
            .collect();
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            engine_known,
            layers,
        }
    }

    pub fn count(&self, kind: WallKind, mild: bool) -> usize {
        self.layers
            .iter()
            .filter(|l| (l.kind, l.mild) == (kind, mild))
            .map(|l| l.count)
            .sum()
    }
}

struct Request {
    scene: WallScene,
    cancelled: Arc<AtomicBool>,
    ctx: egui::Context,
}

struct Worker {
    requests: Sender<Request>,
    results: Receiver<(Arc<AtomicBool>, WallMesh)>,
    cancelled: Option<Arc<AtomicBool>>,
}

impl Worker {
    fn spawn() -> Self {
        let (requests, incoming) = channel::<Request>();
        let (outgoing, results) = channel();
        std::thread::spawn(move || {
            let mut finder = WallFinder::default();
            for request in incoming {
                let Some(walls) = finder.find(&request.scene, &request.cancelled) else {
                    continue;
                };
                let engine = request.scene.engine;
                let mesh = WallMesh::new(&walls, engine.scale(), engine.recognized);
                if outgoing.send((request.cancelled, mesh)).is_err() {
                    break;
                }
                request.ctx.request_repaint();
            }
        });
        Self {
            requests,
            results,
            cancelled: None,
        }
    }

    fn cancel(&mut self) {
        if let Some(cancelled) = self.cancelled.take() {
            cancelled.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    level: u16,
    area: u8,
    act: Option<u8>,
}

pub struct WallOverlay {
    pub enabled: bool,
    pub objects: bool,
    pub act: u8,
    pub mild: bool,
    pub hidden: Vec<WallKind>,
    known: Option<(Place, u64)>,
    changed: Option<(u64, Instant)>,
    worker: Option<Worker>,
    mesh: Option<Arc<WallMesh>>,
}

impl Default for WallOverlay {
    fn default() -> Self {
        Self {
            enabled: false,
            objects: true,
            act: 1,
            mild: false,
            hidden: Vec::new(),
            known: None,
            changed: None,
            worker: None,
            mesh: None,
        }
    }
}

impl WallOverlay {
    pub fn clear(&mut self) {
        self.known = None;
        self.changed = None;
        self.worker = None;
        self.mesh = None;
    }

    pub fn is_searching(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.cancelled.is_some())
    }

    pub fn mesh(&self) -> Option<&Arc<WallMesh>> {
        self.mesh.as_ref()
    }

    pub fn shown(&self) -> Option<ShownWalls> {
        let mesh = self.mesh.clone().filter(|_| self.enabled)?;
        let layers = (0..mesh.layers.len())
            .filter(|i| {
                let layer = &mesh.layers[*i];
                !self.hidden.contains(&layer.kind) && (self.mild || !layer.mild)
            })
            .collect();
        Some(ShownWalls { mesh, layers })
    }

    fn receive(&mut self) {
        let Some(worker) = &mut self.worker else {
            return;
        };
        match worker.results.try_recv() {
            Ok((cancelled, mesh)) if !cancelled.load(Ordering::Relaxed) => {
                self.mesh = Some(Arc::new(mesh));
                worker.cancelled = None;
            }
            Ok(_) => {}
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.worker = None,
        }
    }

    fn game_act(&self, course: Option<u8>) -> u8 {
        match course {
            Some(course) if MAIN_COURSES.contains(&course) => self.act,
            Some(course) if course > 0 => 1,
            _ => 0,
        }
    }

    pub fn update(&mut self, ctx: &egui::Context, service: &RomService) {
        let place = service.current_level_id().zip(service.current_area_id());
        let (Some(session), Some((level, area))) = (service.session(), place) else {
            self.clear();
            return;
        };
        if !self.enabled {
            self.clear();
            return;
        }
        self.receive();
        let course = service
            .levels()
            .iter()
            .find(|l| l.level_id == level)
            .and_then(|l| l.course);
        let place = Place {
            level,
            area,
            act: self.objects.then(|| self.game_act(course)),
        };
        let revision = session.revision();
        match self.known {
            Some(known) if known == (place, revision) => return,
            Some((known, _)) if known == place => {
                let now = Instant::now();
                let since = match self.changed {
                    Some((seen, since)) if seen == revision => since,
                    _ => now,
                };
                self.changed = Some((revision, since));
                let waited = now - since;
                if waited < STILL {
                    ctx.request_repaint_after(STILL - waited);
                    return;
                }
            }
            Some((known, _)) if (known.level, known.area) == (level, area) => {}
            _ => self.mesh = None,
        }
        self.known = Some((place, revision));
        self.changed = None;
        let Ok(scene) = session.wall_scene(area, place.act) else {
            self.clear();
            return;
        };
        let worker = self.worker.get_or_insert_with(Worker::spawn);
        worker.cancel();
        let cancelled = Arc::new(AtomicBool::new(false));
        worker.cancelled = Some(cancelled.clone());
        let request = Request {
            scene,
            cancelled,
            ctx: ctx.clone(),
        };
        if worker.requests.send(request).is_err() {
            self.worker = None;
        }
    }
}
