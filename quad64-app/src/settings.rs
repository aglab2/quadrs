use crate::numbers::NumberFormat;
use crate::selection::{ItemRef, Selection};
use eframe::egui;
use quad64_sm64::ObjectEntry;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

pub const CONFIG_DIR: &str = "quad64";
pub const SETTINGS_FILE: &str = "settings.json";
pub const FOV_RANGE: std::ops::RangeInclusive<f32> = 10.0..=170.0;
pub const NEAR_RANGE: std::ops::RangeInclusive<f32> = 1.0..=1000.0;
pub const FAR_RANGE: std::ops::RangeInclusive<f32> = 10_000.0..=500_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
}

impl ThemeChoice {
    pub const ALL: [Self; 2] = [Self::Dark, Self::Light];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    pub fn egui(self) -> egui::Theme {
        match self {
            Self::Dark => egui::Theme::Dark,
            Self::Light => egui::Theme::Light,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub wireframe: bool,
    pub backface_culling: bool,
    pub lighting: bool,
    pub translucency: bool,
    pub draw_object_models: bool,
    pub draw_water: bool,
    pub draw_mist: bool,
    pub hide_objects_without_acts: bool,
    pub render_collision_map: bool,
    pub field_of_view: f32,
    pub near: f32,
    pub far: f32,
    pub auto_load_rom: bool,
    pub last_rom: Option<PathBuf>,
    pub number_format: NumberFormat,
    pub emulator: Option<PathBuf>,
    pub auto_save_on_launch: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            wireframe: false,
            backface_culling: false,
            lighting: true,
            translucency: true,
            draw_object_models: true,
            draw_water: true,
            draw_mist: true,
            hide_objects_without_acts: false,
            render_collision_map: false,
            field_of_view: 60.0,
            near: 100.0,
            far: 100_000.0,
            auto_load_rom: false,
            last_rom: None,
            number_format: NumberFormat::default(),
            emulator: None,
            auto_save_on_launch: false,
        }
    }
}

fn clamp(value: f32, range: std::ops::RangeInclusive<f32>, default: f32) -> f32 {
    if value.is_finite() {
        value.clamp(*range.start(), *range.end())
    } else {
        default
    }
}

impl Settings {
    pub fn hides(&self, entry: &ObjectEntry, selection: &Selection) -> bool {
        self.hide_objects_without_acts
            && entry.object.never_appears()
            && !selection.contains(ItemRef::Object(entry.id))
    }

    fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.field_of_view = clamp(self.field_of_view, FOV_RANGE, d.field_of_view);
        self.near = clamp(self.near, NEAR_RANGE, d.near);
        self.far = clamp(self.far, FAR_RANGE, d.far);
        self
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(serde_json::from_str::<Self>(&text)?.sanitized()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)
    }
}

pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(CONFIG_DIR))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("quad64-settings-{}-{name}", std::process::id()))
    }

    #[test]
    fn defaults_match_original_globals() {
        let s = Settings::default();
        assert!(s.draw_object_models && s.translucency);
        assert!(s.draw_water && s.draw_mist);
        assert!(!s.wireframe && !s.backface_culling && !s.render_collision_map);
        assert!(!s.hide_objects_without_acts);
        assert!(!s.auto_load_rom && !s.auto_save_on_launch);
        assert_eq!((s.field_of_view, s.near, s.far), (60.0, 100.0, 100_000.0));
        assert_eq!(s.number_format, NumberFormat::Decimal);
    }

    #[test]
    fn round_trips_and_creates_the_directory() {
        let dir = temp("roundtrip");
        let path = dir.join("nested").join(SETTINGS_FILE);
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        let s = Settings {
            theme: ThemeChoice::Light,
            field_of_view: 90.0,
            draw_mist: false,
            number_format: NumberFormat::SignedHex,
            last_rom: Some("/roms/a.z64".into()),
            ..Settings::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn partial_bad_and_out_of_range_files() {
        let path = temp("partial.json");
        std::fs::write(
            &path,
            r#"{"theme":"light","field_of_view":900,"unknown":1}"#,
        )
        .unwrap();
        let s = Settings::load(&path).unwrap();
        assert_eq!(s.theme, ThemeChoice::Light);
        assert_eq!(s.field_of_view, 170.0);
        assert!(s.draw_object_models && s.draw_water && s.draw_mist);
        std::fs::write(&path, "not json").unwrap();
        assert!(Settings::load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
