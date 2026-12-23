use crate::combos::undefined_combo_name;
use crate::fast3d::{LevelModel, ModelSource};
use crate::geolayout::GeoSource;
use crate::service::{RomSession, ServiceResult, UNRESOLVED_ROM_ADDRESS};
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DumpObject {
    pub name: String,
    pub model_id: u16,
    pub model_address: u32,
    pub behavior: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DumpObjectSort {
    #[default]
    Name,
    GeoSegment,
    GeoRom,
    Fast3DSegment,
    Fast3DRom,
    BehaviorSegment,
    BehaviorRom,
}

impl DumpObjectSort {
    pub const ALL: [Self; 7] = [
        Self::Name,
        Self::GeoSegment,
        Self::GeoRom,
        Self::Fast3DSegment,
        Self::Fast3DRom,
        Self::BehaviorSegment,
        Self::BehaviorRom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Combo Name (Alphabetical)",
            Self::GeoSegment => "Geo Layout Offset (Segment Address)",
            Self::GeoRom => "Geo Layout Offset (ROM Address)",
            Self::Fast3DSegment => "Fast3D Offset (Segment Address)",
            Self::Fast3DRom => "Fast3D Offset (ROM Address)",
            Self::BehaviorSegment => "Behavior Offset (Segment Address)",
            Self::BehaviorRom => "Behavior Offset (ROM Address)",
        }
    }
}

fn is_minimal_weight(c: &char) -> bool {
    matches!(c, '-' | '\'')
}

fn primary_weight(c: char) -> (u8, u32) {
    const PUNCTUATION: &str = " _!\"#%&()*,./:;?@[\\]^`{|}~+<=>$";
    match PUNCTUATION.find(c) {
        Some(i) => (0, i as u32),
        None if c.is_ascii_digit() => (1, c as u32),
        None => (2, c.to_lowercase().next().unwrap_or(c) as u32),
    }
}

pub fn compare_names(a: &str, b: &str) -> Ordering {
    fn letters(s: &str) -> impl Iterator<Item = char> + '_ {
        s.chars().filter(|c| !is_minimal_weight(c))
    }
    letters(a)
        .map(primary_weight)
        .cmp(letters(b).map(primary_weight))
        .then_with(|| {
            letters(a)
                .map(char::is_uppercase)
                .cmp(letters(b).map(char::is_uppercase))
        })
        .then_with(|| a.len().cmp(&b.len()))
        .then_with(|| a.cmp(b))
}

type NodeKey = Option<(u32, Option<u32>)>;
type Compare<'a, T> = &'a dyn Fn(&T, &T) -> Ordering;

fn dotnet_sort<T: Clone>(items: &mut [T], compare: Compare<T>) {
    let depth = 2 * items.len().checked_ilog2().unwrap_or(0);
    intro_sort(items, compare, depth);
}

fn swap_if_greater<T>(items: &mut [T], compare: Compare<T>, a: usize, b: usize) {
    if a != b && compare(&items[a], &items[b]).is_gt() {
        items.swap(a, b);
    }
}

fn intro_sort<T: Clone>(mut items: &mut [T], compare: Compare<T>, mut depth: u32) {
    while items.len() > 16 {
        if depth == 0 {
            items.sort_by(compare);
            return;
        }
        depth -= 1;
        let pivot = partition(items, compare);
        let (low, high) = items.split_at_mut(pivot);
        intro_sort(&mut high[1..], compare, depth);
        items = low;
    }
    match items.len() {
        0 | 1 => {}
        2 => swap_if_greater(items, compare, 0, 1),
        3 => {
            swap_if_greater(items, compare, 0, 1);
            swap_if_greater(items, compare, 0, 2);
            swap_if_greater(items, compare, 1, 2);
        }
        _ => items.sort_by(compare),
    }
}

fn partition<T: Clone>(items: &mut [T], compare: Compare<T>) -> usize {
    let last = items.len() - 1;
    let middle = last / 2;
    swap_if_greater(items, compare, 0, middle);
    swap_if_greater(items, compare, 0, last);
    swap_if_greater(items, compare, middle, last);
    let pivot = items[middle].clone();
    items.swap(middle, last - 1);
    let (mut left, mut right) = (0, last - 1);
    while left < right {
        left += 1;
        while compare(&items[left], &pivot).is_lt() {
            left += 1;
        }
        right -= 1;
        while compare(&pivot, &items[right]).is_lt() {
            right -= 1;
        }
        if left >= right {
            break;
        }
        items.swap(left, right);
    }
    items.swap(left, last - 1);
    left
}

fn geo_key(model: &LevelModel) -> NodeKey {
    let node = model.geo_layout.as_ref()?.nodes.first()?;
    Some((node.seg_address, node.rom_address))
}

fn fast3d_key(model: &LevelModel) -> NodeKey {
    let node = model.display_lists.first()?.display_list.nodes.first()?;
    Some((node.seg_address, node.rom_address))
}

impl RomSession {
    pub fn dump_objects(&self) -> ServiceResult<Vec<DumpObject>> {
        let level = self.level()?;
        let combos = self.object_combos();
        let mut objects: Vec<DumpObject> = level
            .models
            .iter()
            .filter_map(|m| match m.source {
                ModelSource::Area(_) => None,
                ModelSource::GeoModel(id) | ModelSource::DisplayListModel(id) => {
                    Some((id, m.entry))
                }
            })
            .flat_map(|(id, address)| combos.by_model(id, address))
            .chain(combos.without_model())
            .map(|c| DumpObject {
                name: c.name.clone(),
                model_id: c.model_id,
                model_address: c.model_address,
                behavior: c.behavior,
            })
            .collect();
        dotnet_sort(&mut objects, &|a, b| compare_names(&a.name, &b.name));
        let mut undefined: Vec<DumpObject> = Vec::new();
        for object in level.level.areas.iter().flat_map(|a| &a.objects) {
            let (model_id, behavior) = (object.data.model_id, object.data.behavior);
            let model_address = level
                .model(GeoSource::Model(model_id))
                .map_or(0, |m| m.entry);
            if combos.find(model_id, model_address, behavior).is_some() {
                continue;
            }
            let entry = DumpObject {
                name: undefined_combo_name(model_id, behavior),
                model_id,
                model_address,
                behavior,
            };
            if !undefined.contains(&entry) {
                undefined.push(entry);
            }
        }
        objects.extend(undefined);
        self.sort_dump_objects(&mut objects, DumpObjectSort::Name)?;
        Ok(objects)
    }

    pub fn sort_dump_objects(
        &self,
        objects: &mut [DumpObject],
        sort: DumpObjectSort,
    ) -> ServiceResult<()> {
        let level = self.level()?;
        let model_key = |o: &DumpObject, key: fn(&LevelModel) -> NodeKey| {
            level.model(GeoSource::Model(o.model_id)).and_then(key)
        };
        let segment = |k: NodeKey| k.map_or(0, |(seg, _)| seg);
        let rom = |k: NodeKey| k.map_or(0, |(_, rom)| rom.unwrap_or(UNRESOLVED_ROM_ADDRESS));
        match sort {
            DumpObjectSort::Name => objects.sort_by(|a, b| compare_names(&a.name, &b.name)),
            DumpObjectSort::GeoSegment => {
                objects.sort_by_cached_key(|o| segment(model_key(o, geo_key)))
            }
            DumpObjectSort::GeoRom => objects.sort_by_cached_key(|o| rom(model_key(o, geo_key))),
            DumpObjectSort::Fast3DSegment => {
                objects.sort_by_cached_key(|o| segment(model_key(o, fast3d_key)))
            }
            DumpObjectSort::Fast3DRom => {
                objects.sort_by_cached_key(|o| rom(model_key(o, fast3d_key)))
            }
            DumpObjectSort::BehaviorSegment => objects.sort_by_key(|o| o.behavior),
            DumpObjectSort::BehaviorRom => objects.sort_by_cached_key(|o| {
                level
                    .banks
                    .resolve(o.behavior, None)
                    .unwrap_or(UNRESOLVED_ROM_ADDRESS)
            }),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotnet_sort_orders_keys() {
        for len in [0usize, 1, 2, 3, 4, 16, 17, 40, 200, 1000] {
            for modulus in [1, 3, 17, 1009] {
                let mut items: Vec<usize> = (0..len).map(|i| i * 7919 % modulus).collect();
                let mut want = items.clone();
                want.sort_unstable();
                dotnet_sort(&mut items, &|a, b| a.cmp(b));
                assert_eq!(items, want);
            }
        }
    }

    #[test]
    fn names_sort_like_the_original_list() {
        let sorted = [
            "[!] Box",
            "1-up Mushroom",
            "1-up Mushroom (Hidden in tree or pole)",
            "1-up Mushroom (hidden)",
            "1-up Mushroom (Sliding)",
            "Big Bully and 3 small",
            "Big Bully Boss",
            "Bookshelf",
            "Bookshelf Check?",
            "Bowser Platform 1",
            "Bowser Platform 10",
            "Bowser Platform 2",
            "Bowser's Sub",
            "Four rotating Platforms",
            "Four Rotating Platforms",
        ];
        for pair in sorted.windows(2) {
            assert_eq!(compare_names(pair[0], pair[1]), Ordering::Less, "{pair:?}");
        }
    }
}
