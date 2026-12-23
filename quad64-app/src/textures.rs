use crate::state::AppState;
use eframe::egui;
use image::imageops::{FilterType, resize};
use image::{ImageBuffer, ImageFormat, ImageReader, Rgba, RgbaImage};
use quad64_sm64::{
    OtherTexture, OtherTextureBlock, RomSession, SKYBOX_ADDRESS, ServiceError, SkyBackground,
    TextureCategory, TextureFormat, TextureInfo,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub const IMAGE_FILTERS: [(&str, &[&str]); 2] = [("PNG", &["png"]), ("BMP", &["bmp"])];
pub const COMPRESSED_NOTICE: &str = "Importing over compressed MIO0 data is not supported. You will need to use an extended ROM file.";
pub const CI_NOTICE: &str = "CI texture importing is not supported.";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextureTab {
    #[default]
    Level,
    Other,
    Sky,
}

impl TextureTab {
    pub const ALL: [Self; 3] = [Self::Level, Self::Other, Self::Sky];

    pub fn label(self) -> &'static str {
        match self {
            Self::Level => "Level Textures",
            Self::Other => "Other Textures",
            Self::Sky => "Sky Background",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextureTarget {
    Level(TextureInfo),
    Other(OtherTexture, TextureFormat),
    Sky,
}

impl TextureTarget {
    pub fn address(&self) -> u32 {
        match self {
            Self::Level(t) => t.address,
            Self::Other(t, _) => t.address,
            Self::Sky => SKYBOX_ADDRESS,
        }
    }

    pub fn import_blocker(&self, session: &RomSession) -> Option<String> {
        let (rom_address, format) = match self {
            Self::Level(t) => (t.rom_address, t.format),
            Self::Other(t, format) => (t.rom_address, *format),
            Self::Sky => {
                let texture = session.sky_background().ok().and_then(|s| s.texture);
                let Some(texture) = texture else {
                    return Some("The level has no background image.".into());
                };
                (texture.rom_address, TextureFormat::Rgba16)
            }
        };
        if format.is_ci() {
            return Some(CI_NOTICE.into());
        }
        if rom_address.is_none() {
            return Some(COMPRESSED_NOTICE.into());
        }
        if let Self::Other(t, format) = self {
            let needed = format.data_size(t.width, t.height);
            if needed > t.data_size() {
                return Some(
                    ServiceError::TextureOverflow {
                        format: format.name(),
                        needed,
                        available: t.data_size(),
                    }
                    .to_string(),
                );
            }
        }
        None
    }

    fn size(&self, session: &RomSession) -> Result<(usize, usize), String> {
        match self {
            Self::Level(t) => Ok((t.width as usize, t.height as usize)),
            Self::Other(t, _) => Ok((t.width, t.height)),
            Self::Sky => session
                .sky_background()
                .map_err(|e| e.to_string())?
                .texture
                .map(|t| (t.width, t.height))
                .ok_or_else(|| "The level has no background image.".into()),
        }
    }

    pub fn pixels(&self, session: &RomSession) -> Result<RgbaImage, String> {
        let (width, height) = self.size(session)?;
        let rgba = match self {
            Self::Level(t) => session.texture_pixels(t),
            Self::Other(t, format) => t.decode(*format, &[]),
            Self::Sky => session.sky_pixels(),
        }
        .map_err(|e| e.to_string())?;
        RgbaImage::from_raw(width as u32, height as u32, rgba)
            .ok_or_else(|| "texture has an unexpected size".into())
    }

    fn import(&self, session: &mut RomSession, image: &RgbaImage) -> Result<(), String> {
        let (width, height) = self.size(session)?;
        let rgba = fit(image, width as u32, height as u32).into_raw();
        match self {
            Self::Level(t) => session.texture_encode(t.address, t.format, width, height, &rgba),
            Self::Other(t, format) => session.import_other_texture(t, *format, &rgba),
            Self::Sky => session.import_sky(&rgba),
        }
        .map_err(|e| e.to_string())
    }
}

pub fn fit(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if image.dimensions() == (width, height) {
        return image.clone();
    }
    let premultiplied = ImageBuffer::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0.map(|c| c as f32 / 255.0);
        Rgba([r * a, g * a, b * a, a])
    });
    let scaled = resize(&premultiplied, width, height, FilterType::Triangle);
    ImageBuffer::from_fn(width, height, |x, y| {
        let [r, g, b, a] = scaled.get_pixel(x, y).0;
        let scale = if a > 0.0 { 1.0 / a } else { 0.0 };
        Rgba([r * scale, g * scale, b * scale, a].map(|c| (c * 255.0).round() as u8))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRequest {
    Import(TextureTarget),
    Export(TextureTarget),
}

#[derive(Debug)]
struct Job {
    request: FileRequest,
    revision: u64,
    area: u8,
}

#[derive(Debug, Default)]
enum Dialog {
    #[default]
    Closed,
    Requested(Job),
    Pending(Job, Receiver<Option<PathBuf>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageKey {
    Texture(u32, TextureFormat, u32, u32),
    Other(usize, usize, TextureFormat),
    Sky,
}

type LoadedImage = Result<egui::TextureHandle, String>;

#[derive(Default)]
struct Cache {
    revision: u64,
    level: u16,
    area: u8,
    blocks: Option<Vec<OtherTextureBlock>>,
    sky: SkyBackground,
    images: HashMap<ImageKey, LoadedImage>,
}

#[derive(Default)]
pub struct TextureEditor {
    pub tab: TextureTab,
    pub category: TextureCategory,
    pub selected: Option<TextureInfo>,
    pub block: usize,
    pub other: Option<usize>,
    pub format: Option<TextureFormat>,
    pub sky_color: [u8; 3],
    pub match_fog: bool,
    dialog: Dialog,
    cache: Cache,
}

impl TextureEditor {
    pub fn sync(&mut self, session: &RomSession) -> Result<(), String> {
        let loaded = session.level().map_err(|e| e.to_string())?;
        let (level, area) = (loaded.level_id(), loaded.current_area_id());
        if (self.cache.revision, self.cache.area) == (loaded.revision, area) {
            return Ok(());
        }
        if (self.cache.level, self.cache.area) != (level, area) {
            self.selected = None;
            self.match_fog = false;
        }
        let sky = session.sky_background().map_err(|e| e.to_string())?;
        self.sky_color = sky.color();
        self.cache = Cache {
            revision: loaded.revision,
            level,
            area,
            blocks: None,
            sky,
            images: HashMap::new(),
        };
        Ok(())
    }

    pub fn sky(&self) -> &SkyBackground {
        &self.cache.sky
    }

    pub fn blocks(&mut self, session: &RomSession) -> Result<&[OtherTextureBlock], String> {
        if self.cache.blocks.is_none() {
            let blocks = session.other_textures().map_err(|e| e.to_string())?;
            self.cache.blocks = Some(blocks);
        }
        Ok(self.cache.blocks.as_deref().unwrap_or_default())
    }

    pub fn select_other(&mut self, block: usize, texture: Option<usize>) {
        self.block = block;
        self.other = texture;
        self.format = None;
    }

    pub fn image(
        &mut self,
        ctx: &egui::Context,
        key: ImageKey,
        pixels: impl FnOnce() -> Result<RgbaImage, String>,
    ) -> LoadedImage {
        self.cache
            .images
            .entry(key)
            .or_insert_with(|| {
                let image = pixels()?;
                let size = [image.width() as usize, image.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                Ok(ctx.load_texture(format!("{key:?}"), color, egui::TextureOptions::NEAREST))
            })
            .clone()
    }

    pub fn request(&mut self, request: FileRequest) {
        if matches!(self.dialog, Dialog::Closed) {
            self.dialog = Dialog::Requested(Job {
                request,
                revision: self.cache.revision,
                area: self.cache.area,
            });
        }
    }

    pub fn is_dialog_open(&self) -> bool {
        !matches!(self.dialog, Dialog::Closed)
    }
}

pub fn read_image(path: &Path) -> Result<RgbaImage, String> {
    ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|e| e.to_string())?
        .decode()
        .map(|i| i.into_rgba8())
        .map_err(|e| e.to_string())
}

pub fn write_image(path: &Path, image: &RgbaImage) -> Result<PathBuf, String> {
    let mut path = path.to_path_buf();
    let format = match ImageFormat::from_path(&path) {
        Ok(format @ (ImageFormat::Png | ImageFormat::Bmp)) => format,
        _ => {
            let mut name = path.into_os_string();
            name.push(".png");
            path = name.into();
            ImageFormat::Png
        }
    };
    image
        .save_with_format(&path, format)
        .map_err(|e| e.to_string())?;
    Ok(path)
}

fn report(state: &mut AppState, result: Result<String, String>) -> bool {
    match result {
        Ok(status) => {
            state.status = status;
            true
        }
        Err(message) => {
            state.status = message.clone();
            state.error = Some(message);
            false
        }
    }
}

pub fn import_image(state: &mut AppState, target: &TextureTarget, path: &Path) -> bool {
    let result = read_image(path)
        .and_then(|image| {
            let session = state.service.session_mut().ok_or("No ROM loaded")?;
            target.import(session, &image)
        })
        .map(|()| {
            format!(
                "Imported {} over texture 0x{:08X}",
                path.display(),
                target.address()
            )
        })
        .map_err(|e| format!("Failed to import {}: {e}", path.display()));
    report(state, result)
}

pub fn export_image(state: &mut AppState, target: &TextureTarget, path: &Path) -> bool {
    let result = state
        .service
        .session()
        .ok_or_else(|| "No ROM loaded".to_string())
        .and_then(|session| target.pixels(session))
        .and_then(|image| write_image(path, &image))
        .map(|path| {
            format!(
                "Exported texture 0x{:08X} to {}",
                target.address(),
                path.display()
            )
        })
        .map_err(|e| format!("Failed to export {}: {e}", path.display()));
    report(state, result)
}

pub fn set_sky_color(state: &mut AppState, color: [u8; 3], match_fog: bool) -> bool {
    edit_sky(state, |s| s.set_sky_color(color, match_fog))
}

pub fn use_sky_texture(state: &mut AppState) -> bool {
    edit_sky(state, RomSession::use_sky_texture)
}

fn edit_sky(
    state: &mut AppState,
    edit: impl FnOnce(&mut RomSession) -> Result<(), ServiceError>,
) -> bool {
    let result = state
        .service
        .session_mut()
        .ok_or(ServiceError::NoLevelLoaded)
        .and_then(edit)
        .map(|()| "Background updated".to_string())
        .map_err(|e| format!("Failed to change the background: {e}"));
    report(state, result)
}

fn spawn(ctx: &egui::Context, request: &FileRequest) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let dialog = IMAGE_FILTERS
        .iter()
        .fold(rfd::AsyncFileDialog::new(), |d, (name, extensions)| {
            d.add_filter(*name, extensions)
        });
    let ctx = ctx.clone();
    let answer = move |file: Option<rfd::FileHandle>| {
        let _ = tx.send(file.map(|f| f.path().to_path_buf()));
        ctx.request_repaint();
    };
    match request {
        FileRequest::Import(_) => {
            let picked = dialog.set_title("Import from image file").pick_file();
            std::thread::spawn(move || answer(pollster::block_on(picked)));
        }
        FileRequest::Export(target) => {
            let picked = dialog
                .set_title("Export to image file")
                .set_file_name(format!("{:08X}.png", target.address()))
                .save_file();
            std::thread::spawn(move || answer(pollster::block_on(picked)));
        }
    }
    rx
}

fn finish(state: &mut AppState, job: &Job, path: &Path) {
    let unchanged = state
        .service
        .session()
        .and_then(|s| s.level().ok())
        .is_some_and(|l| (l.revision, l.current_area_id()) == (job.revision, job.area));
    if !unchanged {
        let message = "The level changed while the file dialog was open".to_string();
        report(state, Err(message));
        return;
    }
    match &job.request {
        FileRequest::Import(target) => import_image(state, target, path),
        FileRequest::Export(target) => export_image(state, target, path),
    };
}

pub fn poll(ctx: &egui::Context, state: &mut AppState) {
    match std::mem::take(&mut state.textures.dialog) {
        Dialog::Closed => {}
        Dialog::Requested(job) => {
            let rx = spawn(ctx, &job.request);
            state.textures.dialog = Dialog::Pending(job, rx);
        }
        Dialog::Pending(job, rx) => match rx.try_recv() {
            Err(TryRecvError::Empty) => state.textures.dialog = Dialog::Pending(job, rx),
            Err(TryRecvError::Disconnected) => {
                report(state, Err("The file dialog could not be opened".into()));
            }
            Ok(Some(path)) => finish(state, &job, &path),
            Ok(None) => {}
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            Rgba([x as u8 * 9, y as u8 * 5, (x + y) as u8, (x * 40) as u8])
        })
    }

    #[test]
    fn same_size_images_are_kept_exactly() {
        let image = sample(8, 4);
        assert_eq!(fit(&image, 8, 4), image);
    }

    #[test]
    fn other_sizes_are_scaled_to_the_texture() {
        let mut image = RgbaImage::from_pixel(64, 64, Rgba([200, 100, 50, 255]));
        assert!(
            fit(&image, 32, 16)
                .pixels()
                .all(|p| p.0 == [200, 100, 50, 255])
        );
        for p in image.pixels_mut().step_by(2) {
            *p = Rgba([0, 255, 0, 0]);
        }
        let scaled = fit(&image, 32, 32);
        assert_eq!(scaled.dimensions(), (32, 32));
        let center = scaled.get_pixel(16, 16).0;
        assert_eq!(center[..3], [200, 100, 50]);
        assert!((100..156).contains(&center[3]));
    }

    #[test]
    fn png_and_bmp_files_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let image = sample(6, 5);
        for name in ["a.png", "b.bmp"] {
            let path = write_image(&dir.path().join(name), &image).unwrap();
            assert_eq!(path, dir.path().join(name));
            assert_eq!(read_image(&path).unwrap(), image, "{name}");
        }
        let path = write_image(&dir.path().join("0A000000"), &image).unwrap();
        assert_eq!(path, dir.path().join("0A000000.png"));
        assert_eq!(read_image(&path).unwrap(), image);
    }

    #[test]
    fn import_errors_are_reported() {
        let mut state = AppState::new();
        assert!(!import_image(
            &mut state,
            &TextureTarget::Sky,
            Path::new("/nonexistent/x.png")
        ));
        assert!(state.error.take().unwrap().contains("x.png"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("junk.png");
        std::fs::write(&path, b"not an image").unwrap();
        assert!(!import_image(&mut state, &TextureTarget::Sky, &path));
        assert!(state.error.take().is_some());
        assert!(!export_image(
            &mut state,
            &TextureTarget::Sky,
            &dir.path().join("out.png")
        ));
        assert_eq!(
            state.error.take().unwrap(),
            format!(
                "Failed to export {}: No ROM loaded",
                dir.path().join("out.png").display()
            )
        );
        assert!(!set_sky_color(&mut state, [1, 2, 3], false));
        assert!(state.error.is_some());
    }
}
