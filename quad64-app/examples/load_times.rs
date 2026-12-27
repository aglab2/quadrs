use eframe::wgpu;
use glam::Vec2;
use quad64_app::viewer::camera::Camera;
use quad64_app::viewer::formations::FormationCoins;
use quad64_app::viewer::gpu::Renderer;
use quad64_app::viewer::scene::Scene;
use quad64_app::viewer::view::{frame_for, projector};
use quad64_app::{Selection, Settings};
use quad64_sm64::RomSession;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

const SIZE: u32 = 512;
const STAGES: [&str; 3] = ["parse", "scene", "upload"];

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn main() {
    quad64_app::memory::keep_small();
    let mut args = std::env::args().skip(1);
    let rounds: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(5);
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = pollster::block_on(instance.request_adapter(&Default::default())).ok();
    let mut gpu = gpu.map(|adapter| {
        println!("adapter: {}", adapter.get_info().name);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let renderer = Renderer::new(&device);
        (device, queue, renderer)
    });
    for path in args {
        let mut times: BTreeMap<u16, [Vec<f64>; STAGES.len()]> = BTreeMap::new();
        for _ in 0..rounds {
            let mut session = match RomSession::open(&path) {
                Ok(session) => session,
                Err(e) => {
                    println!("{path}: {e}");
                    break;
                }
            };
            let levels: Vec<u16> = session.list_levels().iter().map(|l| l.level_id).collect();
            for level in levels {
                let mut last = Instant::now();
                let mut lap = |stage: usize| {
                    let now = Instant::now();
                    let of_level = times.entry(level).or_default();
                    of_level[stage].push((now - last).as_secs_f64() * 1e3);
                    last = now;
                };
                if session.switch_level(level).is_err() {
                    continue;
                }
                lap(0);
                let scene = Arc::new(Scene::from_session(&session));
                lap(1);
                if let Some((device, queue, renderer)) = &mut gpu {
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
                    renderer.render(device, queue, &mut encoder, &frame, [SIZE; 2]);
                    queue.submit([encoder.finish()]);
                    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                }
                lap(2);
            }
        }
        let levels: Vec<_> = times
            .into_iter()
            .map(|(level, stages)| (level, stages.map(median)))
            .collect();
        let total = |stages: &[f64]| stages.iter().sum::<f64>();
        let slowest = levels
            .iter()
            .max_by(|a, b| total(&a.1).total_cmp(&total(&b.1)));
        let Some((slowest, slowest_stages)) = slowest else {
            continue;
        };
        let mean = [0, 1, 2]
            .map(|i| levels.iter().map(|(_, stages)| stages[i]).sum::<f64>() / levels.len() as f64);
        println!("{path}");
        for (stage, time) in STAGES.iter().zip(mean) {
            print!("  {stage} {time:.2}");
        }
        println!(
            "  total {:.2} ms per level, slowest 0x{slowest:02X} {:.2} ms",
            total(&mean),
            total(slowest_stages)
        );
    }
}
