#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    let Err(e) = quad64_app::run(std::env::args_os().nth(1).map(Into::into)) else {
        return ExitCode::SUCCESS;
    };
    eprintln!("{e}");
    if has_display() {
        show_error(&format!("The window could not be opened: {e}"));
    }
    ExitCode::FAILURE
}

fn has_display() -> bool {
    !cfg!(target_os = "linux")
        || ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
            .iter()
            .any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()))
}

fn show_error(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(quad64_app::APP_TITLE)
        .set_description(message)
        .show();
}
