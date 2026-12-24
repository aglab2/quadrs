use crate::panels::placeholder;
use crate::script_dumps::{DUMP_KINDS, DumpSection, DumpText, ScriptDumpState, kind_label};
use crate::service::RomService;
use crate::state::AppState;
use eframe::egui;
use egui::text::{LayoutJob, TextFormat};
use quad64_sm64::{DumpObjectSort, ScriptKind};

const OBJECTS_WIDTH: f32 = 230.0;
const DISPLAY_LISTS_WIDTH: f32 = 90.0;
const LIST_MIN_WIDTH: f32 = 70.0;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let AppState {
        service,
        script_dumps: dumps,
        ..
    } = state;
    options(ui, dumps);
    tabs(ui, dumps);
    if !dumps.sync(service) {
        ui.separator();
        placeholder(ui, "No level loaded");
        return;
    }
    let geometry = matches!(dumps.kind(), ScriptKind::GeoLayout | ScriptKind::Fast3D);
    if dumps.section == DumpSection::Level && geometry {
        areas(ui, dumps, service);
    }
    ui.separator();
    if dumps.section == DumpSection::Objects {
        egui::Panel::left("script_dump_objects")
            .resizable(true)
            .default_size(OBJECTS_WIDTH)
            .size_range(LIST_MIN_WIDTH..=OBJECTS_WIDTH * 2.0)
            .show(ui, |ui| objects(ui, dumps, service));
    }
    dumps.sync(service);
    if dumps.kind() == ScriptKind::Fast3D {
        egui::Panel::left("script_dump_display_lists")
            .resizable(true)
            .default_size(DISPLAY_LISTS_WIDTH)
            .size_range(LIST_MIN_WIDTH..=DISPLAY_LISTS_WIDTH * 2.0)
            .show(ui, |ui| display_lists(ui, dumps));
    }
    dumps.sync(service);
    egui::CentralPanel::default_margins().show(ui, |ui| {
        let id = (dumps.section.label(), kind_label(dumps.kind()));
        if dumps.word_wrap {
            wrapped_text(ui, dumps.text(), id);
        } else {
            plain_text(ui, dumps.text(), id);
        }
    });
}

fn options(ui: &mut egui::Ui, dumps: &mut ScriptDumpState) {
    ui.horizontal_wrapped(|ui| {
        let o = &mut dumps.options;
        ui.checkbox(&mut o.rom_address, "Show ROM address");
        ui.checkbox(&mut o.seg_address, "Show segment address");
        ui.checkbox(&mut o.comments, "Show generated comments");
        ui.checkbox(&mut o.format, "Format bytes");
        ui.checkbox(&mut o.indent, "Indent bytes");
        ui.checkbox(&mut dumps.word_wrap, "Word wrap");
    });
}

fn tabs(ui: &mut egui::Ui, dumps: &mut ScriptDumpState) {
    ui.horizontal(|ui| {
        for section in DumpSection::ALL {
            if ui
                .selectable_label(dumps.section == section, section.label())
                .clicked()
            {
                dumps.select_section(section);
            }
        }
        ui.separator();
        for kind in DUMP_KINDS {
            if ui
                .selectable_label(dumps.kind() == kind, kind_label(kind))
                .clicked()
            {
                dumps.select_kind(kind);
            }
        }
        ui.separator();
        let copy = egui::Button::new("Copy");
        if ui
            .add_enabled(!dumps.text().as_str().is_empty(), copy)
            .clicked()
        {
            ui.ctx().copy_text(dumps.text().as_str().to_owned());
        }
    });
}

fn areas(ui: &mut egui::Ui, dumps: &mut ScriptDumpState, service: &RomService) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Dump area:");
        for id in service.area_ids() {
            if ui
                .selectable_label(dumps.area_id == id, format!("Area {id}"))
                .clicked()
            {
                dumps.select_area(id);
            }
        }
    });
}

fn objects(ui: &mut egui::Ui, dumps: &mut ScriptDumpState, service: &RomService) {
    let mut sort = dumps.sort();
    ui.horizontal(|ui| {
        ui.label("Sort by:");
        egui::ComboBox::from_id_salt("script_dump_sort")
            .width(ui.available_width())
            .truncate()
            .selected_text(sort.label())
            .show_ui(ui, |ui| {
                for s in DumpObjectSort::ALL {
                    ui.selectable_value(&mut sort, s, s.label());
                }
            });
    });
    if sort != dumps.sort() {
        dumps.sort_by(service, sort);
    }
    let names = dumps.objects();
    let clicked = list(
        ui,
        "script_dump_object_list",
        names.len(),
        dumps.object_index(),
        |i| names[i].name.clone(),
    );
    if let Some(index) = clicked {
        dumps.select_object(index);
    }
}

fn display_lists(ui: &mut egui::Ui, dumps: &mut ScriptDumpState) {
    let labels = dumps.display_lists();
    let clicked = list(
        ui,
        "script_dump_display_list_list",
        labels.len(),
        dumps.display_list,
        |i| labels[i].clone(),
    );
    if let Some(index) = clicked {
        dumps.display_list = index;
    }
}

fn list(
    ui: &mut egui::Ui,
    id: &str,
    count: usize,
    selected: usize,
    label: impl Fn(usize) -> String,
) -> Option<usize> {
    let mut clicked = None;
    let height = (ui.text_style_height(&egui::TextStyle::Button)
        + 2.0 * ui.spacing().button_padding.y)
        .max(ui.spacing().interact_size.y);
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show_rows(ui, height, count, |ui, rows| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            for i in rows {
                if ui.selectable_label(i == selected, label(i)).clicked() {
                    clicked = Some(i);
                }
            }
        });
    clicked
}

struct LineStyle {
    font: egui::FontId,
    text: egui::Color32,
    comment: egui::Color32,
}

impl LineStyle {
    fn of(ui: &egui::Ui) -> Self {
        let visuals = ui.visuals();
        Self {
            font: egui::TextStyle::Monospace.resolve(ui.style()),
            text: visuals.text_color(),
            comment: if visuals.dark_mode {
                egui::Color32::LIGHT_GREEN
            } else {
                egui::Color32::from_rgb(0x00, 0x80, 0x00)
            },
        }
    }

    fn append(&self, job: &mut LayoutJob, line: &str) {
        let comment = line.find("// ").unwrap_or(line.len());
        let format = |color| TextFormat::simple(self.font.clone(), color);
        job.append(&line[..comment], 0.0, format(self.text));
        if comment < line.len() {
            job.append(&line[comment..], 0.0, format(self.comment));
        }
    }
}

fn plain_text(ui: &mut egui::Ui, text: &DumpText, id: (&str, &str)) {
    let style = LineStyle::of(ui);
    let height = ui.text_style_height(&egui::TextStyle::Monospace);
    let glyph = ui.fonts_mut(|f| f.glyph_width(&style.font, '0'));
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .id_salt(("script_dump_text", id))
        .auto_shrink(false)
        .show_rows(ui, height, text.line_count(), |ui, rows| {
            ui.set_min_width(text.longest_line() as f32 * glyph);
            for i in rows {
                let mut job = LayoutJob::default();
                style.append(&mut job, text.line(i));
                ui.add(egui::Label::new(job).selectable(true).extend());
            }
        });
}

fn wrapped_text(ui: &mut egui::Ui, text: &DumpText, id: (&str, &str)) {
    let style = LineStyle::of(ui);
    egui::ScrollArea::vertical()
        .id_salt(("script_dump_wrapped_text", id))
        .auto_shrink(false)
        .show(ui, |ui| {
            let mut job = LayoutJob::default();
            for i in 0..text.line_count() {
                if i > 0 {
                    job.append(
                        "\n",
                        0.0,
                        TextFormat::simple(style.font.clone(), style.text),
                    );
                }
                style.append(&mut job, text.line(i));
            }
            ui.add(egui::Label::new(job).selectable(true).wrap());
        });
}
