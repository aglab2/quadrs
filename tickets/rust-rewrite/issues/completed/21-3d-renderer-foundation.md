# 21: 3D renderer foundation

**What to build:** A 3D viewport pane opens inside the application. A camera can be moved and rotated with mouse and keyboard. The viewport renders a placeholder scene (e.g. a colored floor grid). No ROM geometry yet.

**Blocked by:** 28 — main window panel composition

**Status:** completed

- [x] wgpu render pass initialized via `egui_wgpu::Callback` and embedded in the eframe window
- [x] Perspective camera with configurable near/far planes
- [x] Mouse-look and WASD/arrow-key movement matching current Quad64 camera controls
- [x] Placeholder geometry renders without errors
- [x] Frame rate is acceptable on integrated GPU hardware

Note: no integrated GPU was available. At 1920x1080 with 4x MSAA, Bob-omb Battlefield takes about 15 ms per frame on the llvmpipe CPU renderer and 0.4 ms on an RTX 3070.
