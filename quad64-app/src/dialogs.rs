use crate::menu::MenuAction;
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{LevelInfo, RomMetadata};

const LEVEL_LIST_HEIGHT: f32 = 320.0;

pub fn level_label(levels: &[LevelInfo], level_id: u16) -> String {
    levels
        .iter()
        .find(|l| l.level_id == level_id)
        .map_or_else(|| format!("0x{level_id:02X}"), LevelInfo::label)
}

pub fn rom_info_rows(meta: &RomMetadata) -> [(&'static str, String); 5] {
    let file_name = meta
        .path
        .as_deref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    [
        ("File Name", file_name),
        ("Internal Name", meta.internal_name.clone()),
        ("Region", meta.region.label().into()),
        ("Endianness", meta.format.endian_label().into()),
        ("Size (MB)", (meta.size / 1024 / 1024).to_string()),
    ]
}

pub fn show(ctx: &egui::Context, state: &mut AppState) {
    select_level(ctx, state);
    rom_info(ctx, state);
    error(ctx, state);
}

fn select_level(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut selected) = state.level_dialog else {
        return;
    };
    let levels = state.service.levels();
    let mut load = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("select_level")).show(ctx, |ui| {
        ui.heading("Select a Level");
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(LEVEL_LIST_HEIGHT)
            .show(ui, |ui| {
                for level in &levels {
                    let row = ui.selectable_value(&mut selected, level.level_id, level.label());
                    load |= row.double_clicked();
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            load |= ui.button("Load").clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    if load {
        state.level_dialog = None;
        state.apply(MenuAction::LoadLevel(selected));
    } else if cancel || modal.should_close() {
        state.level_dialog = None;
    } else {
        state.level_dialog = Some(selected);
    }
}

fn rom_info(ctx: &egui::Context, state: &mut AppState) {
    let Some(meta) = state.service.metadata() else {
        state.rom_info_open = false;
        return;
    };
    egui::Window::new("ROM Info")
        .open(&mut state.rom_info_open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            egui::Grid::new("rom_info").striped(true).show(ui, |ui| {
                for (name, value) in rom_info_rows(&meta) {
                    ui.label(name);
                    ui.label(value);
                    ui.end_row();
                }
            });
        });
}

fn error(ctx: &egui::Context, state: &mut AppState) {
    let Some(message) = &state.error else {
        return;
    };
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::unique("error")).show(ctx, |ui| {
        ui.heading("Error");
        ui.label(message);
        close = ui.button("OK").clicked();
    });
    if close || modal.should_close() {
        state.error = None;
    }
}
