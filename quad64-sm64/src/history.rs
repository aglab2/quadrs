use crate::mutation::RomPatch;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditPlace {
    pub level_id: u16,
    pub area_id: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Change {
    old: u8,
    new: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    place: EditPlace,
    bytes: BTreeMap<u32, Change>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Undo,
    Redo,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct EditHistory {
    done: Vec<Step>,
    undone: Vec<Step>,
    open: Option<Step>,
}

impl EditHistory {
    pub fn record(&mut self, place: EditPlace, rom: &[u8], patch: &RomPatch) {
        if self.open.as_ref().is_some_and(|s| s.place != place) {
            self.close();
        }
        let step = self.open.get_or_insert_with(|| Step {
            place,
            bytes: BTreeMap::new(),
        });
        let old = rom.get(patch.range()).unwrap_or_default();
        for ((address, &old), &new) in (patch.address..).zip(old).zip(&patch.bytes) {
            step.bytes
                .entry(address)
                .and_modify(|c| c.new = new)
                .or_insert(Change { old, new });
        }
    }

    pub fn close(&mut self) {
        let Some(mut step) = self.open.take() else {
            return;
        };
        step.bytes.retain(|_, c| c.old != c.new);
        if !step.bytes.is_empty() {
            self.done.push(step);
            self.undone.clear();
        }
    }

    pub fn can(&self, direction: Direction) -> bool {
        let is_open = || {
            let mut open = self.open.iter().flat_map(|s| s.bytes.values());
            open.any(|c| c.old != c.new)
        };
        match direction {
            Direction::Undo => !self.done.is_empty() || is_open(),
            Direction::Redo => !self.undone.is_empty() && !is_open(),
        }
    }

    pub fn step(&mut self, direction: Direction) -> Option<(EditPlace, Vec<RomPatch>)> {
        self.close();
        let (from, to) = match direction {
            Direction::Undo => (&mut self.done, &mut self.undone),
            Direction::Redo => (&mut self.undone, &mut self.done),
        };
        let step = from.pop()?;
        let mut patches: Vec<RomPatch> = Vec::new();
        for (&address, change) in &step.bytes {
            let byte = match direction {
                Direction::Undo => change.old,
                Direction::Redo => change.new,
            };
            match patches.last_mut() {
                Some(p) if p.range().end == address as usize => p.bytes.push(byte),
                _ => patches.push(RomPatch {
                    address,
                    bytes: vec![byte],
                }),
            }
        }
        let place = step.place;
        to.push(step);
        Some((place, patches))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: EditPlace = EditPlace {
        level_id: 9,
        area_id: 1,
    };

    fn write(history: &mut EditHistory, rom: &mut [u8], address: u32, bytes: &[u8]) {
        let patch = RomPatch {
            address,
            bytes: bytes.to_vec(),
        };
        history.record(HERE, rom, &patch);
        patch.apply(rom).unwrap();
    }

    fn step(history: &mut EditHistory, rom: &mut [u8], direction: Direction) -> bool {
        let Some((place, patches)) = history.step(direction) else {
            return false;
        };
        assert_eq!(place, HERE);
        patches.iter().for_each(|p| p.apply(rom).unwrap());
        true
    }

    #[test]
    fn overlapping_writes_of_one_step_are_undone_together() {
        let mut history = EditHistory::default();
        let mut rom = [0, 1, 2, 3, 4, 5];
        write(&mut history, &mut rom, 1, &[10, 20, 30]);
        write(&mut history, &mut rom, 2, &[21, 31, 41]);
        write(&mut history, &mut rom, 1, &[11, 22, 3]);
        let edited = rom;
        assert!(step(&mut history, &mut rom, Direction::Undo));
        assert_eq!(rom, [0, 1, 2, 3, 4, 5]);
        assert!(!step(&mut history, &mut rom, Direction::Undo));
        assert!(step(&mut history, &mut rom, Direction::Redo));
        assert_eq!(rom, edited);
    }

    #[test]
    fn a_step_without_effect_is_dropped_and_keeps_redo() {
        let mut history = EditHistory::default();
        let mut rom = [0; 2];
        write(&mut history, &mut rom, 0, &[1]);
        assert!(step(&mut history, &mut rom, Direction::Undo));
        write(&mut history, &mut rom, 1, &[7]);
        assert!(history.can(Direction::Undo) && !history.can(Direction::Redo));
        write(&mut history, &mut rom, 1, &[0]);
        history.close();
        assert!(!history.can(Direction::Undo) && history.can(Direction::Redo));
        write(&mut history, &mut rom, 1, &[7]);
        history.close();
        assert!(history.can(Direction::Undo) && !history.can(Direction::Redo));
    }
}
