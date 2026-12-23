use crate::file_dialog;
use crate::layout::{MIN_WINDOW_SIZE, WINDOW_SIZE};
use crate::menu::MenuAction;
use crate::panels::compose;
use crate::settings::config_dir;
use crate::state::{AppState, RendererInfo};
use crate::textures;
use eframe::egui;
use std::path::PathBuf;

pub const APP_TITLE: &str = "Quad64";

pub struct Quad64App {
    pub state: AppState,
    title: String,
}

impl Quad64App {
    pub fn new(cc: &eframe::CreationContext<'_>, state: AppState) -> Self {
        let mut state = state;
        state.renderer = cc.wgpu_render_state.as_ref().map(|rs| {
            let info = rs.adapter.get_info();
            RendererInfo {
                backend: format!("{:?}", info.backend),
                adapter: info.name,
            }
        });
        state.viewport.format = cc.wgpu_render_state.as_ref().map(|rs| rs.target_format);
        match &state.renderer {
            Some(r) => eprintln!("renderer: wgpu {} ({})", r.backend, r.adapter),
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
    let pressed = |key| {
        let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key);
        ctx.input_mut(|i| i.consume_shortcut(&shortcut))
    };
    if pressed(egui::Key::O) {
        state.apply(MenuAction::OpenRom);
    }
    if pressed(egui::Key::S) && state.service.is_loaded() {
        state.apply(MenuAction::SaveRom);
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

pub fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(MIN_WINDOW_SIZE),
        ..Default::default()
    }
}

pub fn run(rom: Option<PathBuf>) -> eframe::Result {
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
