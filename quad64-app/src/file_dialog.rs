use crate::state::AppState;
use eframe::egui;
use quad64_sm64::{ExportOptions, RomFormat};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub const ROM_FILTERS: [(&str, &[&str]); 5] = [
    ("SM64 ROM", &["z64", "v64", "n64"]),
    ("Z64 ROM", &["z64"]),
    ("V64 ROM", &["v64"]),
    ("N64 ROM", &["n64"]),
    ("All Files", &["*"]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveFormat {
    pub label: &'static str,
    pub extension: &'static str,
    pub format: RomFormat,
}

pub const SAVE_FORMATS: [SaveFormat; 4] = [
    SaveFormat {
        label: "Z64 ROM (big endian)",
        extension: "z64",
        format: RomFormat::Z64,
    },
    SaveFormat {
        label: "V64 ROM (byte swapped)",
        extension: "v64",
        format: RomFormat::V64,
    },
    SaveFormat {
        label: "N64 ROM (little endian)",
        extension: "n64",
        format: RomFormat::N64,
    },
    SaveFormat {
        label: "N64 ROM (big endian)",
        extension: "n64",
        format: RomFormat::Z64,
    },
];

impl SaveFormat {
    pub fn with_extension(&self, path: PathBuf) -> PathBuf {
        if path.extension().is_some() {
            path
        } else {
            path.with_extension(self.extension)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileRequest {
    OpenRom,
    SaveRom(SaveFormat),
    Emulator,
    ExportJson(ExportOptions),
}

#[derive(Default)]
pub enum FileDialog {
    #[default]
    Closed,
    Requested(FileRequest),
    Pending(FileRequest, Receiver<Option<PathBuf>>),
}

fn spawn(
    ctx: &egui::Context,
    request: FileRequest,
    current: Option<PathBuf>,
    export_name: impl Fn(&ExportOptions) -> String,
) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(dir) = current.as_deref().and_then(|p| p.parent()) {
        dialog = dialog.set_directory(dir);
    }
    let picked: std::pin::Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>> =
        match request {
            FileRequest::OpenRom => Box::pin(
                ROM_FILTERS
                    .iter()
                    .fold(dialog.set_title("Load ROM"), |d, (name, extensions)| {
                        d.add_filter(*name, extensions)
                    })
                    .pick_file(),
            ),
            FileRequest::SaveRom(save) => {
                let name = current
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .map_or_else(|| "rom".into(), |s| s.to_string_lossy().into_owned());
                Box::pin(
                    dialog
                        .set_title("Save ROM as")
                        .add_filter(save.label, &[save.extension])
                        .set_file_name(format!("{name}.{}", save.extension))
                        .save_file(),
                )
            }
            FileRequest::ExportJson(options) => Box::pin(
                dialog
                    .set_title("Export JSON")
                    .add_filter("JSON", &["json"])
                    .set_file_name(export_name(&options))
                    .save_file(),
            ),
            FileRequest::Emulator => {
                Box::pin(dialog.set_title("Select N64 emulator program").pick_file())
            }
        };
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let path = pollster::block_on(picked).map(|f| f.path().to_path_buf());
        let _ = tx.send(path);
        ctx.request_repaint();
    });
    rx
}

pub fn finish(state: &mut AppState, request: FileRequest, path: PathBuf) {
    match request {
        FileRequest::OpenRom => {
            state.open_rom(path);
        }
        FileRequest::SaveRom(save) => {
            state.save_rom_as(save.with_extension(path), save.format);
        }
        FileRequest::Emulator => {
            state.set_emulator(path);
        }
        FileRequest::ExportJson(options) => {
            let path = if path.extension().is_some() {
                path
            } else {
                path.with_extension("json")
            };
            state.export_json(path, options);
        }
    }
}

pub fn poll(ctx: &egui::Context, state: &mut AppState) {
    match &state.file_dialog {
        FileDialog::Closed => {}
        FileDialog::Requested(request) => {
            let request = *request;
            let current = match request {
                FileRequest::Emulator => state.settings.emulator.clone(),
                _ => state.rom_path(),
            };
            state.file_dialog = FileDialog::Pending(
                request,
                spawn(ctx, request, current, |options| state.export_name(options)),
            );
        }
        FileDialog::Pending(request, rx) => {
            let request = *request;
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    state.file_dialog = FileDialog::Closed;
                    state.after_save = None;
                    state.fail("The file dialog could not be opened".into());
                }
                Ok(picked) => {
                    state.file_dialog = FileDialog::Closed;
                    match picked {
                        Some(path) => finish(state, request, path),
                        None => state.after_save = None,
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_formats_follow_the_original_filter_order() {
        assert_eq!(
            SAVE_FORMATS.map(|s| (s.extension, s.format)),
            [
                ("z64", RomFormat::Z64),
                ("v64", RomFormat::V64),
                ("n64", RomFormat::N64),
                ("n64", RomFormat::Z64),
            ]
        );
    }

    #[test]
    fn missing_extension_is_added() {
        let f = SAVE_FORMATS[1];
        assert_eq!(
            f.with_extension("a/hack".into()),
            PathBuf::from("a/hack.v64")
        );
        assert_eq!(
            f.with_extension("a/hack.rom".into()),
            PathBuf::from("a/hack.rom")
        );
    }
}
