# 17: quad64-app desktop shell + service wiring

**What to build:** A desktop window opens using **eframe** (egui's app shell, wgpu backend), shows a menu bar, and has the `RomService` from `quad64-sm64` injected and ready to call. No ROM is loaded yet, but the application compiles and runs on the target platform without errors.

**Blocked by:** 14 — quad64-sm64 service API seam

**Status:** ready-for-agent

- [ ] `quad64-app` crate builds and launches a native desktop window via `eframe`
- [ ] wgpu backend confirmed active (no fallback to glow/OpenGL)
- [ ] Menu bar with File, Edit, View placeholders
- [ ] `RomService` instantiated at startup and accessible to all UI components
- [ ] Application exits cleanly with no panics
