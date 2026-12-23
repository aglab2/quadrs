use crate::panels::placeholder;
use crate::state::AppState;
use crate::textures::{FileRequest, ImageKey, TextureEditor, TextureTab, TextureTarget};
use crate::textures::{set_sky_color, use_sky_texture};
use eframe::egui;
use quad64_sm64::{RomSession, SkyBackground, TextureCategory, TextureFormat, TextureInfo};

const THUMB_SIZE: f32 = 32.0;
const INFO_WIDTH: f32 = 220.0;
const PREVIEW_SIZE: f32 = 192.0;
const FORMAT_LIST_HEIGHT: f32 = 320.0;
const EDITABLE_COLOR: egui::Color32 = egui::Color32::GOLD;
const COMPRESSED_COLOR: egui::Color32 = egui::Color32::from_rgb(0xB2, 0x22, 0x22);

enum SkyEdit {
    Color([u8; 3], bool),
    Texture,
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let AppState {
        service, textures, ..
    } = state;
    let Some(session) = service.session().filter(|s| s.level().is_ok()) else {
        placeholder(ui, "Texture editor");
        return;
    };
    let result = textures.sync(session).and_then(|()| {
        ui.horizontal(|ui| {
            for tab in TextureTab::ALL {
                ui.selectable_value(&mut textures.tab, tab, tab.label());
            }
        });
        ui.separator();
        match textures.tab {
            TextureTab::Level => level_tab(ui, textures, session).map(|()| None),
            TextureTab::Other => other_tab(ui, textures, session).map(|()| None),
            TextureTab::Sky => Ok(sky_tab(ui, textures, session)),
        }
    });
    match result {
        Ok(None) => {}
        Ok(Some(SkyEdit::Color(color, fog))) => {
            set_sky_color(state, color, fog);
        }
        Ok(Some(SkyEdit::Texture)) => {
            use_sky_texture(state);
        }
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }
}

fn info_panel(ui: &mut egui::Ui, id: &'static str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::right(id)
        .resizable(false)
        .default_size(INFO_WIDTH)
        .size_range(INFO_WIDTH..=INFO_WIDTH)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
        });
}

fn rom_address_text(address: Option<u32>) -> String {
    address.map_or_else(
        || "ROM Address: N/A (MIO0 compressed)".into(),
        |a| format!("ROM Address: {a:X}"),
    )
}

fn info_labels(
    ui: &mut egui::Ui,
    address: u32,
    rom_address: Option<u32>,
    format: TextureFormat,
    size: (usize, usize),
) {
    ui.label(format!("Seg Addr: {address:08X}"));
    ui.label(rom_address_text(rom_address));
    ui.label(format!("Format: {}", format.name()));
    ui.label(format!("Width: {}", size.0));
    ui.label(format!("Height: {}", size.1));
}

fn preview(ui: &mut egui::Ui, image: Result<egui::TextureHandle, String>) {
    match image {
        Ok(texture) => {
            let size = texture.resolution_vec2();
            let bound = egui::Vec2::splat(PREVIEW_SIZE.min(ui.available_width()));
            let fit = (bound / size).min_elem();
            let scale = if fit >= 1.0 { fit.floor() } else { fit };
            ui.add(
                egui::Image::from_texture(egui::load::SizedTexture::new(
                    texture.id(),
                    size * scale,
                ))
                .bg_fill(ui.visuals().extreme_bg_color),
            );
        }
        Err(e) => {
            ui.weak(format!("No preview: {e}"));
        }
    }
}

fn file_buttons(
    ui: &mut egui::Ui,
    editor: &mut TextureEditor,
    session: &RomSession,
    target: &TextureTarget,
    enabled: bool,
) {
    let idle = enabled && !editor.is_dialog_open();
    let blocker = target.import_blocker(session);
    if ui
        .add_enabled(
            idle && blocker.is_none(),
            egui::Button::new("Import from image file"),
        )
        .clicked()
    {
        editor.request(FileRequest::Import(target.clone()));
    }
    if ui
        .add_enabled(idle, egui::Button::new("Export to image file"))
        .clicked()
    {
        editor.request(FileRequest::Export(target.clone()));
    }
    if let Some(reason) = blocker {
        ui.weak(reason);
    }
}

fn thumbnail(
    ui: &mut egui::Ui,
    selected: bool,
    editable: bool,
    hint: &str,
    image: impl FnOnce(&egui::Context) -> Result<egui::TextureHandle, String>,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::splat(THUMB_SIZE), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, hint));
    if !ui.is_rect_visible(rect) {
        return false;
    }
    if selected || response.hovered() {
        let color = if editable {
            EDITABLE_COLOR
        } else {
            COMPRESSED_COLOR
        };
        let color = if selected {
            color
        } else {
            color.gamma_multiply(0.5)
        };
        ui.painter().rect_filled(rect, 0.0, color);
    }
    match image(ui.ctx()) {
        Ok(texture) => {
            egui::Image::from_texture(egui::load::SizedTexture::from_handle(&texture))
                .paint_at(ui, rect.shrink(2.0));
        }
        Err(_) => {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "?",
                egui::FontId::default(),
                ui.visuals().text_color(),
            );
        }
    }
    response.on_hover_text(hint).clicked()
}

fn grid(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.horizontal_wrapped(add);
        });
}

fn level_image(
    ctx: &egui::Context,
    editor: &mut TextureEditor,
    session: &RomSession,
    t: &TextureInfo,
) -> Result<egui::TextureHandle, String> {
    let key = ImageKey::Texture(t.address, t.format, t.width, t.height);
    editor.image(ctx, key, || TextureTarget::Level(*t).pixels(session))
}

fn level_tab(
    ui: &mut egui::Ui,
    editor: &mut TextureEditor,
    session: &RomSession,
) -> Result<(), String> {
    ui.horizontal(|ui| {
        for category in TextureCategory::ALL {
            ui.selectable_value(&mut editor.category, category, category.label());
        }
    });
    let textures = session
        .textures(editor.category)
        .map_err(|e| e.to_string())?;
    info_panel(ui, "level_texture_info", |ui| {
        ui.heading("Info");
        let Some(t) = editor.selected else {
            ui.weak(format!("{} textures, none selected", textures.len()));
            return;
        };
        let image = level_image(ui.ctx(), editor, session, &t);
        preview(ui, image);
        let size = (t.width as usize, t.height as usize);
        info_labels(ui, t.address, t.rom_address, t.format, size);
        file_buttons(ui, editor, session, &TextureTarget::Level(t), true);
    });
    grid(ui, ("level_textures", editor.category), |ui| {
        for t in &textures {
            let clicked = thumbnail(
                ui,
                editor.selected == Some(*t),
                t.is_editable(),
                &format!("{:08X}", t.address),
                |ctx| level_image(ctx, editor, session, t),
            );
            if clicked {
                editor.selected = Some(*t);
            }
        }
    });
    Ok(())
}

fn other_tab(
    ui: &mut egui::Ui,
    editor: &mut TextureEditor,
    session: &RomSession,
) -> Result<(), String> {
    let blocks = editor.blocks(session)?;
    if blocks.is_empty() {
        ui.weak("There is no list of other textures for this ROM region.");
        return Ok(());
    }
    let names: Vec<String> = blocks.iter().map(|b| b.name.clone()).collect();
    ui.horizontal_wrapped(|ui| {
        for (i, name) in names.iter().enumerate() {
            if ui.selectable_label(editor.block == i, name).clicked() {
                editor.select_other(i, None);
            }
        }
    });
    let block = editor.block;
    let textures = editor
        .blocks(session)?
        .get(block)
        .map_or_else(Vec::new, |b| b.textures.clone());
    info_panel(ui, "other_texture_info", |ui| {
        ui.heading("Info");
        let Some((i, t)) = editor.other.and_then(|i| Some((i, textures.get(i)?))) else {
            ui.weak(format!("{} textures, none selected", textures.len()));
            return;
        };
        let mut format = editor.format.unwrap_or(t.format);
        let target = TextureTarget::Other(t.clone(), format);
        let image = if format.is_ci() {
            Err("CI textures need a palette".into())
        } else {
            let key = ImageKey::Other(block, i, format);
            editor.image(ui.ctx(), key, || target.pixels(session))
        };
        preview(ui, image);
        ui.label(format!("Name: {}", t.name));
        info_labels(ui, t.address, t.rom_address, t.format, (t.width, t.height));
        ui.horizontal(|ui| {
            ui.label("Treat as");
            egui::ComboBox::from_id_salt("other_texture_format")
                .height(FORMAT_LIST_HEIGHT)
                .selected_text(format.name())
                .show_ui(ui, |ui| {
                    for f in TextureFormat::ALL {
                        ui.selectable_value(&mut format, f, f.name());
                    }
                });
        });
        file_buttons(ui, editor, session, &target, !format.is_ci());
        editor.format = Some(format);
    });
    grid(ui, ("other_textures", block), |ui| {
        for (i, t) in textures.iter().enumerate() {
            let clicked = thumbnail(
                ui,
                editor.other == Some(i),
                t.rom_address.is_some(),
                &t.name,
                |ctx| {
                    editor.image(ctx, ImageKey::Other(block, i, t.format), || {
                        TextureTarget::Other(t.clone(), t.format).pixels(session)
                    })
                },
            );
            if clicked {
                editor.select_other(block, Some(i));
            }
        }
    });
    Ok(())
}

fn color_field(ui: &mut egui::Ui, label: &str, value: &mut u8) -> bool {
    ui.label(label);
    let response = ui.add(egui::DragValue::new(value).range(0..=31).speed(0.1));
    response.drag_stopped() || response.lost_focus() || (response.changed() && !response.dragged())
}

fn sky_tab(ui: &mut egui::Ui, editor: &mut TextureEditor, session: &RomSession) -> Option<SkyEdit> {
    let sky = editor.sky().clone();
    if !sky.is_editable() {
        ui.weak(if sky.is_end_cake {
            "The end cake picture cannot be edited."
        } else {
            "This area does not draw a background."
        });
        return None;
    }
    let mut edit = None;
    let uses_texture = sky.uses_texture();
    info_panel(ui, "sky_info", |ui| {
        if ui.radio(!uses_texture, "Use solid color").clicked() && uses_texture {
            edit = Some(SkyEdit::Color([0; 3], editor.match_fog));
        }
        ui.add_enabled_ui(!uses_texture, |ui| {
            ui.horizontal(|ui| {
                let [r, g, b] = &mut editor.sky_color;
                let mut done = color_field(ui, "Red", r);
                done |= color_field(ui, "Green", g);
                done |= color_field(ui, "Blue", b);
                if done && editor.sky_color != sky.color() {
                    edit = Some(SkyEdit::Color(editor.sky_color, editor.match_fog));
                }
            });
        });
        let fog = ui.add_enabled(
            sky.fog_editable && !uses_texture,
            egui::Checkbox::new(&mut editor.match_fog, "Match fog color with bg color"),
        );
        if fog.changed() && editor.match_fog {
            edit = Some(SkyEdit::Color(editor.sky_color, true));
        }
        if !sky.fog_editable && !sky.fog_locations.is_empty() {
            ui.weak("The fog color is MIO0 compressed.");
        }
        ui.separator();
        let texture = ui.add_enabled(
            sky.texture.is_some(),
            egui::RadioButton::new(uses_texture, "Use texture"),
        );
        if texture.clicked() && !uses_texture {
            edit = Some(SkyEdit::Texture);
        }
        ui.heading("Texture Info");
        match &sky.texture {
            Some(t) => {
                let size = (t.width, t.height);
                info_labels(ui, t.address, t.rom_address, TextureFormat::Rgba16, size);
                file_buttons(ui, editor, session, &TextureTarget::Sky, uses_texture);
            }
            None => {
                ui.weak("(no texture found)");
            }
        }
    });
    sky_preview(ui, editor, session, &sky);
    edit
}

fn sky_preview(
    ui: &mut egui::Ui,
    editor: &mut TextureEditor,
    session: &RomSession,
    sky: &SkyBackground,
) {
    let area = ui.available_rect_before_wrap();
    if !sky.uses_texture() {
        let [r, g, b] = SkyBackground::color_rgb8(editor.sky_color);
        let rect = egui::Rect::from_min_size(area.min, egui::Vec2::splat(PREVIEW_SIZE));
        ui.painter()
            .rect_filled(rect, 0.0, egui::Color32::from_rgb(r, g, b));
        return;
    }
    let image = editor.image(ui.ctx(), ImageKey::Sky, || {
        TextureTarget::Sky.pixels(session)
    });
    match image {
        Ok(texture) => {
            let size = texture.resolution_vec2();
            let scale = (area.size() / size).min_elem().clamp(0.1, 2.0);
            let sized = egui::load::SizedTexture::new(texture.id(), size * scale);
            ui.add(egui::Image::from_texture(sized));
        }
        Err(e) => {
            ui.weak(format!("No preview: {e}"));
        }
    }
}
