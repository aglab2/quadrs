# 21: 3D renderer foundation

**What to build:** A 3D viewport pane opens inside the application. A camera can be moved and rotated with mouse and keyboard. The viewport renders a placeholder scene (e.g. a colored floor grid). No ROM geometry yet.

**Blocked by:** 28 — main window panel composition

**Status:** ready-for-agent

- [ ] wgpu render pass initialized via `egui_wgpu::Callback` and embedded in the eframe window
- [ ] Perspective camera with configurable near/far planes
- [ ] Mouse-look and WASD/arrow-key movement matching current Quad64 camera controls
- [ ] Placeholder geometry renders without errors
- [ ] Frame rate is acceptable on integrated GPU hardware
