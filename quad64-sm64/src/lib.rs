pub mod assembly;
pub mod behavior;
pub mod combos;
pub mod fast3d;
pub mod geolayout;
pub mod level;
pub mod levelscript;
pub mod mio0;
pub mod mutation;
pub mod rom;
pub mod segments;
pub mod service;
pub mod texture;
pub mod warps;

pub use assembly::{find_jals_in_function, JalCall};
pub use behavior::{
    behavior_command_length, behavior_field_offset, decode_behavior_command, parse_behavior_script,
    BehaviorCommand, BehaviorCommandKind, BehaviorScript,
};
pub use combos::{
    behavior_names_file_name, object_combos_file_name, undefined_combo_name, BehaviorNameEntry,
    BehaviorNames, ObjectCombo, ObjectCombos, BEHAVIOR_NAMES_FILE, UNDEFINED_BEHAVIOR,
};
pub use fast3d::{
    build_display_list_model, build_geo_model, parse_display_list, parse_level_models,
    DisplayList, Fast3DCommand, Fast3DCommandKind, Fast3DEnd, Fast3DModel, Fast3DNode,
    Fast3DState, Fog, LevelModel, Mesh, ModelBuilder, ModelDisplayList, ModelSource,
    ModelTexture, TextureReference, TextureWrap, DISPLAY_LIST_MODEL_LAYER,
    MAX_DISPLAY_LIST_COMMANDS, MAX_DISPLAY_LIST_DEPTH,
};
pub use geolayout::{
    geo_command_length, parse_geo_layout, parse_geo_layout_partial, parse_level_geo_layouts,
    GeoCommand, GeoCommandKind, GeoDisplayList, GeoLayout, GeoLayoutNode, GeoSource,
    LevelGeoLayout,
};
pub use level::{
    macro_presets, parse_all_levels, parse_level, parse_level_from, special_object_length,
    special_preset_entry, Area, Level, MacroObject, Object3D, ObjectData, ObjectFlags,
    ObjectSource, PresetMacroEntry, PresetTables, SpecialObject, MACRO_PRESET_COUNT,
    MACRO_PRESET_FIRST_ID,
};
pub use levelscript::{
    decode_commands, encode_commands, parse_level_script, parse_level_script_from,
    parse_level_script_visit, parse_level_script_with, CommandKind, CommandVisit, Condition,
    LevelScript, LevelScriptCommand, LevelScriptNode, SegmentLoad, WarpNode, LEVEL_IDS,
};
pub use mio0::{decode_header, decode_mio0, decode_segment, encode_mio0, is_fake_mio0, Mio0Header};
pub use mutation::{
    decode_macro_rotation, decode_special_rotation, encode_macro_rotation, encode_special_rotation,
    RomBuffer, RomPatch, RomWrite,
};
pub use rom::{RomDescriptor, RomFormat, RomKind, RomRegion};
pub use segments::{
    find_segment_02, is_fake_mio0_at, seg02_init_function, seg15_location, split_segmented,
    Segment02Info, SegmentBank, SegmentBanks, SEG02_DEFAULT_LOCATION,
};
pub use service::{
    open_rom, DumpEntry, DumpOptions, LevelInfo, LevelObject, LevelWarp, LoadedLevel, ObjectEntry,
    ObjectKind, ObjectRef, RomMetadata, RomSession, ScriptDump, ScriptKind, ServiceError,
    ServiceResult, TextureInfo, WarpEntry, WarpKind, WarpRef,
};
pub use texture::{
    bits_for_format_byte, decode_texture, encode_ci, encode_texture, format_to_string,
    TextureFormat,
};
pub use warps::{
    parse_level_warps, parse_level_warps_with, warps_from_script, AreaWarps, InstantWarp,
    PaintingWarp, Warp,
};

pub fn stub() -> &'static str {
    "quad64-sm64"
}
