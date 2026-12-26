use eframe::egui;

pub struct ControlGroup {
    pub title: &'static str,
    pub rows: &'static [(&'static str, &'static str)],
}

pub const CONTROLS: [ControlGroup; 3] = [
    ControlGroup {
        title: "Camera",
        rows: &[
            (
                "Drag",
                "Fly: look around\nOrbit: turn around the selected object\nIsometric: turn the view\nOther modes: slide the view",
            ),
            (
                "Shift+drag",
                "Fly: move up, down and sideways\nIsometric: slide the view",
            ),
            ("Mouse wheel", "Move in and out"),
            ("W A S D", "Fly: move\nIsometric: slide the view"),
            ("Arrow keys", "Fly: move"),
        ],
    },
    ControlGroup {
        title: "Objects",
        rows: &[
            ("Click", "Select an object"),
            ("Ctrl+click", "Add an object to the selection or remove it"),
            (
                "Drag an arrow or ring",
                "Move or rotate the selected objects",
            ),
            (
                "Up, Down",
                "Previous or next object\nFly: only after a click in the object list",
            ),
        ],
    },
    ControlGroup {
        title: "ROM",
        rows: &[
            ("Ctrl+Z", "Undo the last object or warp edit"),
            ("Ctrl+Shift+Z, Ctrl+Y", "Redo"),
            ("0 to 7", "Switch to this area"),
            ("Ctrl+O", "Load ROM"),
            ("Ctrl+S", "Save ROM"),
        ],
    },
];

pub fn show(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new("Controls")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            egui::Grid::new("controls").striped(true).show(ui, |ui| {
                for group in &CONTROLS {
                    ui.strong(group.title);
                    ui.end_row();
                    for (keys, effect) in group.rows {
                        ui.label(*keys);
                        ui.label(*effect);
                        ui.end_row();
                    }
                }
            });
        });
}
