use super::{BehaviorCommandKind as K, BehaviorFormat};
use crate::decomp::is_code_address;
use crate::dialect::Dialect;
use crate::segments::SegmentBanks;

const BEHAVIOR_SEGMENTS: [u8; 2] = [0x13, 0x80];
const MIN_BEHAVIORS: usize = 32;
const OBJECT_LISTS: u8 = 13;
/// The handler does not skip its flags, the game runs them as another `begin`.
const RANDOMIZE_OBJECT_FLAGS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Behavior {
    pub address: u32,
    pub commands: Vec<(u8, K)>,
}

fn read_command(format: &BehaviorFormat, data: &[u8], at: usize) -> Option<(usize, K)> {
    let length = format.command_length(*data.get(at)?);
    let bytes = data.get(at..at + length)?;
    let kind = format.parse(bytes).ok()?;
    let is_script = |address: u32| BEHAVIOR_SEGMENTS.contains(&((address >> 24) as u8));
    let is_valid = match kind {
        K::Begin { obj_type } => obj_type < OBJECT_LISTS,
        K::CallNative { function } => is_code_address(function),
        K::Call { target } | K::Goto { target } => is_script(target),
        K::Unknown { opcode } => (opcode as usize) < format.commands.len(),
        _ => true,
    };
    is_valid.then_some((length, kind))
}

fn read_table(dialect: &dyn Dialect, data: &[u8], segment: u8, start: usize) -> Vec<Behavior> {
    let format = dialect.behavior_format();
    let mut found = Vec::<Behavior>::new();
    let mut at = start;
    while let Some((length, kind)) = read_command(format, data, at) {
        let last = found.last().and_then(|b| b.commands.last());
        let begins = matches!(kind, K::Begin { .. });
        if begins && matches!(last, Some((_, K::Begin { .. }))) {
            found.pop();
            break;
        }
        if begins && data[at + 2..at + 4] != [0, 0] || !begins && last.is_none() {
            break;
        }
        if begins || last.is_some_and(|(_, kind)| dialect.behavior_ends(kind)) {
            found.push(Behavior {
                address: (segment as u32) << 24 | at as u32,
                commands: Vec::new(),
            });
        }
        let behavior = found.last_mut().expect("the first command begins one");
        behavior.commands.push((data[at], kind));
        at += length;
        if kind == K::RandomizeObject {
            at += RANDOMIZE_OBJECT_FLAGS;
        }
    }
    found
}

pub(crate) fn find_behaviors(banks: &SegmentBanks) -> Vec<Behavior> {
    let dialect = banks.dialect();
    BEHAVIOR_SEGMENTS
        .into_iter()
        .filter_map(|segment| Some((segment, banks.data(segment, None)?)))
        .find_map(|(segment, data)| {
            let mut best = Vec::new();
            let mut at = 0;
            while at < data.len() {
                let table = read_table(dialect, data, segment, at);
                at = table.last().map_or(at, |b| b.address as usize & 0xFF_FFFF) + 4;
                if table.len() > best.len() {
                    best = table;
                }
            }
            (best.len() >= MIN_BEHAVIORS).then_some(best)
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decomp::ForkFormat;
    use crate::dialect::HackerSm64;
    use crate::geolayout::GeoFormat;
    use crate::level::DECOMP_SPECIAL_PRESET_SIZE;
    use crate::levelscript::LevelFormat;

    #[test]
    fn scripts_start_at_begin_or_after_an_end() {
        let names = ["begin", "break", "randomize_object", "hide"];
        let dialect = HackerSm64::with_format(&ForkFormat {
            geo: GeoFormat::from_lengths(Vec::new()),
            level: LevelFormat::hackersm64(None),
            behavior: BehaviorFormat::from_handlers(names, vec![None; 4]),
            special_preset_size: DECOMP_SPECIAL_PRESET_SIZE,
            five_acts_are_all: false,
        });
        let data: Vec<u8> = [
            0x0004_0000u32,
            0x0200_0000,
            0x0000_002C,
            0x0100_0000,
            0x0100_0000,
            0x0009_0000,
            0x0300_0000,
            0x0006_0000,
            0x0100_0000,
            0,
            0,
        ]
        .into_iter()
        .flat_map(u32::to_be_bytes)
        .collect();
        let found = read_table(dialect, &data, 0x13, 0);
        let starts: Vec<(u32, usize)> = found
            .iter()
            .map(|b| (b.address, b.commands.len()))
            .collect();
        assert_eq!(
            starts,
            [
                (0x1300_0000, 3),
                (0x1300_0010, 1),
                (0x1300_0014, 2),
                (0x1300_001C, 2)
            ]
        );
        assert!(read_table(dialect, &data, 0x13, 4).is_empty());
    }
}
