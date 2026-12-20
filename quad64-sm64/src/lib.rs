pub mod assembly;
pub mod behavior;
pub mod combos;
pub mod levelscript;
pub mod mio0;
pub mod rom;
pub mod segments;
pub mod texture;

pub use levelscript::{
    decode_commands, encode_commands, parse_level_script, parse_level_script_from, parse_level_script_with, CommandKind,
    Condition, LevelScript, LevelScriptCommand, LevelScriptNode, SegmentLoad, WarpNode, LEVEL_IDS,
};
pub use mio0::{decode_header, decode_mio0, decode_segment, encode_mio0, is_fake_mio0, Mio0Header};
pub use rom::{RomDescriptor, RomFormat, RomKind, RomRegion};
pub use behavior::{
    behavior_command_length, behavior_field_offset, decode_behavior_command, parse_behavior_script, BehaviorCommand,
    BehaviorCommandKind, BehaviorScript,
};
pub use combos::{
    behavior_names_file_name, object_combos_file_name, undefined_combo_name, BehaviorNameEntry, BehaviorNames,
    ObjectCombo, ObjectCombos, BEHAVIOR_NAMES_FILE, UNDEFINED_BEHAVIOR,
};
pub use assembly::{find_jals_in_function, JalCall};
pub use segments::{
    find_segment_02, is_fake_mio0_at, seg02_init_function, seg15_location, split_segmented, Segment02Info,
    SegmentBank, SegmentBanks, SEG02_DEFAULT_LOCATION,
};
pub use texture::{
    bits_for_format_byte, decode_texture, encode_ci, encode_texture, format_to_string, TextureFormat,
};

pub fn stub() -> &'static str {
    "quad64-sm64"
}
