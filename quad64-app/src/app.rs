use crate::menu::menu_bar;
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
        egui::Panel::top("menu_bar").show(ui, |ui| {
            if let Some(action) = menu_bar(ui, self.state.service.is_loaded()) {
                self.state.apply(action);
            }
        });
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.state.status);
                if let Some(r) = &self.state.renderer {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(format!("wgpu {} | {}", r.backend, r.adapter));
                    });
                }
            });
        });
        egui::CentralPanel::default().show(ui, |_| {});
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
            .with_inner_size([1280.0, 800.0]),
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
