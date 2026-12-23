use crate::state::AppState;
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub const ROM_FILTERS: [(&str, &[&str]); 5] = [
    ("SM64 ROM", &["z64", "v64", "n64"]),
    ("Z64 ROM", &["z64"]),
    ("V64 ROM", &["v64"]),
    ("N64 ROM", &["n64"]),
    ("All Files", &["*"]),
];

#[derive(Default)]
pub enum OpenDialog {
    #[default]
    Closed,
    Requested,
    Pending(Receiver<Option<PathBuf>>),
}

fn spawn(ctx: &egui::Context) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let picked = ROM_FILTERS
        .iter()
        .fold(
            rfd::AsyncFileDialog::new().set_title("Load ROM"),
            |d, (name, extensions)| d.add_filter(*name, extensions),
        )
        .pick_file();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let path = pollster::block_on(picked).map(|f| f.path().to_path_buf());
        let _ = tx.send(path);
        ctx.request_repaint();
    });
    rx
}

pub fn poll(ctx: &egui::Context, state: &mut AppState) {
    match &state.open_dialog {
        OpenDialog::Closed => {}
        OpenDialog::Requested => state.open_dialog = OpenDialog::Pending(spawn(ctx)),
        OpenDialog::Pending(rx) => match rx.try_recv() {
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                state.open_dialog = OpenDialog::Closed;
                state.error = Some("The file dialog could not be opened".into());
            }
            Ok(picked) => {
                state.open_dialog = OpenDialog::Closed;
                if let Some(path) = picked {
                    state.open_rom(path);
                }
            }
        },
    }
}
