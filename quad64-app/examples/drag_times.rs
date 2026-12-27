use eframe::egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use eframe::{egui, wgpu};
use glam::Vec2;
use quad64_app::panels::viewport::current_gizmo;
use quad64_app::viewer::view::projector;
use quad64_app::{AppState, ItemRef, MenuAction, compose};
use std::time::Instant;

const SIZE: [u32; 2] = [1280, 800];
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const WARM_UP: usize = 30;
const FRAMES: usize = 600;
const SWING: usize = 60;
const REACH: f32 = 90.0;
const STAGES: [&str; 3] = ["ui", "tessellate", "render"];

struct Window {
    ctx: egui::Context,
    state: AppState,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    target: wgpu::TextureView,
}

impl Window {
    fn new(state: AppState) -> Self {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        println!("adapter: {}", adapter.get_info().name);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: SIZE[0],
                height: SIZE[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Self {
            ctx: egui::Context::default(),
            state,
            renderer: Renderer::new(&device, FORMAT, RendererOptions::default()),
            target: target.create_view(&Default::default()),
            device,
            queue,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> [f64; STAGES.len()] {
        let start = Instant::now();
        let size = egui::vec2(SIZE[0] as f32, SIZE[1] as f32);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            compose(ui, &mut self.state);
        });
        let ui = start.elapsed();
        let shapes = std::mem::take(&mut output.shapes);
        let jobs = self.ctx.tessellate(shapes, output.pixels_per_point);
        let tessellated = start.elapsed();
        let screen = ScreenDescriptor {
            size_in_pixels: SIZE,
            pixels_per_point: output.pixels_per_point,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let (device, queue) = (&self.device, &self.queue);
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.renderer.update_texture(device, queue, *id, delta);
            }
        }
        self.renderer
            .update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                ..Default::default()
            })
            .forget_lifetime();
        self.renderer.render(&mut pass, &jobs, &screen);
        drop(pass);
        queue.submit([encoder.finish()]);
        let rendered = start.elapsed();
        output.drop_without_applying_deltas();
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        [ui, tessellated - ui, rendered - tessellated].map(|t| t.as_secs_f64() * 1e3)
    }

    fn button(&mut self, pos: egui::Pos2, pressed: bool) {
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }

    fn swing(&mut self, name: &str, from: egui::Pos2, along: egui::Vec2) -> f64 {
        let mut total = [0.0; STAGES.len()];
        for i in 0..WARM_UP + FRAMES {
            let step = i % (2 * SWING);
            let share = step.min(2 * SWING - step) as f32 / SWING as f32;
            let at = from + along * REACH * share;
            let times = self.frame(vec![egui::Event::PointerMoved(at)]);
            if i >= WARM_UP {
                for (sum, time) in total.iter_mut().zip(times) {
                    *sum += time / FRAMES as f64;
                }
            }
        }
        let sum: f64 = total.iter().sum();
        let stages = STAGES.iter().zip(total);
        let stages: Vec<_> = stages.map(|(s, t)| format!("{s} {t:.3}")).collect();
        println!("{name}: cpu {sum:.3} ms per frame ({})", stages.join(", "));
        sum
    }
}

fn main() {
    quad64_app::memory::keep_small();
    let mut args = std::env::args().skip(1);
    let rom = args.next().expect("drag_times ROM [LEVEL]");
    let level = args.next().map_or(9, |l| l.parse().unwrap());
    let mut state = AppState::new();
    assert!(state.open_rom(rom), "{}", state.status);
    state.apply(MenuAction::LoadLevel(level));
    state.viewport.format = Some(FORMAT);
    let mut window = Window::new(state);
    window.frame(Vec::new());
    window.frame(Vec::new());

    let session = window.state.service.session().unwrap();
    let area = session.current_area_id().unwrap();
    let objects = session.list_objects(area).unwrap();
    let formations: Vec<_> = objects
        .iter()
        .filter(|o| session.is_coin_formation(o.object.data()))
        .map(|o| o.id)
        .collect();
    println!("{} objects, {} formations", objects.len(), formations.len());
    let rect = window.state.viewport.rect;
    let size = Vec2::new(rect.width(), rect.height());
    let handle = formations.into_iter().find_map(|id| {
        let state = &mut window.state;
        state.select_item(ItemRef::Object(id), false);
        let view = projector(&state.viewport.camera, &state.settings, size);
        let gizmo = current_gizmo(state, &view)?;
        let line = gizmo.handle(0);
        let [from, to] = [line[0], line[1]].map(|p| view.project(p));
        let (from, to) = (from?, to?);
        let middle = rect.min + egui::vec2((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        let is_visible = rect.shrink(REACH).contains(middle);
        is_visible.then(|| {
            (
                middle,
                egui::vec2(to.x - from.x, to.y - from.y).normalized(),
            )
        })
    });
    let (middle, along) = handle.expect("no formation in view");
    let place = |w: &Window| {
        let (id, object) = w.state.primary_object().unwrap();
        (id, object.data().position)
    };
    window.frame(Vec::new());
    window.swing("hover", rect.min + egui::vec2(20.0, 20.0), along);
    let before = place(&window);
    window.frame(vec![egui::Event::PointerMoved(middle)]);
    window.button(middle, true);
    window.swing("drag", middle, along);
    window.frame(vec![egui::Event::PointerMoved(middle + along * REACH)]);
    let after = place(&window);
    println!("{:?}: {:?} -> {:?}", before.0, before.1, after.1);
    assert_ne!(before, after);
    window.button(middle, false);
}
