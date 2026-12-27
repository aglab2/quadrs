use eframe::wgpu;
use glam::Vec2;
use quad64_app::viewer::camera::Camera;
use quad64_app::viewer::formations::FormationCoins;
use quad64_app::viewer::gpu::Renderer;
use quad64_app::viewer::scene::Scene;
use quad64_app::viewer::view::{frame_for, projector};
use quad64_app::{Selection, Settings};
use quad64_sm64::RomSession;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const SIZE: u32 = 512;

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let live = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
        PEAK.fetch_max(live, Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn report(stage: &str) {
    let mb = |bytes: usize| bytes as f64 / f64::from(1 << 20);
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let anonymous = status
        .lines()
        .find_map(|l| l.strip_prefix("RssAnon:"))
        .map_or("?", str::trim);
    println!(
        "{stage:<16} live {:>7.1} MB  peak {:>7.1} MB  resident heap {anonymous}",
        mb(LIVE.load(Relaxed)),
        mb(PEAK.load(Relaxed))
    );
    PEAK.store(LIVE.load(Relaxed), Relaxed);
}

fn main() {
    quad64_app::memory::keep_small();
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut renderer = Renderer::new(&device);
    report("renderer");
    for path in std::env::args().skip(1) {
        println!("{path}");
        let mut session = RomSession::open(&path).unwrap();
        report("open");
        let levels: Vec<u16> = session.list_levels().iter().map(|l| l.level_id).collect();
        let first = quad64_sm64::STARTUP_LEVEL;
        for level in std::iter::once(first).chain(levels) {
            if session.switch_level(level).is_err() {
                continue;
            }
            report(&format!("0x{level:02X} parse"));
            let scene = Arc::new(Scene::from_session(&session));
            report(&format!("0x{level:02X} scene"));
            let settings = Settings::default();
            let view = projector(&Camera::default(), &settings, Vec2::splat(SIZE as f32));
            let selection = Selection::default();
            let frame = frame_for(
                Some(&session),
                scene,
                &FormationCoins::default(),
                &selection,
                None,
                &settings,
                &view,
            );
            let mut encoder = device.create_command_encoder(&Default::default());
            renderer.render(&device, &queue, &mut encoder, &frame, [SIZE; 2]);
            queue.submit([encoder.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            report(&format!("0x{level:02X} upload"));
        }
    }
}
