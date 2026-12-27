use eframe::wgpu;
use glam::camera::rh::view::look_at_mat4;
use glam::{Vec2, Vec3};
use quad64_app::viewer::camera::Camera;
use quad64_app::viewer::formations::FormationCoins;
use quad64_app::viewer::gizmo::Projector;
use quad64_app::viewer::gpu::{Frame, Renderer};
use quad64_app::viewer::scene::Scene;
use quad64_app::viewer::view::{frame_for, projector};
use quad64_app::{Selection, Settings};
use quad64_sm64::RomSession;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

const SIZE: [u32; 2] = [2560, 1408];
const FACING_DISTANCES: [f32; 2] = [2000.0, 5000.0];
const TURNS: usize = 8;
const WARM_UP: usize = 20;
const FRAMES: usize = 21;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    stamps: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
}

impl Gpu {
    fn new() -> Self {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        println!("adapter: {}", adapter.get_info().name);
        let timing =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: timing,
            ..Default::default()
        }))
        .unwrap();
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            renderer: Renderer::new(&device),
            stamps: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
            device,
            queue,
        }
    }

    fn mapped(&self, buffer: &wgpu::Buffer) -> Vec<u8> {
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap().to_vec();
        buffer.unmap();
        bytes
    }

    fn milliseconds(&mut self, frame: &Frame) -> [f64; 2] {
        let start = Instant::now();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.write_timestamp(&self.stamps, 0);
        self.renderer
            .render(&self.device, &self.queue, &mut encoder, frame, SIZE);
        encoder.write_timestamp(&self.stamps, 1);
        encoder.resolve_query_set(&self.stamps, 0..2, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.read, 0, 16);
        self.queue.submit([encoder.finish()]);
        let cpu = start.elapsed().as_secs_f64() * 1e3;
        let stamps = self.mapped(&self.read);
        let [from, to] =
            [0, 8].map(|at| u64::from_le_bytes(stamps[at..at + 8].try_into().unwrap()));
        let gpu = (to - from) as f64 * f64::from(self.queue.get_timestamp_period()) / 1e6;
        [gpu, cpu]
    }

    fn save(&self, path: &Path) {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIZE[0] * SIZE[1] * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let texture = self.renderer.output().unwrap();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE[0] * 4),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        image::RgbaImage::from_raw(SIZE[0], SIZE[1], self.mapped(&buffer))
            .unwrap()
            .save(path)
            .unwrap();
    }
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn views(session: &RomSession, scene: &Scene, settings: &Settings) -> Vec<Projector> {
    let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
    let start = projector(&Camera::default(), settings, size);
    let area = session.current_area_id().unwrap();
    let points: Vec<Vec3> = scene.areas[&area]
        .visual
        .iter()
        .flat_map(|visual| &scene.models[*visual].meshes)
        .flat_map(|mesh| &mesh.vertices)
        .map(|v| v.position.into())
        .collect();
    let low = points.iter().copied().fold(Vec3::MAX, Vec3::min);
    let high = points.iter().copied().fold(Vec3::MIN, Vec3::max);
    let (center, reach) = ((low + high) / 2.0, (high - low) / 2.0);
    let turned = |from: f32, height: f32, towards: f32| {
        (0..TURNS).map(move |turn| {
            let angle = turn as f32 / TURNS as f32 * std::f32::consts::TAU;
            let direction = Vec3::new(angle.cos(), height, angle.sin());
            let eye = center + direction * reach * from;
            let view = look_at_mat4(eye, center + direction * reach * towards, Vec3::Y);
            Projector { view, ..start }
        })
    };
    let facing = scene.areas[&area]
        .visual
        .iter()
        .flat_map(|visual| &scene.models[*visual].meshes)
        .filter(|mesh| mesh.translucency.is_some())
        .flat_map(|mesh| {
            let at = |i: &u32| Vec3::from(mesh.vertices[*i as usize].position);
            let corners = |[a, b, c]: &[u32; 3]| [at(a), at(b), at(c)];
            let cross = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a);
            let triangles = mesh.triangles.as_chunks().0.iter().map(corners);
            let largest = triangles
                .max_by(|a, b| cross(*a).length().total_cmp(&cross(*b).length()))
                .unwrap();
            let normal = cross(largest).normalize_or(Vec3::Y);
            let middle = largest.into_iter().sum::<Vec3>() / 3.0;
            FACING_DISTANCES.map(|distance| {
                let up = normal.any_orthogonal_vector();
                let view = look_at_mat4(middle + normal * distance, middle, up);
                Projector { view, ..start }
            })
        });
    [start]
        .into_iter()
        .chain(turned(1.0, 1.0, 0.0))
        .chain(turned(0.01, 0.1, 1.0))
        .chain(facing)
        .collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("gpu_times ROM [LEVEL [IMAGES]]");
    let level = args.next().map_or(9, |l| l.parse().unwrap());
    let images = args.next();
    let mut session = RomSession::open(&path).unwrap();
    session.switch_level(level).unwrap();
    let mut scene = Scene::from_session(&session);
    let settings = Settings {
        translucency: std::env::var_os("SOLID").is_none(),
        ..Settings::default()
    };
    let start = Instant::now();
    let mut gpu = Gpu::new();
    println!("renderer: {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
    let selection = Selection::default();
    let mut total = [0.0; 2];
    let views = views(&session, &scene, &settings);
    if std::env::var_os("NO_TRANSLUCENT").is_some() {
        for model in &mut scene.models {
            model.meshes.retain(|mesh| mesh.translucency.is_none());
        }
    }
    let scene = Arc::new(scene);
    for (i, view) in views.iter().enumerate() {
        let frame = frame_for(
            Some(&session),
            scene.clone(),
            &FormationCoins::default(),
            &selection,
            None,
            &settings,
            view,
        );
        if i == 0 {
            let meshes = frame
                .draws
                .iter()
                .flat_map(|d| &scene.models[d.model].meshes);
            let triangles: usize = meshes.clone().map(|m| m.triangles.len() / 3).sum();
            println!(
                "{} models, {} meshes, {triangles} triangles",
                frame.draws.len(),
                meshes.count()
            );
        }
        if i == 0 {
            let [_, cpu] = gpu.milliseconds(&frame);
            println!("first frame: cpu {cpu:.1} ms");
        }
        for _ in 0..WARM_UP {
            gpu.milliseconds(&frame);
        }
        let times: Vec<_> = (0..FRAMES).map(|_| gpu.milliseconds(&frame)).collect();
        let shown = [0, 1].map(|part| median(times.iter().map(|t| t[part]).collect()));
        println!("view {i:2}: gpu {:.3} ms, cpu {:.3} ms", shown[0], shown[1]);
        for (sum, time) in total.iter_mut().zip(shown) {
            *sum += time / views.len() as f64;
        }
        if let Some(images) = &images {
            gpu.save(&Path::new(images).join(format!("{i:02}.png")));
        }
    }
    println!("mean: gpu {:.3} ms, cpu {:.3} ms", total[0], total[1]);
}
