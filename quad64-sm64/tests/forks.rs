use quad64_sm64::{
    CommandKind, DecompLayout, Fast3DCommandKind, ForkFormat, GeoCommandKind, GeoSource, LEVEL_IDS,
    LevelFormat, LevelObject, LoadedLevel, Microcode, ObjectKind, RomFormat, RomSession,
    TextureCategory,
};
use std::collections::BTreeSet;
use std::path::PathBuf;

const ENDING: u16 = 0x19;
const UNNAMED_LEVEL_COMMANDS: [u8; 3] = [0x23, 0x29, 0x3C];
const SHARED_LEVEL_COMMANDS: usize = 0x3F;
const COMMANDS_WITHOUT_ADVANCE: [&str; 7] = [
    "call",
    "return",
    "goto",
    "end_loop",
    "break",
    "break_unused",
    "deactivate",
];
const GEO_COMMANDS_WITHOUT_ADVANCE: [&str; 4] = ["branch_and_link", "end", "branch", "return"];
const UNNAMED_GEO_COMMANDS: [u8; 3] = [0x09, 0x0F, 0x1C];

struct Format {
    billboard_length: usize,
    has_compact_transforms: bool,
    stateful_geo_commands: &'static [&'static str],
    has_packed_addresses: bool,
    has_handler_names: bool,
}

struct Fork {
    rom: &'static str,
    format: Format,
    microcode: Microcode,
    has_macro_presets: bool,
    has_special_presets: bool,
    totals: [usize; 3],
    levels_with_matching_collision: &'static [u16],
}

const fn format(has_packed_addresses: bool) -> Format {
    Format {
        billboard_length: 0x08,
        has_compact_transforms: false,
        stateful_geo_commands: &[],
        has_packed_addresses,
        has_handler_names: true,
    }
}

const fn without_handler_names(format: Format) -> Format {
    Format {
        has_handler_names: false,
        ..format
    }
}

fn source_handlers(rom: &str, file: &str, table: &str, prefix: &str) -> Vec<String> {
    let fork = rom.split('/').next().unwrap();
    let path = rom_path(fork).unwrap().join("src/engine").join(file);
    let source = std::fs::read_to_string(path).unwrap();
    let (_, body) = source.split_once(&format!("{table}[]")).unwrap();
    let (body, _) = body.split_once("};").unwrap();
    body.lines()
        .filter_map(|line| {
            line.rsplit_once("*/")
                .map_or(line, |l| l.1)
                .trim()
                .strip_prefix(prefix)
        })
        .map(|name| name.split(',').next().unwrap().to_string())
        .collect()
}

fn check_format(fork: &Fork, format: &ForkFormat) {
    let want = &fork.format;
    assert_eq!(format.geo.command_length(&[0x14, 0]), want.billboard_length);
    let transform_length = if want.has_compact_transforms {
        0x0C
    } else {
        0x14
    };
    assert_eq!(format.geo.command_length(&[0x10, 0x91]), transform_length);
    let geo = source_handlers(
        fork.rom,
        "geo_layout.c",
        "GeoLayoutJumpTable",
        "geo_layout_cmd_",
    );
    assert!(format.geo.commands.iter().map(|c| &c.name).eq(&geo));
    let address_length = if want.has_packed_addresses { 4 } else { 8 };
    for name in ["call_native", "spawn_water_droplet"] {
        let commands = &format.behavior.commands;
        let opcode = commands.iter().position(|c| c.name == name).unwrap();
        let length = format.behavior.command_length(opcode as u8);
        assert_eq!(length, address_length, "{}: {name}", fork.rom);
    }
    let behaviors = source_handlers(
        fork.rom,
        "behavior_script.c",
        "BehaviorCmdTable",
        "bhv_cmd_",
    );
    assert!(
        format
            .behavior
            .commands
            .iter()
            .map(|c| &c.name)
            .eq(&behaviors)
    );
    let level = source_handlers(
        fork.rom,
        "level_script.c",
        "LevelScriptJumpTable",
        "level_cmd_",
    );
    if want.has_handler_names {
        assert!(format.level.commands.iter().map(|c| &c.name).eq(&level));
    } else {
        assert_eq!(format.level, LevelFormat::hackersm64());
        let shared = SHARED_LEVEL_COMMANDS;
        assert!(
            format.level.commands[..shared]
                .iter()
                .map(|c| &c.name)
                .eq(&level[..shared])
        );
    }
}

fn without_static_names(rom: &[u8]) -> Vec<u8> {
    let mut rom = rom.to_vec();
    for prefix in [&b"bhv_cmd_"[..], b"level_cmd_", b"geo_layout_cmd_"] {
        let found: Vec<usize> = rom
            .windows(prefix.len())
            .enumerate()
            .filter_map(|(at, w)| (w == prefix).then_some(at))
            .collect();
        for at in found {
            rom[at] = b'_';
        }
    }
    rom
}

fn check_lengths(fork: &Fork, rom: &[u8], format: &ForkFormat) {
    let ForkFormat { geo, behavior, .. } = format;
    for command in &geo.commands {
        assert!(command.parser.is_some(), "{}: {}", fork.rom, command.name);
    }
    let unread: Vec<&str> = geo
        .commands
        .iter()
        .filter_map(|c| c.lengths.is_empty().then_some(c.name.as_str()))
        .collect();
    let stateful = fork.format.stateful_geo_commands;
    assert_eq!(
        unread,
        [&GEO_COMMANDS_WITHOUT_ADVANCE, stateful].concat(),
        "{}",
        fork.rom
    );

    for command in &behavior.commands {
        assert!(command.parser.is_some(), "{}: {}", fork.rom, command.name);
    }
    let unread: Vec<&str> = behavior
        .commands
        .iter()
        .filter_map(|c| c.length.is_none().then_some(c.name.as_str()))
        .collect();
    assert_eq!(unread, COMMANDS_WITHOUT_ADVANCE, "{}", fork.rom);

    let nameless = DecompLayout::detect(&without_static_names(rom))
        .unwrap()
        .unwrap()
        .format;
    assert_eq!(nameless.level, LevelFormat::hackersm64());
    assert_eq!(&nameless.geo, geo);
    let guessed = nameless.behavior;
    let mut unnamed = Vec::new();
    for (opcode, (guess, command)) in
        std::iter::zip(&guessed.commands, &behavior.commands).enumerate()
    {
        let (guess, name) = (guess.name.as_str(), command.name.as_str());
        assert_eq!(
            guessed.command_length(opcode as u8),
            behavior.command_length(opcode as u8),
            "{}: {name}",
            fork.rom
        );
        if guess.is_empty() {
            unnamed.push(name);
        } else if name.starts_with("nop_") {
            assert!(guess.starts_with("nop_"));
        } else {
            assert_eq!(guess, name, "{}: {opcode:02X}", fork.rom);
        }
    }
    assert!(unnamed.iter().all(|name| *name == "randomize_object"));
}

fn rom_path(rom: &str) -> Option<PathBuf> {
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../_testing")).join(rom);
    if !path.exists() {
        eprintln!("skipping: no {}", path.display());
        return None;
    }
    Some(path)
}

fn bounds(points: impl Iterator<Item = [f32; 3]>) -> [[i32; 3]; 2] {
    points.fold([[i32::MAX; 3], [i32::MIN; 3]], |[lo, hi], p| {
        let p = p.map(|c| c.round() as i32);
        [
            [0, 1, 2].map(|i| lo[i].min(p[i])),
            [0, 1, 2].map(|i| hi[i].max(p[i])),
        ]
    })
}

fn has_matching_collision(level: &LoadedLevel) -> bool {
    level.level.areas.iter().all(|area| {
        let visual = &level.model(GeoSource::Area(area.area_id)).unwrap().model;
        let positions = visual
            .meshes
            .iter()
            .flat_map(|m| m.positions.iter().copied());
        let collision = area.collision.vertices.iter().map(|v| v.map(f32::from));
        bounds(positions) == bounds(collision)
    })
}

fn check_scripts(level: &LoadedLevel, name: &str) {
    for node in level.level.script.flatten() {
        if let CommandKind::Unknown { opcode, .. } = node.command.kind {
            assert!(
                UNNAMED_LEVEL_COMMANDS.contains(&opcode),
                "{name}: level command {opcode:02X}"
            );
        }
    }
    for model in &level.models {
        let source = model.source;
        assert_eq!(model.error, None, "{name}: {source:?}");
        for node in model.geo_layout.iter().flat_map(|g| g.flatten()) {
            assert!(
                !matches!(node.command.kind, GeoCommandKind::Unknown { .. })
                    || UNNAMED_GEO_COMMANDS.contains(&node.command.opcode()),
                "{name}: {source:?} geo command {:02X?}",
                node.command.raw()
            );
        }
        for list in &model.display_lists {
            let list = &list.display_list;
            assert!(list.stops().is_empty(), "{name}: {source:?}");
            assert!(
                list.flatten()
                    .iter()
                    .all(|n| !matches!(n.command.kind, Fast3DCommandKind::Unknown { .. })),
                "{name}: {source:?}"
            );
        }
    }
}

fn check_edits_survive_a_save(session: &mut RomSession, level: u16, rom: &str) {
    session.load_level(level).unwrap();
    let entry = session
        .list_objects(1)
        .unwrap()
        .into_iter()
        .find(|e| e.id.kind == ObjectKind::Regular && !e.object.is_read_only())
        .unwrap();
    let mut edited = entry.object;
    edited.data_mut().position = [100, -200, 300];
    session.edit_object(entry.id, edited).unwrap();
    let name = rom.split('/').next().unwrap();
    let path = std::env::temp_dir().join(format!("quad64-{name}-{}.z64", std::process::id()));
    session.save_as(&path, RomFormat::Z64).unwrap();
    let mut reopened = RomSession::open(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let loaded: &LoadedLevel = reopened.load_level(level).unwrap();
    check_scripts(loaded, rom);
    let saved: LevelObject = reopened.object(entry.id).unwrap();
    assert_eq!(saved, edited, "{rom}");
}

fn check(fork: &Fork) {
    let Some(path) = rom_path(fork.rom) else {
        return;
    };
    let rom = std::fs::read(&path).unwrap();
    let layout = DecompLayout::detect(&rom).unwrap().unwrap();
    check_format(fork, &layout.format);
    check_lengths(fork, &rom, &layout.format);
    assert_eq!(layout.microcode, fork.microcode);
    assert_eq!(layout.presets.macro_count > 0, fork.has_macro_presets);
    assert_eq!(
        layout.presets.special_table.is_some(),
        fork.has_special_presets
    );

    let mut session = RomSession::open(&path).unwrap();
    let mut totals = [0; 3];
    let mut behaviors = BTreeSet::new();
    let mut matching = Vec::new();
    for (name, id) in LEVEL_IDS {
        let level = session
            .load_level(id)
            .unwrap_or_else(|e| panic!("{name} ({id:02X}): {e}"));
        check_scripts(level, name);
        if id != ENDING {
            assert!(!level.level.areas.is_empty(), "{name}");
            if has_matching_collision(level) {
                matching.push(id);
            }
        }
        let areas = level.area_ids();
        let objects = level.level.areas.iter().flat_map(|a| &a.objects);
        let used: BTreeSet<u32> = objects.map(|o| o.data.behavior).collect();
        totals[0] += areas.len();
        for area in areas {
            totals[1] += session.list_warps(area).unwrap().len();
            totals[2] += session
                .list_objects(area)
                .unwrap()
                .iter()
                .filter(|o| o.id.kind == ObjectKind::Regular)
                .count();
        }
        for behavior in used {
            if behaviors.insert(behavior) {
                let dump = session
                    .dump_behavior(behavior)
                    .unwrap_or_else(|e| panic!("{name}: behavior {behavior:08X}: {e}"));
                assert!(!dump.entries.is_empty());
            }
        }
        let textures = session.textures(TextureCategory::All).unwrap();
        assert!(!textures.is_empty() || id == ENDING, "{name}");
    }
    assert_eq!(totals, fork.totals, "areas, warps, objects");
    assert_eq!(matching, fork.levels_with_matching_collision);
    check_edits_survive_a_save(&mut session, LEVEL_IDS[0].1, fork.rom);
}

macro_rules! forks {
    ($($name:ident: $fork:expr;)*) => {
        $(#[test]
        fn $name() {
            check(&$fork);
        })*
    };
}

forks! {
    ldd_parses: Fork {
        rom: "LDD/build/us_n64/sm64.z64",
        format: without_handler_names(format(false)),
        microcode: Microcode::F3dex3,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [42, 225, 1237],
        levels_with_matching_collision: &[0x09, 0x05, 0x04, 0x07, 0x0B, 0x06, 0x1A, 0x15],
    };
    green_stars_parses: Fork {
        rom: "GreenStars/build/us_n64/sm64.z64",
        format: format(false),
        microcode: Microcode::F3dex2,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [31, 692, 1688],
        levels_with_matching_collision: &[0x09, 0x04, 0x16, 0x08, 0x0A, 0x0D, 0x06, 0x1A, 0x13, 0x15, 0x1C, 0x12],
    };
    pj74_parses: Fork {
        rom: "PJ74/build/us_n64/sm64.z64",
        format: without_handler_names(format(false)),
        microcode: Microcode::F3dex2,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [58, 337, 1232],
        levels_with_matching_collision: &[0x04, 0x0B, 0x1B],
    };
    hackersm64_parses: Fork {
        rom: "HackerSM64/build/us_n64/sm64.z64",
        format: Format {
            billboard_length: 0x10,
            has_compact_transforms: true,
            stateful_geo_commands: &[],
            has_packed_addresses: true,
            has_handler_names: true,
        },
        microcode: Microcode::F3dex2,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [46, 310, 871],
        levels_with_matching_collision: &[0x09, 0x04, 0x0B, 0x12],
    };
    golf_course_parses: Fork {
        rom: "GolfCourse/build/us_n64/sm64.z64",
        format: Format {
            has_compact_transforms: true,
            ..format(true)
        },
        microcode: Microcode::F3dex2,
        has_macro_presets: false,
        has_special_presets: true,
        totals: [46, 304, 875],
        levels_with_matching_collision: &[0x04, 0x0B, 0x12],
    };
    sm74_parses: Fork {
        rom: "SM74/build/us_n64/sm64.z64",
        format: format(true),
        microcode: Microcode::F3dex3,
        has_macro_presets: false,
        has_special_presets: false,
        totals: [31, 706, 1665],
        levels_with_matching_collision: &[],
    };
    star_road_parses: Fork {
        rom: "StarRoadN64/build/us_n64/sm64.z64",
        format: format(true),
        microcode: Microcode::F3dex3,
        has_macro_presets: false,
        has_special_presets: false,
        totals: [31, 499, 2500],
        levels_with_matching_collision: &[0x24, 0x21],
    };
    ma2_parses: Fork {
        rom: "MA2/build/us_n64/ma2.z64",
        format: Format {
            stateful_geo_commands: &["node_camera"],
            ..format(true)
        },
        microcode: Microcode::F3dex3,
        has_macro_presets: false,
        has_special_presets: false,
        totals: [98, 363, 5412],
        levels_with_matching_collision: &[0x09],
    };
}
