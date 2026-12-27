use crate::coins::CoinRule;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

const OBJECT_BEHAVIORS_JSON: &str = include_str!("../data/ObjectBehaviors.json");

static TABLE: LazyLock<Vec<KnownObject>> = LazyLock::new(|| {
    serde_json::from_str(OBJECT_BEHAVIORS_JSON).expect("bundled ObjectBehaviors.json is valid")
});
static BY_ADDRESS: LazyLock<HashMap<u32, &KnownObject>> =
    LazyLock::new(|| TABLE.iter().filter_map(|o| Some((o.address?, o))).collect());
static BY_NAME: LazyLock<HashMap<&str, &KnownObject>> = LazyLock::new(|| {
    TABLE
        .iter()
        .filter_map(|o| Some((o.name.as_deref()?, o)))
        .collect()
});

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ObjectCategory {
    Coins,
    Stars,
    Containers,
    Enemies,
    Items,
    Npcs,
    Warps,
    Scenery,
    #[default]
    Other,
}

impl ObjectCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Coins => "Coins",
            Self::Stars => "Stars",
            Self::Containers => "Containers",
            Self::Enemies => "Enemies",
            Self::Items => "1-Ups & Caps",
            Self::Npcs => "Signs & NPCs",
            Self::Warps => "Warps & Doors",
            Self::Scenery => "Platforms & Scenery",
            Self::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct KnownObject {
    #[serde(default, deserialize_with = "hex_address")]
    pub address: Option<u32>,
    pub name: Option<String>,
    pub category: ObjectCategory,
    pub coins: Option<CoinRule>,
}

fn hex_address<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Option<u32>, D::Error> {
    let text = String::deserialize(source)?;
    u32::from_str_radix(&text, 16)
        .map(Some)
        .map_err(serde::de::Error::custom)
}

impl KnownObject {
    pub fn at(address: u32) -> Option<&'static Self> {
        BY_ADDRESS.get(&address).copied()
    }

    #[cfg(test)]
    pub(crate) fn all() -> impl Iterator<Item = &'static Self> {
        TABLE.iter()
    }

    pub fn named(name: &str) -> Option<&'static Self> {
        BY_NAME.get(name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn behaviors_are_found_by_address_and_name() {
        let goomba = KnownObject::named("bhvGoomba").unwrap();
        assert_eq!(KnownObject::at(0x1300472C), Some(goomba));
        assert_eq!(goomba.category, ObjectCategory::Enemies);
        let shared = KnownObject::at(0x13002A48).unwrap();
        assert_eq!(shared.category, ObjectCategory::Scenery);
        assert_eq!(KnownObject::named("calls bhv_warp_loop"), None);
    }

    #[test]
    fn no_behavior_is_listed_twice() {
        let addresses: BTreeSet<_> = TABLE.iter().filter_map(|o| o.address).collect();
        assert_eq!(addresses.len(), BY_ADDRESS.len());
        for object in TABLE.iter() {
            assert!(object.address.is_some() || object.name.is_some());
            if let Some(name) = &object.name {
                let same = KnownObject::named(name).unwrap();
                assert_eq!(same.category, object.category, "{name}");
            }
        }
    }
}
