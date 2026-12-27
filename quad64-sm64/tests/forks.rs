use quad64_sm64::symbols::SymbolMap;
use quad64_sm64::{
    AlphaMode, BehaviorNames, CoinFinder, CombinerInput, CombinerTerms, CommandKind, DecompLayout,
    Fast3DCommandKind, ForkFormat, GeoCommandKind, GeoSource, LayerModes, LevelFormat, LevelInfo,
    LevelObject, LoadedLevel, Mesh, Microcode, MusicLayout, ObjectCategory, ObjectData, ObjectKind,
    Pose, RomFormat, RomSession, TextureCategory, TextureFilter, TextureFormat, TextureWrap,
    decode_texture, parse_geo_layout,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

const BOB: u16 = 0x09;
const ENDING: u16 = 0x19;
const UNNAMED_LEVEL_COMMANDS: [u8; 4] = [0x23, 0x29, 0x38, 0x3C];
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
    can_lose_names: bool,
}

struct Fork {
    source: &'static str,
    rom: &'static str,
    format: Format,
    microcode: Microcode,
    has_macro_presets: bool,
    has_special_presets: bool,
    totals: [usize; 3],
    behavior_names: [usize; 4],
    behavior_names_without_symbols: [usize; 4],
    placed_behaviors_without_names: usize,
    objects_without_category: [usize; 2],
    floors: [usize; 3],
    coins: [u32; 2],
    levels_with_matching_collision: &'static [u16],
}

const fn format(has_packed_addresses: bool) -> Format {
    Format {
        billboard_length: 0x08,
        has_compact_transforms: false,
        stateful_geo_commands: &[],
        has_packed_addresses,
        has_handler_names: true,
        can_lose_names: true,
    }
}

/// Every fork has its own `set_music`, so what it reads comes from its source.
fn source_music(fork: &Fork) -> MusicLayout {
    let path = rom_path(fork.source).unwrap();
    let source = std::fs::read_to_string(path.join("src/engine/level_script.c")).unwrap();
    let (_, sequence) = source.split_once("].musicParam2 = CMD_GET(s16, ").unwrap();
    match sequence.split_once(')').unwrap().0 {
        "4" => MusicLayout::Sequence,
        "6" => MusicLayout::ReverbAndSequence,
        other => panic!("{}: {other}", fork.source),
    }
}

const fn without_handler_names(format: Format) -> Format {
    Format {
        has_handler_names: false,
        ..format
    }
}

fn source_handlers(fork: &str, file: &str, table: &str, prefix: &str) -> Vec<String> {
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
        fork.source,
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
        fork.source,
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
    assert_eq!(
        format.five_acts_are_all,
        five_acts_are_all(fork),
        "{}",
        fork.rom
    );
    let level = source_handlers(
        fork.source,
        "level_script.c",
        "LevelScriptJumpTable",
        "level_cmd_",
    );
    if want.has_handler_names {
        assert!(format.level.commands.iter().map(|c| &c.name).eq(&level));
        let names = level.iter().map(String::as_str);
        let expected = LevelFormat::from_handlers(names, Some(source_music(fork)));
        assert_eq!(format.level, expected, "{}", fork.rom);
    } else {
        assert_eq!(
            format.level,
            LevelFormat::hackersm64(Some(source_music(fork)))
        );
        let shared = SHARED_LEVEL_COMMANDS.min(level.len());
        let is_numbered = |name: &str| u8::from_str_radix(name, 16).is_ok();
        for (command, name) in std::iter::zip(&format.level.commands[..shared], &level[..shared]) {
            assert!(command.name == *name || is_numbered(name), "{name}");
        }
    }
}

/// smmm moved the super slippery type to 0x3A, which its ROM does not tell.
fn check_floor_rules(fork: &Fork) {
    let source = rom_path(fork.source).unwrap();
    let read = |file: &str| std::fs::read_to_string(source.join(file)).unwrap();
    let surfaces = read("include/surface_terrains.h");
    let line = |name: &str| surfaces.lines().find(|l| l.contains(name)).unwrap();
    let is_moved = fork.source == "smmm";
    let kind = if is_moved { "0x003A" } else { "0x0007" };
    assert!(line("SURFACE_SUPER_SLIPPERY").contains(kind));
    assert!(line("SURFACE_NOT_SLIPPERY").contains("0x0015"));
    if !is_moved {
        assert!(read("include/config/config_movement.h").contains("#define JUMP_KICK_FIX"));
    }
}

fn five_acts_are_all(fork: &Fork) -> bool {
    let path = rom_path(fork.source).unwrap();
    let source = std::fs::read_to_string(path.join("src/engine/level_script.c")).unwrap();
    let (_, place) = source.split_once("level_cmd_place_object(void) {").unwrap();
    let (place, _) = place.split_once("\n}").unwrap();
    place.contains("== 0x1F") || place.contains("== 31")
}

fn without_symbols(rom: &[u8]) -> Vec<u8> {
    let mut rom = rom.to_vec();
    let name = b"load_object_collision_model";
    if let Some(at) = rom.windows(name.len()).position(|w| w == name) {
        rom[at] = 0;
    }
    assert_eq!(SymbolMap::find(&rom), None);
    rom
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

    if !fork.format.can_lose_names {
        return;
    }
    let nameless = DecompLayout::detect(&without_static_names(rom))
        .unwrap()
        .unwrap()
        .format;
    assert_eq!(
        nameless.level,
        LevelFormat::hackersm64(Some(source_music(fork)))
    );
    assert_eq!(nameless.five_acts_are_all, format.five_acts_are_all);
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
        for list in model.display_lists.iter() {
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

fn linked_behaviors(rom: &str) -> BTreeMap<u32, String> {
    let map = rom_path(rom).unwrap().with_file_name("sm64.us.map");
    if !map.exists() {
        return BTreeMap::new();
    }
    let is_behavior = |name: &str| {
        name.strip_prefix("bhv").is_some_and(|rest| {
            rest.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
    };
    std::fs::read_to_string(map)
        .unwrap()
        .lines()
        .filter_map(|line| {
            let (address, name) = line.trim().split_once(char::is_whitespace)?;
            let address = u64::from_str_radix(address.strip_prefix("0x")?, 16).ok()?;
            is_behavior(name.trim()).then(|| (address as u32, name.trim().to_string()))
        })
        .collect()
}

fn score_behavior_names(fork: &Fork, names: &BehaviorNames) -> [usize; 4] {
    let mut score = [0; 4];
    for (address, linked) in linked_behaviors(fork.rom) {
        let entry = names.get(address);
        let outcome = match entry {
            Some(entry) if entry.name == linked => 0,
            Some(entry) if entry.is_guess() => 1,
            Some(_) => 2,
            None => 3,
        };
        if outcome == 1 {
            println!("{address:08X} {linked}: {}", entry.unwrap().name);
        }
        score[outcome] += 1;
    }
    score
}

fn source_lines(fork: &str, file: &str, macros: &[&str]) -> Vec<(usize, Vec<String>)> {
    let source = std::fs::read_to_string(rom_path(fork).unwrap().join(file)).unwrap();
    source
        .lines()
        .filter_map(|line| {
            let (name, arguments) = line.trim().split_once('(')?;
            let kind = macros.iter().position(|m| *m == name.trim())?;
            let arguments = arguments.split(',').map(|a| a.trim().to_owned());
            Some((kind, arguments.collect()))
        })
        .collect()
}

fn source_course_names(fork: &str) -> Vec<String> {
    let source = rom_path(fork).unwrap().join("text/us/courses.h");
    let source = std::fs::read_to_string(source).unwrap();
    let names = source.lines().filter_map(|line| {
        let line = line.trim();
        let is_name = line.starts_with("COURSE_ACTS(") || line.starts_with("SECRET_STAR(");
        let (_, name) = line.split_once('"').filter(|_| is_name)?;
        Some(name.split_once('"')?.0.trim().to_owned())
    });
    names.collect()
}

fn source_levels(fork: &str) -> Vec<LevelInfo> {
    let macros = ["DEFINE_COURSE", "DEFINE_BONUS_COURSE"];
    let courses = source_lines(fork, "levels/course_defines.h", &macros);
    let course = |name: &str| {
        let is_course = |(_, a): &(usize, Vec<String>)| a[0].trim_end_matches(')') == name;
        courses.iter().position(is_course).unwrap() as u8
    };
    let names = source_course_names(fork);
    let macros = ["DEFINE_LEVEL", "STUB_LEVEL"];
    let levels = source_lines(fork, "levels/level_defines.h", &macros);
    let mut levels: Vec<LevelInfo> = levels
        .iter()
        .enumerate()
        .filter(|(_, (kind, _))| *kind == 0)
        .map(|(i, (_, arguments))| {
            let course = course(&arguments[2]);
            let name = (course as usize).checked_sub(1).and_then(|c| names.get(c));
            LevelInfo {
                level_id: i as u16 + 1,
                course: Some(course),
                name: name.filter(|n| !n.is_empty()).cloned(),
                bowser_part: None,
            }
        })
        .collect();
    levels.sort_by_key(|l| (l.course == Some(0), l.course, l.level_id));
    levels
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

    check_floor_rules(fork);

    let mut session = RomSession::open(&path).unwrap();
    assert_eq!(
        score_behavior_names(fork, session.behavior_names()),
        fork.behavior_names,
        "{}: right, wrong, described and unnamed behaviors",
        fork.rom
    );
    let nameless = RomSession::from_bytes(without_symbols(session.data())).unwrap();
    assert_eq!(
        score_behavior_names(fork, nameless.behavior_names()),
        fork.behavior_names_without_symbols,
        "{}: names without symbols",
        fork.rom
    );
    let levels = session.list_levels().to_vec();
    let capitals = |mut levels: Vec<LevelInfo>| {
        for level in &mut levels {
            level.name = level.name.as_ref().map(|name| name.to_uppercase());
            level.bowser_part = None;
        }
        levels
    };
    let want = capitals(source_levels(fork.source));
    assert_eq!(capitals(levels.clone()), want, "{}", fork.rom);
    let mut categories = [0; 2];
    let mut floors = [0; 3];
    let mut coins = [0; 2];
    let mut totals = [0; 3];
    let mut behaviors = BTreeSet::new();
    let mut matching = BTreeSet::new();
    for info in &levels {
        let (name, id) = (&info.label(), info.level_id);
        let level = session
            .load_level(id)
            .unwrap_or_else(|e| panic!("{name} ({id:02X}): {e}"));
        check_scripts(level, name);
        if id != ENDING {
            assert!(!level.level.areas.is_empty(), "{name}");
            if has_matching_collision(level) {
                matching.insert(id);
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
        let total = session.coin_report().unwrap().total(None, 1);
        coins[0] += total.value;
        coins[1] += total.not_counted as u32;
        for area in session.level().unwrap().area_ids() {
            for floor in session.wall_scene(area, Some(1)).unwrap().floors() {
                floors[floor.steepness as usize] += 1;
            }
            for entry in session.list_objects(area).unwrap() {
                let category = session.object_category(entry.object.data().behavior);
                categories[0] += usize::from(category == ObjectCategory::Other);
                categories[1] += 1;
            }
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
    assert_eq!(
        categories, fork.objects_without_category,
        "{}: categories",
        fork.rom
    );
    assert_eq!(
        floors, fork.floors,
        "{}: floors to stand, make steep jumps and slide on",
        fork.rom
    );
    assert_eq!(
        coins, fork.coins,
        "{}: coins in act 1, objects not counted",
        fork.rom
    );
    let names = session.behavior_names();
    let unnamed = behaviors.iter().filter(|b| names.get(**b).is_none());
    assert_eq!(
        unnamed.count(),
        fork.placed_behaviors_without_names,
        "{}",
        fork.rom
    );
    let want = fork.levels_with_matching_collision.iter().copied();
    assert_eq!(matching, want.collect(), "{}", fork.rom);
    check_edits_survive_a_save(&mut session, BOB, fork.rom);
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
        source: "LDD",
        rom: "LDD/build/us_n64/sm64.z64",
        format: without_handler_names(format(false)),
        microcode: Microcode::F3dex3,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [42, 225, 1237],
        behavior_names: [516, 1, 3, 1],
        behavior_names_without_symbols: [497, 1, 0, 23],
        placed_behaviors_without_names: 1,
        objects_without_category: [109, 2087],
        floors: [13041, 734, 6687],
        coins: [1707, 95],
        levels_with_matching_collision: &[0x09, 0x05, 0x04, 0x07, 0x0B, 0x06, 0x1A, 0x15],
    };
    green_stars_parses: Fork {
        source: "GreenStars",
        rom: "GreenStars/build/us_n64/sm64.z64",
        format: format(false),
        microcode: Microcode::F3dex2,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [31, 692, 1688],
        behavior_names: [520, 1, 0, 0],
        behavior_names_without_symbols: [517, 0, 0, 4],
        placed_behaviors_without_names: 0,
        objects_without_category: [16, 1747],
        floors: [21341, 1213, 7660],
        coins: [2553, 14],
        levels_with_matching_collision: &[0x09, 0x04, 0x16, 0x08, 0x0A, 0x0D, 0x06, 0x1A, 0x13, 0x15, 0x1C, 0x12],
    };
    pj74_parses: Fork {
        source: "PJ74",
        rom: "PJ74/build/us_n64/sm64.z64",
        format: without_handler_names(format(false)),
        microcode: Microcode::F3dex2,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [81, 437, 2195],
        behavior_names: [595, 34, 16, 3],
        behavior_names_without_symbols: [490, 0, 0, 158],
        placed_behaviors_without_names: 1,
        objects_without_category: [567, 3534],
        floors: [31750, 1047, 12899],
        coins: [4646, 552],
        levels_with_matching_collision: &[0x04, 0x0B, 0x1B, 0x27, 0x29, 0x2A, 0x2B, 0x2C, 0x2E],
    };
    hackersm64_parses: Fork {
        source: "HackerSM64",
        rom: "HackerSM64/build/us_n64/sm64.z64",
        format: Format {
            billboard_length: 0x10,
            has_compact_transforms: true,
            stateful_geo_commands: &[],
            has_packed_addresses: true,
            has_handler_names: true,
            can_lose_names: true,
        },
        microcode: Microcode::F3dex2,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [46, 310, 871],
        behavior_names: [521, 0, 0, 0],
        behavior_names_without_symbols: [521, 0, 0, 0],
        placed_behaviors_without_names: 0,
        objects_without_category: [24, 2735],
        floors: [12257, 483, 5164],
        coins: [2644, 0],
        levels_with_matching_collision: &[0x09, 0x04, 0x0B, 0x12],
    };
    golf_course_parses: Fork {
        source: "GolfCourse",
        rom: "GolfCourse/build/us_n64/sm64.z64",
        format: Format {
            has_compact_transforms: true,
            ..format(true)
        },
        microcode: Microcode::F3dex2,
        has_macro_presets: false,
        has_special_presets: true,
        totals: [46, 304, 875],
        behavior_names: [523, 2, 0, 0],
        behavior_names_without_symbols: [520, 0, 0, 5],
        placed_behaviors_without_names: 0,
        objects_without_category: [45, 1194],
        floors: [12172, 570, 6073],
        coins: [181, 21],
        levels_with_matching_collision: &[0x04, 0x0B, 0x12],
    };
    sm74_parses: Fork {
        source: "SM74",
        rom: "SM74/build/us_n64/sm64.z64",
        format: format(true),
        microcode: Microcode::F3dex3,
        has_macro_presets: false,
        has_special_presets: false,
        totals: [31, 706, 1665],
        behavior_names: [265, 5, 1, 0],
        behavior_names_without_symbols: [261, 8, 0, 2],
        placed_behaviors_without_names: 0,
        objects_without_category: [31, 1665],
        floors: [19185, 969, 4510],
        coins: [2749, 25],
        levels_with_matching_collision: &[],
    };
    star_road_parses: Fork {
        source: "StarRoadN64",
        rom: "StarRoadN64/build/us_n64/sm64.z64",
        format: format(true),
        microcode: Microcode::F3dex3,
        has_macro_presets: false,
        has_special_presets: false,
        totals: [32, 501, 2506],
        behavior_names: [307, 22, 57, 7],
        behavior_names_without_symbols: [0, 0, 0, 393],
        placed_behaviors_without_names: 7,
        objects_without_category: [546, 2506],
        floors: [24487, 1095, 10864],
        coins: [2741, 497],
        levels_with_matching_collision: &[0x24, 0x21],
    };
    ma2_parses: Fork {
        source: "MA2",
        rom: "MA2/build/us_n64/ma2.z64",
        format: Format {
            stateful_geo_commands: &["node_camera"],
            can_lose_names: false,
            ..format(true)
        },
        microcode: Microcode::F3dex3,
        has_macro_presets: false,
        has_special_presets: false,
        totals: [134, 866, 6479],
        behavior_names: [407, 0, 0, 0],
        behavior_names_without_symbols: [221, 16, 0, 170],
        placed_behaviors_without_names: 2,
        objects_without_category: [1769, 6479],
        floors: [75592, 1267, 28780],
        coins: [12710, 1769],
        levels_with_matching_collision: &[0x09, 0x25, 0x28, 0x33],
    };
    monstrous_manor_parses: Fork {
        source: "smmm",
        rom: "mm.z64",
        format: Format {
            has_compact_transforms: true,
            ..without_handler_names(format(false))
        },
        microcode: Microcode::F3dex2,
        has_macro_presets: true,
        has_special_presets: true,
        totals: [42, 392, 2508],
        behavior_names: [0, 0, 0, 0],
        behavior_names_without_symbols: [0, 0, 0, 0],
        placed_behaviors_without_names: 353,
        objects_without_category: [2515, 3003],
        floors: [28774, 581, 5710],
        coins: [490, 2505],
        levels_with_matching_collision: &[0x09, 0x12],
    };
}

#[test]
fn combiners_that_fade_into_a_color_or_a_second_texture_are_read() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../_testing/EFTJDE.z64");
    if !std::path::Path::new(path).exists() {
        eprintln!("skipping: no {path}");
        return;
    }
    const SKY: [u8; 4] = [0x86, 0xC1, 0xCB, 0xFF];
    let mut session = RomSession::open(path).unwrap();
    session.load_level(0x09).unwrap();
    let level = session.level().unwrap();
    let meshes = |area| &level.area_model(area).unwrap().model.meshes;
    let with_first_cycle = |area, color: CombinerTerms| {
        meshes(area)
            .iter()
            .filter(|m| {
                m.combined
                    .is_some_and(|c| c.combiner.cycles[0].color == color)
            })
            .collect::<Vec<_>>()
    };
    use CombinerInput as I;

    let floor = with_first_cycle(1, [I::Zero, I::Zero, I::Zero, I::Environment]);
    assert_eq!(floor.len(), 1);
    assert_eq!(floor[0].combined.unwrap().environment, SKY);

    let cliffs = with_first_cycle(
        1,
        [I::Texel0, I::Environment, I::ShadeAlpha, I::Environment],
    );
    assert_eq!(cliffs.len(), 4);
    for cliff in cliffs {
        let material = cliff.combined.unwrap();
        assert_eq!(material.environment, SKY);
        assert_eq!(material.alpha, AlphaMode::Opaque);
        let has_alpha = |alpha: f32| cliff.colors.iter().any(|c| c[3] == alpha);
        assert!(has_alpha(0.0) && has_alpha(1.0));
    }

    let blended = with_first_cycle(2, [I::Texel0, I::Texel1, I::ShadeAlpha, I::Texel1]);
    assert_eq!(blended.len(), 1);
    assert_eq!(blended[0].texture.address, 0x0701_A1C0);
    let second = blended[0].second_texture.as_ref().unwrap();
    assert_eq!(second.texture.address, 0x0701_99B8);
}

#[test]
fn legacy_levels_that_forget_the_second_cycle_are_textured() {
    let Some(path) = rom_path("li.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    session.load_level(0x04).unwrap();
    let textured = |session: &RomSession, source| {
        let model = session.level().unwrap().model(source).unwrap();
        let count = |is_textured: bool| -> usize {
            let meshes = model.model.meshes.iter();
            meshes
                .filter(|m| (m.texture.address != 0) == is_textured)
                .map(|m| m.indices.len() / 3)
                .sum()
        };
        [count(true), count(false)]
    };
    assert_eq!(textured(&session, GeoSource::Area(1)), [12080, 145]);
    session.load_level(0x0B).unwrap();
    assert_eq!(textured(&session, GeoSource::Model(24)), [432, 978]);
}

#[test]
fn areas_without_collision_open() {
    let Some(path) = rom_path("ma-opt.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    for level in [0x12, 0x1C] {
        let areas = &session.load_level(level).unwrap().level.areas;
        let has_collision: Vec<_> = areas
            .iter()
            .map(|a| (a.area_id, !a.collision.vertices.is_empty()))
            .collect();
        assert_eq!(has_collision, [(1, true), (0, false)]);
    }
}

#[test]
fn lists_choose_how_textures_are_filtered() {
    for (rom, level, has_points) in [("EFTJDE.z64", 0x09, false), ("mm.z64", 0x04, true)] {
        let Some(path) = rom_path(rom) else { continue };
        let mut session = RomSession::open(path).unwrap();
        session.load_level(level).unwrap();
        let model = &session.level().unwrap().area_model(1).unwrap().model;
        let has = |filter| model.textures().any(|t| t.filter == filter);
        assert!(has(TextureFilter::Linear), "{rom}");
        assert_eq!(has(TextureFilter::Point), has_points, "{rom}");
    }
}

#[test]
fn solid_colors_repeat_although_their_masks_are_too_large() {
    let Some(path) = rom_path("ma-opt.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    let levels: Vec<_> = session.list_levels().iter().map(|l| l.level_id).collect();
    let mut colors = BTreeSet::new();
    for level in levels {
        let models = &session.load_level(level).unwrap().models;
        for texture in models.iter().flat_map(|m| m.model.textures()) {
            if texture.tile != [16, 2] {
                continue;
            }
            assert_eq!([texture.width, texture.height], [16, 2]);
            assert_eq!(texture.wrap_t, TextureWrap::Repeat);
            let (texels, _) = texture.rgba.as_chunks::<4>();
            assert!(texels.iter().all(|t| *t == texels[0]));
            colors.insert((level, texture.address));
        }
    }
    assert_eq!(colors.len(), 25);
}

#[test]
fn tiles_smaller_than_their_mask_repeat_the_whole_texture() {
    let Some(path) = rom_path("EFTJDE.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    for (level, address, tile, size) in [
        (0x05, 0x0701_8D30, [11, 32], [32, 32]),
        (0x18, 0x0701_F0E0, [18, 42], [64, 64]),
    ] {
        session.load_level(level).unwrap();
        let model = &session.level().unwrap().area_model(1).unwrap().model;
        let second = model
            .meshes
            .iter()
            .filter_map(|m| m.second_texture.as_ref());
        let mut water = second.filter(|s| s.texture.address == address).peekable();
        assert!(water.peek().is_some());
        for texture in water.map(|s| &s.texture) {
            assert_eq!(texture.tile, tile);
            assert_eq!([texture.width, texture.height], size);
        }
    }
}

#[test]
fn opaque_layers_ignore_the_alpha_of_their_textures() {
    let Some(path) = rom_path("za.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    session.load_level(0x10).unwrap();
    let model = &session.level().unwrap().area_model(1).unwrap().model;
    let has_holes = |m: &&Mesh| m.texture.rgba.as_chunks::<4>().0.iter().any(|t| t[3] == 0);
    let in_layer = |layer| {
        let meshes = model.meshes.iter().filter(has_holes);
        meshes.filter(move |m| m.triangle_layers.contains(&layer))
    };
    let ground: Vec<_> = in_layer(1).map(|m| m.combined.unwrap().alpha).collect();
    assert!(!ground.is_empty());
    assert!(ground.iter().all(|alpha| *alpha == AlphaMode::Opaque));
    assert!(in_layer(4).count() > 0);
    assert!(in_layer(4).all(|m| m.combined.is_none_or(|c| c.alpha == AlphaMode::Cutout)));
}

#[test]
fn slices_of_large_textures_are_cut_where_the_tile_starts() {
    let Some(path) = rom_path("PJ74/build/us_n64/sm64.z64") else {
        return;
    };
    const IMAGE: u32 = 0x0706_D8F0;
    const IMAGE_WIDTH: usize = 496;
    let mut session = RomSession::open(path).unwrap();
    session.load_level(0x2D).unwrap();
    let level = session.level().unwrap();
    let row = |start: usize, width: usize| {
        let bytes = session
            .segments()
            .unwrap()
            .read(IMAGE, IMAGE_WIDTH * 2, Some(1))
            .unwrap();
        decode_texture(TextureFormat::Rgba16, &bytes[start * 2..], width, 1, &[]).unwrap()
    };
    let meshes = &level.area_model(1).unwrap().model.meshes;
    for (start, size) in [(246, [34, 33]), (0, [31, 64])] {
        let address = IMAGE + start as u32 * 2;
        let slice = meshes
            .iter()
            .find(|m| m.texture.address == address)
            .unwrap();
        let texture = &slice.texture;
        assert_eq!([texture.width, texture.height], size);
        assert!(texture.is_partial);
        let width = texture.width as usize;
        assert_eq!(texture.rgba[..width * 4], row(start, width));
        let is_inside = |uv: &[f32; 2]| uv.iter().all(|v| (-0.05..=1.05).contains(v));
        assert!(slice.tex_coords.iter().all(is_inside));
    }
}

#[test]
fn display_lists_keep_the_textures_of_the_previous_one_in_their_layer() {
    let Some(path) = rom_path("MA2/build/us_n64/ma2.z64") else {
        return;
    };
    const DECAL: u32 = 0x0706_DEC8;
    const PLANKS: u32 = 0x0707_27E8;
    let mut session = RomSession::open(path).unwrap();
    session.load_level(0x34).unwrap();
    let level = session.level().unwrap();
    let meshes = &level.area_model(1).unwrap().model.meshes;
    let layers = |address| -> BTreeSet<_> {
        meshes
            .iter()
            .filter(|m| m.texture.address == address)
            .flat_map(|m| m.triangle_layers.iter().copied())
            .collect()
    };
    assert_eq!(layers(DECAL), BTreeSet::from([7]));
    assert_eq!(layers(PLANKS), BTreeSet::from([1]));
}

#[test]
fn layer_tables_match_the_render_mode_tables_of_the_sources() {
    let layers = [
        ("EFTJDE.z64", "OOCOCTTT"),
        ("mm.z64", "OOOOCTTT"),
        ("HackerSM64/build/us_n64/sm64.z64", "OOOOCTTT"),
        ("GolfCourse/build/us_n64/sm64.z64", "OOOOCTTT"),
        ("LDD/build/us_n64/sm64.z64", "TOOOOCCCTTTTTTTTT"),
        ("GreenStars/build/us_n64/sm64.z64", "TOOOOCCCTTTTTTTTT"),
        ("PJ74/build/us_n64/sm64.z64", "OOOOCCCTTTTTTTT"),
        ("SM74/build/us_n64/sm64.z64", "OOTOOCTTTT"),
        ("StarRoadN64/build/us_n64/sm64.z64", "OOTOOCTTTT"),
        ("MA2/build/us_n64/ma2.z64", "OOTOCTTTT"),
    ];
    for (rom, expected) in layers {
        let Some(path) = rom_path(rom) else { continue };
        let modes = LayerModes::find(&std::fs::read(path).unwrap()).unwrap();
        let found: String = (0..modes.len() as u8)
            .map(|layer| match modes.mode(layer).alpha {
                AlphaMode::Opaque => 'O',
                AlphaMode::Cutout => 'C',
                AlphaMode::Translucent => 'T',
            })
            .collect();
        assert_eq!(found, expected, "{rom}");
    }
}

#[test]
fn courses_are_read_from_code_loaded_by_the_console() {
    let Some(path) = rom_path("cccsa.z64") else {
        return;
    };
    let session = RomSession::open(path).unwrap();
    let level = |id| {
        let info = session.list_levels().iter().find(|l| l.level_id == id);
        info.map(|l| (l.course, l.title())).unwrap()
    };
    assert_eq!(level(0x09), (Some(1), "1 Bob-omb Battlefield".into()));
    assert_eq!(level(0x24), (Some(12), "12 Tall, Tall Mountain".into()));
    assert_eq!(level(0x22), (Some(18), "Bowser in the Sky (Fight)".into()));
    assert_eq!(level(0x19), (Some(25), "Course 25".into()));
    assert_eq!(level(0x06), (Some(0), "Overworld 1".into()));
}

#[test]
fn solid_objects_with_behaviors_in_main_memory_are_found() {
    const DEATH_CHAMBER: u16 = 0x0C;
    let Some(path) = rom_path("MA2/build/us_n64/ma2.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    session.load_level(DEATH_CHAMBER).unwrap();
    let scene = session.wall_scene(1, Some(1)).unwrap();
    assert_eq!(scene.object_surface_count(), 946);
}

#[test]
fn hacks_have_objects_that_never_appear() {
    let roms = [
        ("../ROMs/baserom.us.z64", 0),
        ("EFTJDE.z64", 3),
        ("li.z64", 1857),
        ("ma-opt.z64", 2636),
        ("sr5.5.z64", 2612),
        ("za.z64", 1382),
        ("StarRoadN64/build/us_n64/sm64.z64", 1),
    ];
    for (rom, expected) in roms {
        let Some(path) = rom_path(rom) else { continue };
        let mut session = RomSession::open(path).unwrap();
        let levels: Vec<_> = session.list_levels().iter().map(|l| l.level_id).collect();
        let mut found = 0;
        for id in levels {
            let Ok(level) = session.load_level(id) else {
                continue;
            };
            let areas = level.area_ids().into_iter();
            let objects = areas.flat_map(|area| level.objects(area).unwrap());
            found += objects.filter(|e| e.object.never_appears()).count();
        }
        assert_eq!(found, expected, "{rom}");
    }
}

#[test]
fn water_is_found_in_forks_and_hacks() {
    let roms = [
        ("../ROMs/baserom.us.z64", [30, 5, 1]),
        ("HackerSM64/build/us_n64/sm64.z64", [30, 5, 1]),
        ("GolfCourse/build/us_n64/sm64.z64", [30, 5, 1]),
        ("li.z64", [10, 3, 0]),
        ("za.z64", [28, 4, 0]),
        ("ma-opt.z64", [4, 2, 0]),
    ];
    for (rom, expected) in roms {
        let Some(path) = rom_path(rom) else { continue };
        let mut session = RomSession::open(path).unwrap();
        let levels: Vec<_> = session.list_levels().iter().map(|l| l.level_id).collect();
        let mut found = [0; 3];
        for id in levels {
            let Ok(level) = session.load_level(id) else {
                continue;
            };
            for area in level.area_ids() {
                for surface in session.water_surfaces(area).unwrap() {
                    found[surface.kind as usize] += 1;
                }
            }
        }
        assert_eq!(found, expected, "{rom}");
    }
}

#[test]
fn coins_of_formations_are_found_in_forks_and_hacks() {
    let roms = [
        ("../ROMs/baserom.us.z64", 155, 0),
        ("HackerSM64/build/us_n64/sm64.z64", 155, 0),
        ("li.z64", 220, 0),
        ("za.z64", 285, 5),
        ("SM74/build/us_n64/sm64.z64", 174, 0),
    ];
    let mut wrong = Vec::new();
    for (rom, formations, without_ground) in roms {
        let Some(path) = rom_path(rom) else { continue };
        let mut session = RomSession::open(path).unwrap();
        let levels: Vec<_> = session.list_levels().iter().map(|l| l.level_id).collect();
        let (mut count, mut lost) = (0, 0);
        for id in levels {
            let Ok(level) = session.load_level(id) else {
                continue;
            };
            for area in level.area_ids() {
                for (id, coins) in session.formation_coins(area, Some(1)).unwrap() {
                    let object = session.object(id).unwrap();
                    let level = session.level().unwrap();
                    let expected = session.coin_value(level, object.data()).unwrap() as usize;
                    count += 1;
                    lost += expected - coins.len();
                }
            }
        }
        if (count, lost) != (formations, without_ground) {
            wrong.push((rom, count, lost));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn parameters_mean_the_same_in_the_decomp() {
    let meanings = |rom| {
        let mut session = RomSession::open(rom_path(rom)?).unwrap();
        let levels: Vec<_> = session.list_levels().iter().map(|l| l.level_id).collect();
        let mut found = BTreeMap::new();
        for id in levels {
            let Ok(level) = session.load_level(id) else {
                continue;
            };
            for area in level.area_ids() {
                for entry in session.list_objects(area).unwrap() {
                    let known = session.known_object(entry.object.data().behavior);
                    let Some(name) = known.and_then(|k| k.name.as_deref()) else {
                        continue;
                    };
                    let meanings = session.parameter_meanings(&entry.object, area);
                    let is_in_both = |name| !["Red coins", "Coin"].contains(&name);
                    for meaning in meanings
                        .into_iter()
                        .flatten()
                        .filter(|m| is_in_both(m.name))
                    {
                        let place = (id, area, name, meaning.name, meaning.text);
                        *found.entry(place).or_insert(0) += 1;
                    }
                }
            }
        }
        Some(found)
    };
    let retail = meanings("../ROMs/baserom.us.z64");
    let decomp = meanings("HackerSM64/build/us_n64/sm64.z64");
    let (Some(retail), Some(decomp)) = (retail, decomp) else {
        return;
    };
    let only = |a: &BTreeMap<_, i32>, b: &BTreeMap<_, i32>| -> Vec<_> {
        a.iter()
            .filter(|(k, n)| b.get(*k) != Some(*n))
            .map(|((level, area, name, parameter, text), n)| {
                format!("{level:02X}:{area} {name} {parameter}: {text} x{n}")
            })
            .collect()
    };
    let blue_fish = ["20 blue fish x1", "5 blue fish x1"];
    let retail_fish = blue_fish.map(|text| format!("14:1 bhvFishSpawner Fish: {text}"));
    assert_eq!(only(&retail, &decomp), retail_fish);
    let unknown_fish = "14:1 bhvFishSpawner Fish: Unknown value x2";
    assert_eq!(only(&decomp, &retail), [unknown_fish]);
}

const POSED_ROMS: [&str; 15] = [
    "EFTJDE.z64",
    "li.z64",
    "ma-opt.z64",
    "mgs.z64",
    "mm.z64",
    "za.z64",
    "GolfCourse/build/us_n64/sm64.z64",
    "GreenStars/build/us_n64/sm64.z64",
    "HackerSM64/build/us_n64/sm64.z64",
    "LDD/build/us_n64/sm64.z64",
    "MA2/build/us_n64/ma2.z64",
    "PJ74/build/us_n64/sm64.z64",
    "SM74/build/us_n64/sm64.z64",
    "StarRoadN64/build/us_n64/sm64.z64",
    "../ROMs/baserom.us.z64",
];

fn check_poses(rom: &str) {
    let Some(path) = rom_path(rom) else { return };
    let mut session = RomSession::open(path).unwrap();
    let (mut animated, mut moved) = (0, 0);
    let levels: Vec<_> = session.list_levels().iter().map(|l| l.level_id).collect();
    for id in levels {
        let Ok(level) = session.load_level(id) else {
            continue;
        };
        let areas = level.area_ids();
        let objects = areas
            .into_iter()
            .flat_map(|area| session.list_objects(area).unwrap());
        let poses: BTreeSet<_> = objects
            .map(|e| {
                (
                    e.object.data().model_id,
                    session.object_look(e.object.data()).pose,
                )
            })
            .filter(|(_, pose)| pose.animation.is_some())
            .collect();
        for (model_id, pose) in poses {
            let Some(model) = session.object_model(model_id, pose) else {
                continue;
            };
            let unposed = Pose {
                animation: None,
                ..pose
            };
            animated += 1;
            moved += usize::from(session.object_model(model_id, unposed).unwrap() != model);
            let corners = model.visible_bounds().unwrap_or_default();
            assert!(
                corners.iter().flatten().all(|c| c.abs() < 20_000.0),
                "{rom} {id:02X}:{model_id:02X}: {corners:?}"
            );
        }
    }
    eprintln!("{rom}: {moved} of {animated} models are moved by their animation");
    assert!(animated > 40 && moved * 10 >= animated * 8, "{rom}");
}

#[test]
fn animations_pose_the_models_of_every_rom() {
    std::thread::scope(|scope| {
        for roms in POSED_ROMS.chunks(POSED_ROMS.len().div_ceil(4)) {
            scope.spawn(|| roms.iter().for_each(|rom| check_poses(rom)));
        }
    });
}

#[test]
fn poses_of_a_decomp_rom_are_those_of_the_retail_rom() {
    const POSED_MODELS: [u16; 4] = [0xC0, 0xBC, 0x56, 0x66];
    let shapes = |rom| {
        let mut session = RomSession::open(rom_path(rom)?).unwrap();
        session.load_level(BOB).unwrap();
        let mut found = BTreeMap::new();
        for entry in session.list_objects(1).unwrap() {
            let data = entry.object.data();
            let pose = session.object_look(data).pose;
            if POSED_MODELS.contains(&data.model_id) && pose.animation.is_some() {
                let model = session.object_model(data.model_id, pose).unwrap();
                let parts = std::iter::once(&model.body);
                let parts = parts.chain(model.billboards.iter().map(|b| &b.model));
                let extents: Vec<_> = parts
                    .map(|p| bounds(p.meshes.iter().flat_map(|m| m.positions.iter().copied())))
                    .collect();
                let pivots = model
                    .billboards
                    .iter()
                    .map(|b| b.pivot.map(|c| c.round() as i32));
                found.insert(data.model_id, (extents, pivots.collect::<Vec<_>>()));
            }
        }
        Some(found)
    };
    let roms = ["../ROMs/baserom.us.z64", "HackerSM64/build/us_n64/sm64.z64"];
    let [Some(retail), Some(decomp)] = roms.map(shapes) else {
        return;
    };
    assert!(retail.len() >= 3, "{retail:?}");
    assert_eq!(decomp, retail);
}

#[test]
fn models_are_built_again_only_after_their_data_changes() {
    let Some(path) = rom_path("ma-opt.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    let mut models = |edit: &dyn Fn(&mut RomSession)| {
        edit(&mut session);
        session.load_level(BOB).unwrap().models.clone()
    };
    let first = models(&|_| {});
    let again = models(&|_| {});
    let is_reused = |model| first.iter().any(|known| Arc::ptr_eq(known, model));
    assert!(first == again && again.iter().all(is_reused));
    let changed = models(&|session| {
        let textures = session.level_textures().unwrap();
        let texture = textures.iter().find(|t| t.is_editable()).unwrap();
        let size = [texture.width as usize, texture.height as usize];
        let rgba = session.texture_pixels(texture).unwrap();
        let inverted: Vec<u8> = rgba.iter().map(|c| !c).collect();
        session
            .texture_encode(texture.address, texture.format, size[0], size[1], &inverted)
            .unwrap();
    });
    assert!(changed != first);
}

#[test]
fn areas_that_only_differ_by_their_render_offset_share_a_model() {
    let Some(path) = rom_path("MA2/build/us_n64/ma2.z64") else {
        return;
    };
    let mut session = RomSession::open(path).unwrap();
    session.load_level(0x10).unwrap();
    let level = session.level().unwrap();
    let first = level.area_model(1).unwrap();
    let mut offsets = Vec::new();
    for area in level.area_ids() {
        let model = level.area_model(area).unwrap();
        assert_eq!(model.area, Some(area));
        assert!(Arc::ptr_eq(&model.model, &first.model));
        let own = parse_geo_layout(session.segments().unwrap(), model.entry, Some(area)).unwrap();
        let shared = &model.geo_layout.as_ref().unwrap().display_lists;
        assert_eq!(own.display_lists.len(), shared.len());
        for (own, shared) in own.display_lists.iter().zip(shared) {
            let [own, shared] = [own, shared].map(|l| l.transform.unwrap().translation);
            for axis in 0..3 {
                let moved = shared[axis] + model.offset[axis];
                assert!((own[axis] - moved).abs() < 0.1);
            }
        }
        offsets.push(model.offset);
    }
    assert_eq!(offsets.len(), 13);
    assert_eq!(offsets[0], [0.0; 3]);
    assert_eq!(offsets[1], [0.0, 35300.0, -40000.0]);
}

#[test]
fn moved_coins_are_found_like_from_scratch() {
    let roms = [
        ("../ROMs/baserom.us.z64", 0x18, 1),
        ("../ROMs/baserom.us.z64", 0x16, 1),
        ("ma-opt.z64", 0x09, 1),
    ];
    for (rom, level, area) in roms {
        let Some(path) = rom_path(rom) else { continue };
        let mut session = RomSession::open(path).unwrap();
        session.load_level(level).unwrap();
        let mut lifted = 0;
        let mut finder = CoinFinder::default();
        let mut check = |session: &RomSession, act| {
            let found = finder.find(session, area, Some(act)).unwrap();
            let found: HashMap<_, _> = found.map(|(id, coins)| (id, coins.to_vec())).collect();
            let expected = session.formation_coins(area, Some(act)).unwrap();
            assert_eq!(found, expected, "{rom} {level:02X}");
            expected
        };
        let mut before = check(&session, 1);
        assert!(!before.is_empty());
        let objects = session.list_objects(area).unwrap();
        let has_dropping_coins = |data: &ObjectData| {
            session.is_coin_formation(data) && matches!(data.behavior_params[1], 0 | 2 | 4)
        };
        let mut formations = objects.iter().map(|e| *e.object.data());
        let under_coins = formations.find(has_dropping_coins).unwrap().position;
        for entry in objects.iter().filter(|e| !e.object.is_read_only()) {
            let is_formation = session.is_coin_formation(entry.object.data());
            let mut object = entry.object;
            let from = object.data().position;
            let moved = [0, 1, 2].map(|axis| from[axis].wrapping_add(150));
            for position in [moved, under_coins, from] {
                object.data_mut().position = position;
                session.edit_object(entry.id, object).unwrap();
                let after = check(&session, 1);
                lifted += usize::from(!is_formation && before != after);
                before = after;
            }
        }
        for act in [2, 6, 1] {
            check(&session, act);
        }
        let entry = session.list_objects(area).unwrap()[0];
        let mut object = entry.object;
        object.data_mut().behavior = 0x1300_08EC;
        object.data_mut().behavior_params = [0; 4];
        session.edit_object(entry.id, object).unwrap();
        assert_eq!(check(&session, 1).len(), before.len() + 1);
        session.undo().unwrap();
        check(&session, 1);
        assert!(lifted > 0, "{rom} {level:02X}");
    }
}
