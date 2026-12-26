use crate::file_dialog;
use crate::layout::{MIN_WINDOW_SIZE, WINDOW_SIZE};
use crate::memory;
use crate::menu::MenuAction;
use crate::panels::compose;
use crate::settings::config_dir;
use crate::state::AppState;
use crate::textures;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::{egui, wgpu};
use std::path::PathBuf;
use std::sync::Arc;

pub const APP_TITLE: &str = "Quad64";

pub struct Quad64App {
    pub state: AppState,
    title: String,
}

impl Quad64App {
    pub fn new(cc: &eframe::CreationContext<'_>, state: AppState) -> Self {
        let mut state = state;
        state.viewport.format = cc.wgpu_render_state.as_ref().map(|rs| rs.target_format);
        match &cc.wgpu_render_state {
            Some(rs) => {
                let info = rs.adapter.get_info();
                eprintln!("renderer: wgpu {:?} ({})", info.backend, info.name);
            }
            None => eprintln!("renderer: wgpu render state unavailable"),
        }
        Self {
            state,
            title: String::new(),
        }
    }
}

impl eframe::App for Quad64App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        file_dialog::poll(ui.ctx(), &mut self.state);
        textures::poll(ui.ctx(), &mut self.state);
        shortcuts(ui.ctx(), &mut self.state);
        compose(ui, &mut self.state);
        close_guard(ui.ctx(), &mut self.state);
        let title = self.state.window_title();
        if self.title != title {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

pub fn shortcuts(ctx: &egui::Context, state: &mut AppState) {
    let pressed_with = |modifiers, key| {
        let shortcut = egui::KeyboardShortcut::new(modifiers, key);
        ctx.input_mut(|i| i.consume_shortcut(&shortcut))
    };
    let pressed = |key| pressed_with(egui::Modifiers::COMMAND, key);
    if pressed(egui::Key::O) {
        state.apply(MenuAction::OpenRom);
    }
    if pressed(egui::Key::S) && state.service.is_loaded() {
        state.apply(MenuAction::SaveRom);
    }
    if pressed(egui::Key::T) && state.settings_draft.is_none() {
        state.apply(MenuAction::ShowSettings);
    }
    if ctx.text_edit_focused() || ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    let shifted = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    if pressed_with(shifted, egui::Key::Z) || pressed(egui::Key::Y) {
        state.redo();
    } else if pressed(egui::Key::Z) {
        state.undo();
    }
}

pub fn close_guard(ctx: &egui::Context, state: &mut AppState) {
    if state.quit_requested {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else if ctx.input(|i| i.viewport().close_requested()) && state.service.is_dirty() {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        state.apply(MenuAction::Quit);
    }
}

/// The drivers of all other backends stay in memory once they were asked for adapters.
fn needs_only_vulkan() -> bool {
    if !cfg!(target_os = "linux") || wgpu::Backends::from_env().is_some() {
        return false;
    }
    let backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    pollster::block_on(instance.enumerate_adapters(backends))
        .iter()
        .any(|adapter| adapter.get_info().device_type != wgpu::DeviceType::Cpu)
}

fn wgpu_setup() -> WgpuSetup {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    if needs_only_vulkan() {
        setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
    }
    let default_device = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..default_device(adapter)
    });
    setup.into()
}

pub fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: WgpuConfiguration {
            wgpu_setup: wgpu_setup(),
            ..Default::default()
        },
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(MIN_WINDOW_SIZE),
        ..Default::default()
    }
}

pub fn run(rom: Option<PathBuf>) -> eframe::Result {
    memory::keep_small();
    let mut state = AppState::with_config_dir(config_dir());
    let last_rom = state
        .settings
        .last_rom
        .clone()
        .filter(|_| state.settings.auto_load_rom);
    if let Some(path) = rom.or(last_rom) {
        state.open_rom(path);
    }
    eframe::run_native(
        APP_TITLE,
        native_options(),
        Box::new(move |cc| Ok(Box::new(Quad64App::new(cc, state)))),
    )
}
