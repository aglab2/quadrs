use crate::coin_counter;
use crate::controls;
use crate::file_dialog::{FileDialog, FileRequest, SAVE_FORMATS};
use crate::numbers::NumberFormat;
use crate::settings::{FAR_RANGE, FOV_RANGE, NEAR_RANGE, ThemeChoice};
use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{LevelInfo, RomMetadata};

pub const UNSAVED_MESSAGE: &str = "You have unsaved changes, would you like to save the ROM?";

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
    rom_info(ctx, state);
    controls::show(ctx, &mut state.controls_open);
    coin_counter::show(ctx, state);
    settings(ctx, state);
    rename(ctx, state);
    save_as(ctx, state);
    export(ctx, state);
    unsaved(ctx, state);
    error(ctx, state);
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

fn unsaved(ctx: &egui::Context, state: &mut AppState) {
    if state.unsaved.is_none() {
        return;
    }
    let mut answer = None;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
        ui.heading("Save ROM?");
        ui.label(UNSAVED_MESSAGE);
        ui.horizontal(|ui| {
            if ui.button("Yes").clicked() {
                answer = Some(true);
            }
            if ui.button("No").clicked() {
                answer = Some(false);
            }
            cancel = ui.button("Cancel").clicked();
        });
    });
    if let Some(save) = answer {
        state.resolve_unsaved(save);
    } else if cancel || modal.should_close() {
        state.unsaved = None;
    }
}

fn save_as(ctx: &egui::Context, state: &mut AppState) {
    if !state.save_as_open {
        return;
    }
    let mut picked = None;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("save_as")).show(ctx, |ui| {
        ui.heading("Save ROM as");
        for format in SAVE_FORMATS {
            if ui.button(format.label).clicked() {
                picked = Some(format);
            }
        }
        ui.separator();
        cancel = ui.button("Cancel").clicked();
    });
    if let Some(format) = picked {
        state.start_save_as(format);
    } else if cancel || modal.should_close() {
        state.save_as_open = false;
        state.after_save = None;
    }
}

fn export(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut options) = state.export else {
        return;
    };
    let level = state
        .service
        .current_level_id()
        .map_or_else(String::new, |id| level_label(state.service.levels(), id));
    let mut accept = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("export")).show(ctx, |ui| {
        ui.heading("Export JSON");
        ui.separator();
        ui.radio_value(&mut options.whole_rom, false, level);
        ui.radio_value(&mut options.whole_rom, true, "Whole ROM");
        ui.separator();
        ui.checkbox(&mut options.objects, "Objects");
        ui.checkbox(&mut options.warps, "Warps");
        ui.checkbox(&mut options.levels, "Levels");
        ui.checkbox(&mut options.areas, "Areas");
        ui.checkbox(&mut options.collision, "Collision");
        ui.checkbox(&mut options.models, "Models");
        ui.separator();
        ui.checkbox(&mut options.addresses, "ROM addresses");
        ui.horizontal(|ui| {
            accept = ui
                .add_enabled(!options.is_empty(), egui::Button::new("Export"))
                .clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    state.export = Some(options);
    if accept {
        state.start_export(options);
    } else if cancel || modal.should_close() {
        state.export = None;
    }
}

fn rename(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut name) = state.rename.take() else {
        return;
    };
    let mut accept = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("rename_combo")).show(ctx, |ui| {
        ui.heading("Object Combo Name");
        let field = ui.text_edit_singleline(&mut name);
        accept = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            accept |= ui.button("Rename").clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    let trimmed = name.trim();
    if accept && !trimmed.is_empty() {
        state.rename_combo(trimmed);
    } else if !cancel && !modal.should_close() {
        state.rename = Some(name);
    }
}

fn settings(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut draft) = state.settings_draft.take() else {
        return;
    };
    let button_focused = ctx.memory(|m| m.focused().is_some()) && !ctx.text_edit_focused();
    let mut save = !button_focused && ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let mut cancel = false;
    let mut browse = false;
    let modal = egui::Modal::new(egui::Id::unique("settings")).show(ctx, |ui| {
        ui.heading("Settings");
        ui.separator();
        ui.strong("Appearance");
        ui.horizontal(|ui| {
            ui.label("Theme");
            for theme in ThemeChoice::ALL {
                ui.radio_value(&mut draft.theme, theme, theme.label());
            }
        });
        ui.separator();
        ui.strong("Render Settings");
        ui.checkbox(&mut draft.wireframe, "Enable wireframe");
        ui.checkbox(&mut draft.backface_culling, "Enable backface culling");
        ui.checkbox(&mut draft.lighting, "Enable lighting");
        ui.checkbox(&mut draft.translucency, "Enable translucency")
            .on_hover_text(
                "Turn off to draw see-through surfaces solid, which is faster on slow GPUs",
            );
        ui.checkbox(&mut draft.draw_object_models, "Draw Object Models");
        ui.checkbox(&mut draft.draw_water, "Draw Water");
        ui.checkbox(&mut draft.draw_mist, "Draw Mist")
            .on_hover_text("The gas of Hazy Maze Cave and the haze of other levels");
        ui.checkbox(
            &mut draft.hide_objects_without_acts,
            "Hide objects that never appear",
        )
        .on_hover_text(
            "Objects that are turned off in every act, in the 3D view and the object list",
        );
        ui.horizontal(|ui| {
            ui.label("Render Map");
            ui.radio_value(&mut draft.render_collision_map, false, "Visual Map");
            ui.radio_value(&mut draft.render_collision_map, true, "Collision Map");
        });
        let slider = |value, range| egui::Slider::new(value, range).fixed_decimals(0);
        ui.add(slider(&mut draft.field_of_view, FOV_RANGE).text("Field of view"));
        ui.add(slider(&mut draft.near, NEAR_RANGE).text("Near plane"));
        ui.add(slider(&mut draft.far, FAR_RANGE).text("Far plane"));
        ui.separator();
        ui.strong("Editor Settings");
        ui.checkbox(&mut draft.auto_load_rom, "Automatically load last ROM file");
        ui.horizontal(|ui| {
            ui.label("Use Hexadecimal?");
            egui::ComboBox::from_id_salt("number_format")
                .selected_text(draft.number_format.label())
                .show_ui(ui, |ui| {
                    for format in NumberFormat::ALL {
                        ui.selectable_value(&mut draft.number_format, format, format.label());
                    }
                });
        });
        ui.separator();
        ui.strong("Link emulator program");
        ui.horizontal(|ui| {
            browse = ui.button("Browse").clicked();
            let path = draft
                .emulator
                .as_ref()
                .map_or_else(|| "Not set".into(), |p| p.display().to_string());
            ui.add(egui::Label::new(path).truncate());
        });
        ui.checkbox(
            &mut draft.auto_save_on_launch,
            "Automatically save ROM when launching emulator",
        );
        ui.separator();
        ui.horizontal(|ui| {
            save |= ui.button("Save").clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    if browse && matches!(state.file_dialog, FileDialog::Closed) {
        state.file_dialog = FileDialog::Requested(FileRequest::Emulator);
    }
    if save {
        draft.last_rom = state.settings.last_rom.clone();
        state.update_settings(draft);
    } else if !cancel && !modal.should_close() {
        state.settings_draft = Some(draft);
    }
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
