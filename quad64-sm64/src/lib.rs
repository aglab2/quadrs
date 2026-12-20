pub mod assembly;
pub mod level;
pub mod levelscript;
pub mod mio0;
pub mod rom;
pub mod segments;
pub mod texture;
pub mod warps;

pub use levelscript::{
    decode_commands, encode_commands, parse_level_script, parse_level_script_from, parse_level_script_visit, parse_level_script_with, CommandKind, CommandVisit,
    Condition, LevelScript, LevelScriptCommand, LevelScriptNode, SegmentLoad, WarpNode, LEVEL_IDS,
};
pub use level::{
    macro_presets, parse_all_levels, parse_level, parse_level_from, special_object_length, special_preset_entry,
    Area, Level, MacroObject, Object3D, ObjectData, ObjectFlags, ObjectSource, PresetMacroEntry, PresetTables,
    SpecialObject, MACRO_PRESET_COUNT, MACRO_PRESET_FIRST_ID,
};
pub use mio0::{decode_header, decode_mio0, decode_segment, encode_mio0, is_fake_mio0, Mio0Header};
pub use rom::{RomDescriptor, RomFormat, RomKind, RomRegion};
pub use assembly::{find_jals_in_function, JalCall};
pub use segments::{
    find_segment_02, is_fake_mio0_at, seg02_init_function, seg15_location, split_segmented, Segment02Info,
    SegmentBank, SegmentBanks, SEG02_DEFAULT_LOCATION,
};
pub use texture::{
    bits_for_format_byte, decode_texture, encode_ci, encode_texture, format_to_string, TextureFormat,
};
pub use warps::{
    parse_level_warps, parse_level_warps_with, warps_from_script, AreaWarps, InstantWarp, PaintingWarp, Warp,
};

pub fn stub() -> &'static str {
    "quad64-sm64"
}
