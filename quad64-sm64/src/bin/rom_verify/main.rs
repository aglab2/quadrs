//! Real-ROM verification. Checks what quad64-sm64 extracts from an actual ROM against ground
//! truth that does NOT come from this crate: publicly known ROM facts, and golden files produced
//! by the ORIGINAL C# Quad64 code (tools/oracle/).
//!
//! Usage: rom_verify [ROM] [GOLDEN_DIR] [--only AREA]...
//!   ROM        defaults to $QUAD64_ROM, else <repo>/baserom.us.z64
//!   GOLDEN_DIR defaults to <crate>/golden
//! Exit: 0 all passed, 1 any failure, 2 setup error.
//! Adding checks: see docs/real-rom-testing.md and checks/mod.rs.

mod checks;
mod ctx;

use ctx::Ctx;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut positional = Vec::new();
    let mut only = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--only" {
            only.extend(args.next());
        } else {
            positional.push(a);
        }
    }
    let rom_path = positional
        .first()
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("QUAD64_ROM").map(PathBuf::from))
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../baserom.us.z64"))
        });
    let golden_dir = positional
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/golden")));

    let rom = match std::fs::read(&rom_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cannot read ROM {}: {e}", rom_path.display());
            return ExitCode::from(2);
        }
    };
    for name in &only {
        if !checks::CHECKS.iter().any(|(n, _)| n == name) {
            eprintln!("unknown check area '{name}'");
            return ExitCode::from(2);
        }
    }

    println!("ROM: {}", rom_path.display());
    let mut ctx = Ctx {
        rom,
        golden_dir,
        passed: 0,
        failed: Vec::new(),
    };
    for (name, run) in checks::CHECKS {
        if only.is_empty() || only.iter().any(|o| o == name) {
            run(&mut ctx);
        }
    }

    println!("\n{} passed, {} failed", ctx.passed, ctx.failed.len());
    if ctx.failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
