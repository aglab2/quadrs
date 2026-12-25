#![allow(dead_code)]

use eframe::egui;
use quad64_app::app::{close_guard, shortcuts};
use quad64_app::{AppState, compose};
use std::path::PathBuf;

pub fn fixture() -> Option<PathBuf> {
    let path = std::env::var_os("QUAD64_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../ROMs/baserom.us.z64"
            ))
        });
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipping: no fixture ROM (set QUAD64_ROM)");
        None
    }
}

pub fn decomp_fixture() -> Option<PathBuf> {
    let path = std::env::var_os("QUAD64_DECOMP_ROM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../ROMs/decomp_vanilla.z64"
            ))
        });
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipping: no decomp ROM (set QUAD64_DECOMP_ROM)");
        None
    }
}

pub struct Harness {
    pub ctx: egui::Context,
    pub state: AppState,
    pub modifiers: egui::Modifiers,
    pub close_requested: bool,
    pub size: egui::Vec2,
}

fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
    match shape {
        egui::Shape::Text(t) => {
            out.push((
                t.galley.text().to_string(),
                t.visual_bounding_rect().center(),
            ));
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

impl Harness {
    pub fn new() -> Self {
        Self {
            ctx: egui::Context::default(),
            state: AppState::new(),
            modifiers: egui::Modifiers::NONE,
            close_requested: false,
            size: egui::vec2(1280.0, 1400.0),
        }
    }

    pub fn frame(&mut self, mut events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        events.insert(0, egui::Event::ModifiersChanged(self.modifiers));
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        if self.close_requested {
            let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            viewport.events.push(egui::ViewportEvent::Close);
        }
        let mut output = self.ctx.run_ui(input, |ui| {
            shortcuts(ui.ctx(), &mut self.state);
            compose(ui, &mut self.state);
            close_guard(ui.ctx(), &mut self.state);
        });
        let mut out = Vec::new();
        for s in std::mem::take(&mut output.shapes) {
            texts(&s.shape, &mut out);
        }
        output.drop_without_applying_deltas();
        out
    }

    pub fn visible(&mut self) -> Vec<(String, egui::Pos2)> {
        self.frame(Vec::new());
        self.frame(Vec::new())
    }

    pub fn shows(&mut self, text: &str) -> bool {
        self.visible().iter().any(|(t, _)| t == text)
    }

    pub fn position(&mut self, text: &str) -> egui::Pos2 {
        let visible = self.visible();
        visible
            .iter()
            .rfind(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("{text:?} not visible in {visible:?}"))
            .1
    }

    pub fn right_of(&mut self, label: &str) -> egui::Pos2 {
        let from = self.position(label);
        self.visible()
            .into_iter()
            .map(|(_, p)| p)
            .filter(|p| (p.y - from.y).abs() < 6.0 && p.x > from.x + 1.0)
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("nothing right of {label:?}"))
    }

    pub fn click(&mut self, text: &str) {
        let pos = self.position(text);
        self.click_at(pos);
    }

    pub fn key(&mut self, key: egui::Key) {
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: self.modifiers,
            }]);
        }
    }

    pub fn type_text(&mut self, text: &str) {
        self.frame(vec![egui::Event::Text(text.into())]);
    }

    pub fn enter(&mut self, label: &str, text: &str) {
        let pos = self.right_of(label);
        self.click_at(pos);
        self.frame(Vec::new());
        self.type_text(text);
        self.key(egui::Key::Enter);
    }

    pub fn drag(&mut self, from: egui::Pos2, by: egui::Vec2) {
        const STEPS: u8 = 8;
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.button(from, true);
        for i in 1..=STEPS {
            let at = from + by * (f32::from(i) / f32::from(STEPS));
            self.frame(vec![egui::Event::PointerMoved(at)]);
        }
        self.button(from + by, false);
        self.frame(Vec::new());
    }

    pub fn button(&mut self, pos: egui::Pos2, pressed: bool) {
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: self.modifiers,
        }]);
    }

    pub fn hold(&mut self, key: egui::Key, frames: usize) {
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: self.modifiers,
            }]);
            for _ in 1..frames {
                if pressed {
                    self.frame(Vec::new());
                }
            }
        }
    }

    pub fn scroll(&mut self, at: egui::Pos2, lines: f32) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, lines),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: self.modifiers,
        }]);
        for _ in 0..60 {
            self.frame(Vec::new());
        }
    }

    pub fn click_at(&mut self, pos: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: self.modifiers,
            }]);
        }
    }
}

pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("quad64-app-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn fork_roms() -> Vec<PathBuf> {
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../_testing"));
    let builds = std::fs::read_dir(root).into_iter().flatten();
    let mut roms: Vec<PathBuf> = builds
        .filter_map(|e| std::fs::read_dir(e.ok()?.path().join("build/us_n64")).ok())
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "z64"))
        .collect();
    roms.sort();
    roms
}
