use eframe::egui;
use image::RgbaImage;
use quad64_app::layout::CentralView;
use quad64_app::textures::{
    CI_NOTICE, COMPRESSED_NOTICE, export_image, import_image, read_image, write_image,
};
use quad64_app::{AppState, MenuAction, TextureTab, TextureTarget, compose};
use quad64_sm64::{TextureCategory, TextureFormat};
use sha1::{Digest, Sha1};
use std::path::PathBuf;

#[path = "../../quad64-sm64/tests/support/extended_rom.rs"]
mod extended_rom;
#[allow(dead_code)]
#[path = "../../quad64-sm64/tests/support/golden.rs"]
mod golden;

use extended_rom::{extended_rom, test_image};
use golden::{record, text};

const BOB: u16 = 0x09;

fn fixture() -> Option<Vec<u8>> {
    let path = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../ROMs/baserom.us.z64"
            ))
        });
    let rom = std::fs::read(path).ok();
    if rom.is_none() {
        eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
    }
    rom
}

fn edited_rom(id: &str) -> &str {
    text(record("texture_edits", id), "rom_sha1")
}

fn sha1(data: &[u8]) -> String {
    Sha1::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Harness {
    ctx: egui::Context,
    state: AppState,
}

#[derive(Default)]
struct Frame {
    texts: Vec<(String, egui::Pos2)>,
    images: Vec<egui::Rect>,
}

impl Frame {
    fn collect(&mut self, shape: &egui::Shape) {
        match shape {
            egui::Shape::Text(t) => self.texts.push((
                t.galley.text().to_string(),
                t.visual_bounding_rect().center(),
            )),
            egui::Shape::Rect(r) if r.brush.is_some() => self.images.push(r.rect),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| self.collect(s)),
            _ => {}
        }
    }

    fn thumbnails(&self) -> Vec<egui::Pos2> {
        self.images
            .iter()
            .filter(|r| r.width() == 28.0)
            .map(|r| r.center())
            .collect()
    }
}

impl Harness {
    fn new(rom: Vec<u8>, level: u16) -> Self {
        let mut state = AppState::new();
        state.service.open_bytes(rom).unwrap();
        state.apply(MenuAction::LoadLevel(level));
        state.apply(MenuAction::ShowView(CentralView::Textures));
        assert_eq!(state.error, None);
        Self {
            ctx: egui::Context::default(),
            state,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> Frame {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            compose(ui, &mut self.state);
        });
        let mut frame = Frame::default();
        for s in std::mem::take(&mut output.shapes) {
            frame.collect(&s.shape);
        }
        output.drop_without_applying_deltas();
        frame
    }

    fn visible(&mut self) -> Frame {
        self.frame(Vec::new());
        self.frame(Vec::new())
    }

    fn shows(&mut self, text: &str) -> bool {
        self.visible().texts.iter().any(|(t, _)| t == text)
    }

    fn click_at(&mut self, pos: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }

    fn click(&mut self, text: &str) {
        let visible = self.visible().texts;
        let pos = visible
            .iter()
            .rfind(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("{text:?} not visible in {visible:?}"))
            .1;
        self.click_at(pos);
    }

    fn click_thumbnail(&mut self, index: usize) {
        let pos = self.visible().thumbnails()[index];
        self.click_at(pos);
    }

    fn rom_sha1(&self) -> String {
        sha1(self.state.service.session().unwrap().data())
    }
}

fn png(dir: &tempfile::TempDir, width: usize, height: usize) -> PathBuf {
    let image =
        RgbaImage::from_raw(width as u32, height as u32, test_image(width, height)).unwrap();
    write_image(&dir.path().join("import.png"), &image).unwrap()
}

#[test]
fn compressed_level_textures_are_shown_but_not_importable() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::new(rom, BOB);
    for (category, key) in TextureCategory::ALL
        .into_iter()
        .zip(["all", "level", "models", "objects"])
    {
        h.click(category.label());
        let count = &record("texture_lists", &format!("us:09:{key}"))["textures"];
        assert!(h.shows(&format!("{count} textures, none selected")));
    }
    h.click(TextureCategory::Level.label());
    assert_eq!(h.visible().thumbnails().len(), 18);

    h.click_thumbnail(2);
    let row = record("textures", "us:09:level:002");
    let (width, height) = text(row, "size").split_once('x').unwrap();
    for text in [
        format!("Seg Addr: {}", text(row, "address")),
        "ROM Address: N/A (compressed)".into(),
        format!("Format: {}", text(row, "format")),
        format!("Width: {width}"),
        format!("Height: {height}"),
        COMPRESSED_NOTICE.into(),
    ] {
        assert!(h.shows(&text), "{text:?}");
    }
    h.click("Import from image file");
    assert!(!h.state.textures.is_dialog_open());

    let dir = tempfile::tempdir().unwrap();
    let path = png(&dir, 32, 32);
    let target = TextureTarget::Level(h.state.textures.selected.unwrap());
    assert!(!import_image(&mut h.state, &target, &path));
    assert!(h.shows("Error"));
    h.click("OK");
    assert_eq!(h.state.error, None);
    assert!(!h.state.service.is_dirty());

    h.click("Export to image file");
    assert!(h.state.textures.is_dialog_open());

    h.state.apply(MenuAction::LoadLevel(0x05));
    let count = &record("texture_lists", "us:05:level")["textures"];
    assert!(h.shows(&format!("{count} textures, none selected")));
    h.state.apply(MenuAction::CloseRom);
    assert!(h.shows("Texture editor"));
}

#[test]
fn level_texture_import_matches_original_and_keeps_the_selection() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::new(extended_rom(&rom), BOB);
    let original = h.rom_sha1();
    assert_eq!(original, edited_rom("ext:unedited"));
    h.click_thumbnail(0);
    let selected = h.state.textures.selected.unwrap();
    assert_eq!(format!("{:08X}", selected.address), "09005800");
    let rom_address = golden::address(record("textures", "ext:09:all:000"), "rom").unwrap();
    assert!(h.shows(&format!("ROM Address: {rom_address:X}")));
    let target = TextureTarget::Level(selected);

    let dir = tempfile::tempdir().unwrap();
    for name in ["export.png", "export.bmp"] {
        let path = dir.path().join(name);
        assert!(export_image(&mut h.state, &target, &path));
        assert!(import_image(&mut h.state, &target, &path));
        assert_eq!(h.rom_sha1(), original, "{name}");
    }

    let path = png(&dir, selected.width as usize, selected.height as usize);
    let scene = h.state.viewport.scene(&h.state.service);
    assert!(import_image(&mut h.state, &target, &path));
    assert_eq!(h.rom_sha1(), edited_rom("ext:09:import:09005800"));
    let edited = h.state.viewport.scene(&h.state.service);
    assert_ne!(scene.models, edited.models);
    assert_eq!(edited.id, h.state.viewport.scene(&h.state.service).id);
    assert!(h.shows("Seg Addr: 09005800"));
    assert_eq!(h.state.textures.selected, Some(selected));
    let session = h.state.service.session().unwrap();
    let pixels = session.texture_pixels(&selected).unwrap();
    assert_ne!(
        pixels,
        read_image(&dir.path().join("export.png"))
            .unwrap()
            .into_raw()
    );

    let path = png(&dir, 100, 70);
    assert!(import_image(&mut h.state, &target, &path));
    assert_eq!(h.state.textures.selected, Some(selected));

    let junk = dir.path().join("junk.png");
    std::fs::write(&junk, [0u8; 32]).unwrap();
    let before = h.rom_sha1();
    assert!(!import_image(&mut h.state, &target, &junk));
    assert!(h.state.error.take().is_some());
    assert_eq!(h.rom_sha1(), before);

    h.click("Import from image file");
    assert!(h.state.textures.is_dialog_open());
}

#[test]
fn other_textures_offer_every_format() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::new(extended_rom(&rom), BOB);
    h.click(TextureTab::Other.label());
    h.click("Menu");
    assert!(h.shows("16 textures, none selected"));
    h.click_thumbnail(0);
    let row = record("other_textures", "ext:09:3:000");
    assert!(h.shows(&format!("Name: {}", text(row, "name"))));
    assert!(h.shows(&format!("Seg Addr: {}", text(row, "address"))));
    let rom_address = golden::address(row, "rom").unwrap();
    assert!(h.shows(&format!("ROM Address: {rom_address:X}")));

    let session = h.state.service.session().unwrap();
    let texture = session.other_textures().unwrap()[3].textures[0].clone();
    for format in TextureFormat::ALL {
        let current = h.state.textures.format.unwrap_or(texture.format);
        h.click(current.name());
        for f in TextureFormat::ALL {
            assert!(h.shows(f.name()), "{}", f.name());
        }
        h.click(format.name());
        assert_eq!(h.state.textures.format, Some(format));
        let target = TextureTarget::Other(texture.clone(), format);
        let blocker = target.import_blocker(h.state.service.session().unwrap());
        match format {
            TextureFormat::Ci4 | TextureFormat::Ci8 => {
                assert_eq!(blocker.as_deref(), Some(CI_NOTICE));
            }
            TextureFormat::Rgba32 => assert!(blocker.unwrap().contains("4096 bytes")),
            _ => assert_eq!(blocker, None),
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let path = png(&dir, texture.width, texture.height);
    let target = TextureTarget::Other(texture.clone(), texture.format);
    assert!(import_image(&mut h.state, &target, &path));
    assert_eq!(h.rom_sha1(), edited_rom("ext:09:import_other:3:000"));
    assert!(h.shows(&format!("Name: {}", text(row, "name"))));
}

#[test]
fn sky_background_edits_match_original() {
    let Some(rom) = fixture() else { return };
    let mut h = Harness::new(rom.clone(), BOB);
    h.click(TextureTab::Sky.label());
    assert!(h.shows(COMPRESSED_NOTICE));
    h.click("Import from image file");
    assert!(!h.state.textures.is_dialog_open());

    let ext = extended_rom(&rom);
    let mut h = Harness::new(ext.clone(), BOB);
    h.click(TextureTab::Sky.label());
    assert!(h.shows("Width: 248") && h.shows("Height: 248"));
    let dir = tempfile::tempdir().unwrap();
    let path = png(&dir, 248, 248);
    assert!(import_image(&mut h.state, &TextureTarget::Sky, &path));
    assert_eq!(h.rom_sha1(), edited_rom("ext:09:01:import_sky"));

    let mut h = Harness::new(ext, BOB);
    h.click(TextureTab::Sky.label());
    h.click("Use solid color");
    h.visible();
    assert!(!h.state.textures.sky().uses_texture());
    assert!(quad64_app::textures::set_sky_color(
        &mut h.state,
        [3, 17, 30],
        false
    ));
    assert_eq!(h.rom_sha1(), edited_rom("ext:09:01:sky_color"));
    assert!(h.shows("17"));
    h.click("Match fog color with bg color");
    assert_eq!(h.rom_sha1(), edited_rom("ext:09:01:sky_and_fog_color"));
    h.click("Use texture");
    h.visible();
    assert!(h.state.textures.sky().uses_texture());

    h.state.apply(MenuAction::LoadLevel(0x19));
    assert!(h.shows("The end cake picture cannot be edited."));
}
