# egui + eframe + wgpu as the desktop UI framework

The `quad64-app` desktop shell is built with **egui** (immediate-mode UI widgets), **eframe** (the cross-platform app shell that wraps egui), and **wgpu** (eframe's default rendering backend). The 3D viewport in issues 21–23 is implemented as a custom wgpu `RenderPass` injected via egui's `PaintCallback` / `egui_wgpu::Callback` mechanism, sharing the same wgpu device and surface that eframe manages.

**Considered alternatives:**

- *iced* — retained-mode, more complex architecture; no clear advantage for this use case.
- *OpenGL via glutin / winit* — OpenGL is legacy on macOS (deprecated) and would require a separate windowing stack from the rest of the UI. Rejected.
- *Tauri (WebView)* — web-based rendering; adds JavaScript overhead and mismatches the existing C# Win-Forms mental model. Rejected.

**Consequences:** all UI code must be written as egui immediate-mode panels; theming is handled entirely by `egui::Visuals::dark()` / `egui::Visuals::light()` — the C# JSON theme files (`dark.json`, `light.json`) are not migrated.
