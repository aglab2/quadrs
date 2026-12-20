//! REGISTRY of real-ROM checks. One file per feature area.
//!
//! To add a check (required for every ticket that extracts data from a ROM, see AGENTS.md
//! and docs/real-rom-testing.md):
//!   1. create `checks/<area>.rs` with `pub fn run(ctx: &mut Ctx)`;
//!   2. add `mod <area>;` and one line to `CHECKS` below.

use crate::ctx::Ctx;

mod identity;
mod mio0;
mod texture;

pub const CHECKS: &[(&str, fn(&mut Ctx))] = &[
    ("identity", identity::run),
    ("mio0", mio0::run),
    ("texture", texture::run),
    // ("levelscript", levelscript::run),   <- ticket 05 adds this
];
