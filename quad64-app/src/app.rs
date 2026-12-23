use crate::file_dialog;
use crate::layout::{MIN_WINDOW_SIZE, WINDOW_SIZE};
use crate::panels::compose;
use crate::state::{AppState, RendererInfo};
use eframe::egui;
use std::path::PathBuf;

pub const APP_TITLE: &str = "Quad64";

pub struct Quad64App {
    pub state: AppState,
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
        match &state.renderer {
            Some(r) => eprintln!("renderer: wgpu {} ({})", r.backend, r.adapter),
            None => eprintln!("renderer: wgpu render state unavailable"),
        }
        Self { state }
    }
}

impl eframe::App for Quad64App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        file_dialog::poll(ui.ctx(), &mut self.state);
        compose(ui, &mut self.state);
        if self.state.quit_requested {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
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
    let mut state = AppState::new();
    if let Some(path) = rom {
        state.open_rom(path);
    }
    eframe::run_native(
        APP_TITLE,
        native_options(),
        Box::new(move |cc| Ok(Box::new(Quad64App::new(cc, state)))),
    )
}
