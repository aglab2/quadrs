use crate::decomp::{EngineSegment, boot_segment, find_compressed_load, word};
use crate::handlers::table_of_second_argument;
use crate::levelscript::{CommandKind, LevelScript, LevelScriptCommand};
use crate::rom::RomRegion;
use crate::segments::{SegmentBanks, seg02_init_function};
use crate::text::{Charset, decode_text, title_case};
use serde::{Deserialize, Serialize};

const SCRIPT_SEGMENT: u32 = 0x15;
const MENU_SEGMENT: u8 = 0x14;
const TEXT_SEGMENT: u8 = 0x02;
const TRANSLATION_SEGMENT: u8 = 0x1B;
const RETAIL_ENGINE: (u32, u32) = (0x1000, 0x10_0000);
const MIN_COURSE_NAMES: usize = 16;
const VANILLA_LEVELS: [&[u16]; 26] = [
    &[0x06, 0x10, 0x1A],
    &[0x09],
    &[0x18],
    &[0x0C],
    &[0x05],
    &[0x04],
    &[0x07],
    &[0x16],
    &[0x08],
    &[0x17],
    &[0x0A],
    &[0x0B],
    &[0x24],
    &[0x0D],
    &[0x0E],
    &[0x0F],
    &[0x11, 0x1E],
    &[0x13, 0x21],
    &[0x15, 0x22],
    &[0x1B],
    &[0x1C],
    &[0x1D],
    &[0x12],
    &[0x1F],
    &[0x14],
    &[0x19],
];
const BOWSER_LEVELS: [[u16; 2]; 3] = [[0x11, 0x1E], [0x13, 0x21], [0x15, 0x22]];
const OVERWORLD_NAMES: [(u16, &str); 3] = [
    (0x06, "Overworld 1"),
    (0x10, "Overworld 2"),
    (0x1A, "Overworld 3"),
];
const VANILLA_NAMES: [&str; 24] = [
    "1 Bob-omb Battlefield",
    "2 Whomp's Fortress",
    "3 Jolly Roger Bay",
    "4 Cool, Cool Mountain",
    "5 Big Boo's Haunt",
    "6 Hazy Maze Cave",
    "7 Lethal Lava Land",
    "8 Shifting Sand Land",
    "9 Dire, Dire Docks",
    "10 Snowman's Land",
    "11 Wet-Dry World",
    "12 Tall, Tall Mountain",
    "13 Tiny-Huge Island",
    "14 Tick Tock Clock",
    "15 Rainbow Ride",
    "Bowser in the Dark World",
    "Bowser in the Fire Sea",
    "Bowser in the Sky",
    "The Princess's Secret Slide",
    "Cavern of the Metal Cap",
    "Tower of the Wing Cap",
    "Vanish Cap Under the Moat",
    "Wing Mario Over the Rainbow",
    "The Secret Aquarium",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BowserPart {
    Course,
    Fight,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelInfo {
    pub level_id: u16,
    pub course: Option<u8>,
    pub name: Option<String>,
    pub bowser_part: Option<BowserPart>,
}

impl LevelInfo {
    pub fn title(&self) -> String {
        let ending = match self.bowser_part {
            Some(BowserPart::Course) => " (Course)",
            Some(BowserPart::Fight) => " (Fight)",
            None => "",
        };
        format!("{}{ending}", self.course_title())
    }

    fn course_title(&self) -> String {
        match (&self.name, self.course) {
            (Some(name), _) => name.clone(),
            (None, Some(0)) => OVERWORLD_NAMES
                .iter()
                .find(|(id, _)| *id == self.level_id)
                .map_or("No course", |(_, name)| name)
                .into(),
            (None, Some(course)) => format!("Course {course}"),
            (None, None) => "Level".into(),
        }
    }

    pub fn label(&self) -> String {
        format!("{} (0x{:02X})", self.title(), self.level_id)
    }
}

pub fn level_ids(startup: &LevelScript) -> Vec<u16> {
    let mut ids = Vec::new();
    for node in startup.flatten() {
        if let CommandKind::JumpIf { condition, .. } = &node.command.kind
            && node.seg_address >> 24 == SCRIPT_SEGMENT
        {
            let id = condition.argument as u16;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// The act select script starts with a call of `lvl_set_current_level`, which looks up the course of the level.
fn set_current_level(rom: &[u8], banks: &SegmentBanks, startup: &LevelScript) -> Option<u32> {
    let command = |at: usize| {
        let length = *rom.get(at + 1)? as usize;
        let bytes = rom.get(at..at + length)?;
        let parsed = LevelScriptCommand::parse(bytes, banks.dialect().level_format()).ok()?;
        Some((parsed.kind, at + length))
    };
    startup.flatten().into_iter().find_map(|node| {
        let CommandKind::Execute { load, entry } = &node.command.kind else {
            return None;
        };
        if load.segment != MENU_SEGMENT {
            return None;
        }
        let (first, next) = command(load.rom_start as usize + (entry & 0x00FF_FFFF) as usize)?;
        match (first, command(next)?.0) {
            (CommandKind::Call { arg: 0, function }, CommandKind::JumpIf { .. }) => Some(function),
            _ => None,
        }
    })
}

/// Where the code of the game is, with the part that the console itself loads.
pub(crate) fn engine_segments(
    rom: &[u8],
    region: RomRegion,
    banks: &SegmentBanks,
) -> Vec<EngineSegment> {
    let retail = [EngineSegment {
        ram: seg02_init_function(region).1 + RETAIL_ENGINE.0,
        rom: RETAIL_ENGINE,
    }];
    banks.decomp().map_or(retail.to_vec(), |d| {
        d.engine.iter().copied().chain(boot_segment(rom)).collect()
    })
}

fn courses(
    rom: &[u8],
    region: RomRegion,
    banks: &SegmentBanks,
    startup: &LevelScript,
    ids: &[u16],
) -> Option<Vec<u8>> {
    let engine = engine_segments(rom, region, banks);
    let function = set_current_level(rom, banks, startup)?;
    let table = table_of_second_argument(rom, &engine, function)?;
    let course = |id: &u16| {
        let address = table.wrapping_add(u32::from(*id));
        engine.iter().find_map(|s| {
            let offset = address.checked_sub(s.ram)?;
            (offset < s.rom.1 - s.rom.0)
                .then(|| rom.get((s.rom.0 + offset) as usize).copied())
                .flatten()
        })
    };
    ids.iter().map(course).collect()
}

fn vanilla_course(level_id: u16) -> Option<u8> {
    let course = VANILLA_LEVELS
        .iter()
        .position(|levels| levels.contains(&level_id))?;
    Some(course as u8)
}

fn text_tables(data: &[u8], segment: u8, charset: Charset) -> Vec<Vec<String>> {
    let target = |at: usize| {
        let address = word(data, at)?;
        let offset = (address & 0x00FF_FFFF) as usize;
        (address >> 24 == u32::from(segment) && offset < data.len()).then_some(offset)
    };
    let mut tables = Vec::new();
    let mut run = Vec::new();
    for at in (0..=data.len()).step_by(4) {
        if let Some(offset) = target(at) {
            run.push(offset);
            continue;
        }
        let run = std::mem::take(&mut run);
        if run.len() < MIN_COURSE_NAMES {
            continue;
        }
        let texts = run
            .iter()
            .map(|offset| decode_text(&data[*offset..], charset));
        if let Some(texts) = texts.collect::<Option<Vec<_>>>()
            && texts.iter().filter(|t| !t.is_empty()).count() > texts.len() / 2
        {
            tables.push(texts);
        }
    }
    tables
}

/// The only other long table of texts has the acts of every course. The last course name is the title of the
/// castle secret stars.
fn course_names_in(data: &[u8], segment: u8, region: RomRegion) -> Option<Vec<String>> {
    let game = match region {
        RomRegion::Japan | RomRegion::JapanShindou => Charset::Japanese,
        _ => Charset::Western,
    };
    let mut names = [game, Charset::Ascii]
        .into_iter()
        .flat_map(|charset| text_tables(data, segment, charset))
        .min_by_key(Vec::len)?;
    names.pop();
    Some(names)
}

fn course_names(rom: &[u8], region: RomRegion, banks: &SegmentBanks) -> Vec<String> {
    let translation = || {
        banks.decomp()?;
        let (start, end) = find_compressed_load(rom, u32::from(TRANSLATION_SEGMENT))?;
        let mut banks = SegmentBanks::new();
        banks
            .load_compressed(rom, TRANSLATION_SEGMENT, start, end)
            .ok()?;
        course_names_in(
            banks.with_rom(rom).data(TRANSLATION_SEGMENT, None)?,
            TRANSLATION_SEGMENT,
            region,
        )
    };
    banks
        .with_rom(rom)
        .data(TEXT_SEGMENT, None)
        .and_then(|data| course_names_in(data, TEXT_SEGMENT, region))
        .or_else(translation)
        .unwrap_or_else(|| VANILLA_NAMES.map(Into::into).to_vec())
}

fn mark_bowser_levels(levels: &mut [LevelInfo]) {
    for pair in BOWSER_LEVELS {
        let found = pair.map(|id| levels.iter().position(|l| l.level_id == id));
        if let [Some(course), Some(fight)] = found
            && levels[course].course == levels[fight].course
            && levels[course].course.is_some_and(|c| c != 0)
        {
            levels[course].bowser_part = Some(BowserPart::Course);
            levels[fight].bowser_part = Some(BowserPart::Fight);
        }
    }
}

pub(crate) fn find_levels(
    rom: &[u8],
    region: RomRegion,
    banks: &SegmentBanks,
    startup: &LevelScript,
) -> Vec<LevelInfo> {
    let ids = level_ids(startup);
    let courses = courses(rom, region, banks, startup, &ids);
    let names = course_names(rom, region, banks);
    let mut levels: Vec<LevelInfo> = ids
        .into_iter()
        .enumerate()
        .map(|(i, level_id)| {
            let course = match &courses {
                Some(courses) => Some(courses[i]),
                None => vanilla_course(level_id),
            };
            let name = course
                .and_then(|c| names.get(usize::from(c).checked_sub(1)?))
                .map(|name| title_case(name.trim()))
                .filter(|name| !name.is_empty());
            LevelInfo {
                level_id,
                course,
                name,
                bowser_part: None,
            }
        })
        .collect();
    mark_bowser_levels(&mut levels);
    levels.sort_by_key(|l| (matches!(l.course, None | Some(0)), l.course, l.level_id));
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(course: Option<u8>, name: Option<&str>) -> LevelInfo {
        LevelInfo {
            level_id: 0x27,
            course,
            name: name.map(Into::into),
            bowser_part: None,
        }
    }

    #[test]
    fn labels_say_what_is_known() {
        let labels = [
            info(Some(1), Some("1 Azure Abyss")),
            info(Some(26), None),
            info(Some(0), None),
            info(None, None),
        ]
        .map(|l| l.label());
        let want = ["1 Azure Abyss", "Course 26", "No course", "Level"];
        assert_eq!(labels, want.map(|title| format!("{title} (0x27)")));
    }

    #[test]
    fn overworlds_are_named_unless_they_have_a_course() {
        let title = |level_id, course| {
            let info = LevelInfo {
                level_id,
                ..info(course, None)
            };
            info.title()
        };
        assert_eq!(title(0x06, Some(0)), "Overworld 1");
        assert_eq!(title(0x10, Some(0)), "Overworld 2");
        assert_eq!(title(0x1A, Some(0)), "Overworld 3");
        assert_eq!(title(0x10, Some(26)), "Course 26");
    }

    #[test]
    fn bowser_levels_that_share_a_course_are_told_apart() {
        let titles = |levels: [(u16, u8); 2]| {
            let mut levels = levels.map(|(level_id, course)| LevelInfo {
                level_id,
                ..info(Some(course), Some("Bowser"))
            });
            mark_bowser_levels(&mut levels);
            levels.map(|l| l.title())
        };
        assert_eq!(
            titles([(0x11, 16), (0x1E, 16)]),
            ["Bowser (Course)", "Bowser (Fight)"]
        );
        for apart in [
            [(0x11, 16), (0x1E, 17)],
            [(0x11, 16), (0x21, 16)],
            [(0x11, 0), (0x1E, 0)],
        ] {
            assert_eq!(titles(apart), ["Bowser"; 2]);
        }
    }

    #[test]
    fn unreadable_roms_have_vanilla_courses() {
        let startup = LevelScript {
            level_id: 0,
            nodes: Vec::new(),
        };
        let banks = SegmentBanks::new();
        let region = RomRegion::NorthAmerica;
        assert_eq!(courses(&[], region, &banks, &startup, &[0x09]), None);
        let names = course_names(&[], region, &banks);
        let name = |id| names.get(usize::from(vanilla_course(id)?).checked_sub(1)?);
        assert_eq!(name(0x09).unwrap(), "1 Bob-omb Battlefield");
        assert_eq!(name(0x22).unwrap(), "Bowser in the Sky");
        assert_eq!(name(0x14).unwrap(), "The Secret Aquarium");
        assert_eq!(name(0x06), None);
        assert_eq!(vanilla_course(0x30), None);
    }

    fn table(count: usize, text: &[u8], prefix: usize) -> Vec<u8> {
        let mut data = vec![0xEE; prefix];
        let texts = prefix + count * 4 + 4;
        for i in 0..count {
            data.extend((0x0200_0000 | (texts + i * text.len()) as u32).to_be_bytes());
        }
        data.extend([0; 4]);
        data.extend(text.repeat(count));
        data
    }

    #[test]
    fn course_names_are_the_shorter_table_of_texts() {
        let mut data = table(20, &[0x0A, 0x24, 0xFF, 0xFF], 0);
        let acts = table(97, &[0x0B, 0xFF, 0xFF, 0xFF], data.len());
        data.extend_from_slice(&acts[data.len()..]);
        let dialogs = table(18, &[0, 0, 0, 1, 6, 0, 0x1E, 0xC8], data.len());
        data.extend_from_slice(&dialogs[data.len()..]);
        assert_eq!(
            course_names_in(&data, 2, RomRegion::NorthAmerica),
            Some(vec!["Aa".to_owned(); 19])
        );
        let ascii = table(20, b"Abc\0", 0);
        assert_eq!(
            course_names_in(&ascii, 2, RomRegion::NorthAmerica),
            Some(vec!["Abc".to_owned(); 19])
        );
        let short = table(MIN_COURSE_NAMES - 1, b"Abc\0", 0);
        assert_eq!(course_names_in(&short, 2, RomRegion::NorthAmerica), None);
    }
}
