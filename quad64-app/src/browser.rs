use crate::selection::ItemRef;
use quad64_sm64::{ALL_ACTS, FIVE_ACTS, ObjectEntry, ObjectKind, RomSession, ServiceResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupBy {
    #[default]
    Kind,
    Acts,
    Category,
}

impl GroupBy {
    pub const ALL: [Self; 3] = [Self::Kind, Self::Acts, Self::Category];

    pub fn label(self) -> &'static str {
        match self {
            Self::Kind => "Kind",
            Self::Acts => "Acts",
            Self::Category => "Category",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortBy {
    #[default]
    Rom,
    Name,
}

impl SortBy {
    pub const ALL: [Self; 2] = [Self::Rom, Self::Name];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rom => "ROM",
            Self::Name => "Name",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub item: ItemRef,
    pub name: String,
    pub area: Option<u8>,
    pub absent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Browser {
    pub open: bool,
    pub filter: String,
    pub group_by: GroupBy,
    pub sort_by: SortBy,
    pub act: Option<u8>,
}

pub fn kind_title(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Regular => "3D Objects",
        ObjectKind::Macro => "Macro 3D Objects",
        ObjectKind::Special => "Special 3D Objects",
    }
}

fn by_kind(mut entries: Vec<(ObjectEntry, Row)>) -> Vec<Group> {
    [ObjectKind::Regular, ObjectKind::Macro, ObjectKind::Special]
        .map(|kind| Group {
            title: kind_title(kind).into(),
            rows: entries
                .extract_if(.., |(e, _)| e.id.kind == kind)
                .map(|(_, row)| row)
                .collect(),
        })
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ActGroup {
    All,
    Some(u8),
    Never,
}

impl ActGroup {
    fn of(entry: &ObjectEntry) -> Self {
        match entry.object.data().act_mask() {
            _ if entry.id.kind != ObjectKind::Regular => Self::All,
            FIVE_ACTS | ALL_ACTS => Self::All,
            0 => Self::Never,
            mask => Self::Some(mask),
        }
    }

    fn title(self) -> String {
        match self {
            Self::All => "All acts".into(),
            Self::Never => "Never appears".into(),
            Self::Some(mask) => {
                let acts: Vec<String> = (0..6)
                    .filter(|i| mask & (1 << i) != 0)
                    .map(|i| (i + 1).to_string())
                    .collect();
                let plural = if acts.len() > 1 { "s" } else { "" };
                format!("Act{plural} {}", acts.join(", "))
            }
        }
    }
}

fn grouped<K: Ord>(
    entries: Vec<(ObjectEntry, Row)>,
    key: impl Fn(&ObjectEntry) -> K,
    title: impl Fn(&K) -> String,
) -> Vec<Group> {
    let mut groups = std::collections::BTreeMap::<K, Vec<Row>>::new();
    for (entry, row) in entries {
        groups.entry(key(&entry)).or_default().push(row);
    }
    groups
        .into_iter()
        .map(|(key, rows)| Group {
            title: title(&key),
            rows,
        })
        .collect()
}

impl Browser {
    pub fn groups(
        &self,
        session: &RomSession,
        act: Option<u8>,
        is_shown: impl Fn(&ObjectEntry) -> bool,
    ) -> ServiceResult<Vec<Group>> {
        let level = session.level()?;
        let current = level.current_area_id();
        if !self.open {
            return Ok(by_kind(rows(session, current, act, &is_shown)?));
        }
        let filter = self.filter.trim().to_lowercase();
        let areas = level.area_ids();
        let mut entries = Vec::new();
        for area in &areas {
            if filter.is_empty() && *area != current {
                continue;
            }
            let found = rows(session, *area, act, &is_shown)?
                .into_iter()
                .filter_map(|(entry, row)| {
                    let matches = row.name.to_lowercase().contains(&filter);
                    let area = (!filter.is_empty() && areas.len() > 1).then_some(*area);
                    matches.then_some((entry, Row { area, ..row }))
                });
            entries.extend(found);
        }
        if self.sort_by == SortBy::Name {
            entries.sort_by_cached_key(|(_, row)| row.name.to_lowercase());
        }
        let mut groups = match self.group_by {
            GroupBy::Kind => by_kind(entries),
            GroupBy::Acts => grouped(entries, ActGroup::of, |acts| acts.title()),
            GroupBy::Category => grouped(
                entries,
                |e| session.object_category(e.object.data().behavior),
                |category| category.label().into(),
            ),
        };
        groups.retain(|g| !g.rows.is_empty());
        Ok(groups)
    }
}

fn rows(
    session: &RomSession,
    area_id: u8,
    act: Option<u8>,
    is_shown: impl Fn(&ObjectEntry) -> bool,
) -> ServiceResult<Vec<(ObjectEntry, Row)>> {
    session
        .list_objects(area_id)?
        .into_iter()
        .filter(is_shown)
        .map(|entry| {
            let row = Row {
                item: ItemRef::Object(entry.id),
                name: session.object_name(entry.object.data())?,
                area: None,
                absent: act.is_some_and(|act| !session.is_in_act(&entry.object, act)),
            };
            Ok((entry, row))
        })
        .collect()
}

pub fn step(items: &[ItemRef], current: Option<ItemRef>, down: bool) -> Option<ItemRef> {
    let last = items.len().checked_sub(1)?;
    let at = current.and_then(|c| items.iter().position(|i| *i == c));
    let next = match (at, down) {
        (Some(i), true) => (i + 1).min(last),
        (Some(i), false) => i.saturating_sub(1),
        (None, true) => 0,
        (None, false) => last,
    };
    Some(items[next])
}

#[cfg(test)]
mod tests {
    use super::*;
    use quad64_sm64::ObjectRef;

    fn item(index: usize) -> ItemRef {
        ItemRef::Object(ObjectRef {
            area_id: 1,
            kind: ObjectKind::Regular,
            index,
        })
    }

    #[test]
    fn stepping_stops_at_the_ends_and_starts_at_the_nearest_one() {
        let items = [item(4), item(2), item(9)];
        assert_eq!(step(&items, None, true), Some(item(4)));
        assert_eq!(step(&items, None, false), Some(item(9)));
        assert_eq!(step(&items, Some(item(4)), true), Some(item(2)));
        assert_eq!(step(&items, Some(item(9)), true), Some(item(9)));
        assert_eq!(step(&items, Some(item(4)), false), Some(item(4)));
        assert_eq!(step(&items, Some(item(7)), true), Some(item(4)));
        assert_eq!(step(&[], None, true), None);
    }

    #[test]
    fn act_groups_are_named_and_ordered() {
        let mut groups = [ActGroup::Never, ActGroup::Some(0x3E), ActGroup::All];
        groups.sort();
        let titles = groups.map(ActGroup::title);
        assert_eq!(titles, ["All acts", "Acts 2, 3, 4, 5, 6", "Never appears"]);
        assert_eq!(ActGroup::Some(4).title(), "Act 3");
    }
}
