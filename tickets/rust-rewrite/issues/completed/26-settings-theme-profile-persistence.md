# 26: Settings persistence + egui-native theme toggle

**What to build:** The application loads user settings from a JSON file on startup and writes them back on change. A dark/light theme toggle switches between `egui::Visuals::dark()` and `egui::Visuals::light()`. No custom JSON theme format is needed — egui's built-in visuals replace the C# `ThemeSelector` and `dark.json`/`light.json` system entirely.

**Blocked by:** 28 — main window panel composition

**Status:** completed

- [x] Settings (e.g. last-opened file, dark/light preference) persisted as a simple JSON file in the OS config directory (via the `dirs` crate)
- [x] Dark/light toggle applies `egui::Visuals::dark()` / `egui::Visuals::light()` to the egui context
- [x] Active theme preference survives an app restart
- [x] A minimal settings panel is accessible from the View or Edit menu
- [x] No C#-style JSON theme file parsing; no custom color palette loading
