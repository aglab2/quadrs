//! REGISTRY of decomp ROM checks. Retail ROM data is checked by tests/golden, see docs/real-rom-testing.md.
//!
//! To add a check:
//!   1. create `checks/<area>.rs` with `pub fn run(ctx: &mut Ctx)`;
//!   2. add `mod <area>;` and one line to `CHECKS` below.

use crate::ctx::Ctx;

mod decomp;
mod decomp_compression;
mod decomp_fast3d;
mod decomp_levels;
mod decomp_scripts;
mod decomp_service;
mod identity;

type Check = (&'static str, fn(&mut Ctx));

pub const CHECKS: &[Check] = &[
    ("identity", identity::run),
    ("decomp", decomp::run),
    ("decomp_compression", decomp_compression::run),
    ("decomp_levels", decomp_levels::run),
    ("decomp_scripts", decomp_scripts::run),
    ("decomp_fast3d", decomp_fast3d::run),
    ("decomp_service", decomp_service::run),
];
