use crate::decomp::{is_code_address, word, words};
use std::collections::BTreeMap;

const ENTRY_SIZE: usize = 0x10;
const MIN_SYMBOLS: usize = 64;
const MAX_NAME_LENGTH: u32 = 0x400;
const MIN_JUMP_TABLE: usize = 0x20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolMap<'a> {
    names: BTreeMap<u32, Vec<&'a str>>,
}

struct Entry {
    address: u32,
    offset: u32,
    length: u32,
}

fn entries(rom: &[u8], start: usize) -> Vec<Entry> {
    let mut found = Vec::new();
    let mut next_offset = 0;
    for at in (start..).step_by(ENTRY_SIZE) {
        let [Some(address), Some(offset), Some(length), Some(0)] =
            [0, 4, 8, 12].map(|field| word(rom, at + field))
        else {
            break;
        };
        if address >> 31 == 0 || offset != next_offset || !(1..=MAX_NAME_LENGTH).contains(&length) {
            break;
        }
        next_offset += (length + 4) & !3;
        found.push(Entry {
            address,
            offset,
            length,
        });
    }
    found
}

impl<'a> SymbolMap<'a> {
    pub fn find(rom: &'a [u8]) -> Option<Self> {
        (0..rom.len())
            .step_by(ENTRY_SIZE)
            .find_map(|start| Self::parse(rom, start))
    }

    fn parse(rom: &'a [u8], start: usize) -> Option<Self> {
        let entries = entries(rom, start);
        if entries.len() < MIN_SYMBOLS {
            return None;
        }
        let strings = rom.get(start + entries.len() * ENTRY_SIZE..)?;
        let mut names = BTreeMap::<_, Vec<_>>::new();
        for e in entries {
            let text = strings.get(e.offset as usize..)?;
            let (name, rest) = text.split_at_checked(e.length as usize)?;
            if rest.first() != Some(&0) || !name.iter().all(u8::is_ascii_graphic) {
                return None;
            }
            names
                .entry(e.address)
                .or_default()
                .push(std::str::from_utf8(name).ok()?);
        }
        Some(Self { names })
    }

    pub fn names(&self, address: u32) -> impl Iterator<Item = &'a str> + '_ {
        self.names
            .get(&address)
            .into_iter()
            .flatten()
            .filter_map(|name| name.split('.').next())
    }

    pub fn name(&self, address: u32) -> Option<&'a str> {
        self.names(address).next()
    }

    fn handler(&self, address: u32, prefix: &str) -> Option<&'a str> {
        self.names
            .get(&address)?
            .iter()
            .find_map(|name| name.strip_prefix(prefix)?.split('.').next())
    }

    pub fn jump_table(
        &self,
        code: &[u8],
        prefix: &str,
        first: &str,
    ) -> Option<Vec<(u32, &'a str)>> {
        words(code, 0)
            .filter(|(_, w)| is_code_address(*w) && self.handler(*w, prefix) == Some(first))
            .map(|(at, _)| {
                words(code, at)
                    .map_while(|(_, w)| Some((w, self.handler(w, prefix)?)))
                    .collect::<Vec<_>>()
            })
            .find(|table| table.len() >= MIN_JUMP_TABLE)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn encode(symbols: &[(u32, String)]) -> Vec<u8> {
        let (mut table, mut strings) = (Vec::new(), Vec::new());
        for (address, name) in symbols {
            for w in [*address, strings.len() as u32, name.len() as u32, 0] {
                table.extend(w.to_be_bytes());
            }
            strings.extend(name.as_bytes());
            strings.resize((strings.len() + 4) & !3, 0);
        }
        table.extend(strings);
        table
    }

    fn symbols() -> Vec<(u32, String)> {
        (0..80)
            .map(|i| (0x8030_0000 + i * 8, format!("cmd_{i}")))
            .collect()
    }

    fn table(addresses: impl Iterator<Item = u32>) -> Vec<u8> {
        addresses.flat_map(u32::to_be_bytes).collect()
    }

    #[test]
    fn names_the_handlers_of_a_jump_table() {
        let mut symbols = symbols();
        symbols[2].1 = "cmd_2.constprop.0".into();
        symbols.insert(4, (0x8030_0000 + 3 * 8, "other_name".into()));
        let mut rom = table([0, 0x8030_0000, 0x8030_0008, 0].into_iter());
        rom.extend(table((0..0x38).map(|i| 0x8030_0000 + i * 8)));
        rom.extend([0; 16]);
        let code = rom.len();
        rom.resize(code.next_multiple_of(16), 0);
        rom.extend(encode(&symbols));
        let map = SymbolMap::find(&rom).unwrap();
        let want: Vec<String> = (0..0x38).map(|i| i.to_string()).collect();
        for first in 0..2 {
            let table = map.jump_table(&rom[..code], "cmd_", &want[first]).unwrap();
            assert_eq!(table[0].0, 0x8030_0000 + first as u32 * 8);
            assert!(table.iter().map(|(_, name)| *name).eq(&want[first..]));
        }
        assert_eq!(map.jump_table(&rom[..code], "bhv_", "0"), None);
    }

    #[test]
    fn damaged_maps_are_ignored() {
        let rom = encode(&symbols());
        assert!(SymbolMap::find(&rom).is_some());
        assert_eq!(SymbolMap::find(&rom[..rom.len() - 4]), None);
        assert_eq!(SymbolMap::find(&rom[..20 * ENTRY_SIZE]), None);
        assert_eq!(SymbolMap::find(&[]), None);
    }
}
