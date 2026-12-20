pub mod levelscript;
pub mod mio0;
pub mod rom;

pub use levelscript::{
    decode_commands, encode_commands, parse_level_script, parse_level_script_from, seg15_location, CommandKind,
    Condition, LevelScript, LevelScriptCommand, LevelScriptNode, SegmentLoad, WarpNode, LEVEL_IDS,
};
pub use mio0::{decode_header, decode_mio0, decode_segment, encode_mio0, is_fake_mio0, Mio0Header};
pub use rom::{RomDescriptor, RomFormat, RomKind, RomRegion};

pub fn stub() -> &'static str {
    "quad64-sm64"
}
