//! REGISTRY of real-ROM checks. One file per feature area.
//!
//! To add a check (required for every ticket that extracts data from a ROM, see AGENTS.md
//! and docs/real-rom-testing.md):
//!   1. create `checks/<area>.rs` with `pub fn run(ctx: &mut Ctx)`;
//!   2. add `mod <area>;` and one line to `CHECKS` below.

use crate::ctx::Ctx;

mod behavior;
mod decomp;
mod decomp_compression;
mod decomp_fast3d;
mod decomp_levels;
mod decomp_scripts;
mod decomp_service;
mod dumps;
mod editing;
mod fast3d;
mod geolayout;
mod identity;
mod levelscript;
mod mio0;
mod mutation;
mod objects;
mod regression;
mod rominfo;
mod segments;
mod service;
mod texture;
mod textures;
mod warps;

type Check = (&'static str, fn(&mut Ctx));

pub const CHECKS: &[Check] = &[
    ("identity", identity::run),
    ("mio0", mio0::run),
    ("levelscript", levelscript::run),
    ("texture", texture::run),
    ("segments", segments::run),
    ("warps", warps::run),
    ("objects", objects::run),
    ("behavior", behavior::run),
    ("geolayout", geolayout::run),
    ("mutation", mutation::run),
    ("fast3d", fast3d::run),
    ("service", service::run),
    ("regression", regression::run),
    ("rominfo", rominfo::run),
    ("editing", editing::run),
    ("textures", textures::run),
    ("dumps", dumps::run),
    ("decomp", decomp::run),
    ("decomp_compression", decomp_compression::run),
    ("decomp_levels", decomp_levels::run),
    ("decomp_scripts", decomp_scripts::run),
    ("decomp_fast3d", decomp_fast3d::run),
    ("decomp_service", decomp_service::run),
];
