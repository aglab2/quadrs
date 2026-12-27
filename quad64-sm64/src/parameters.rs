use crate::coins::goombas_left;
use crate::level::ObjectData;
use crate::service::{LevelObject, LevelWarp, RomSession};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

const PARAMETERS_JSON: &str = include_str!("../data/ParameterMeanings.json");
pub const UNKNOWN_VALUE: &str = "Unknown value";
const SPECIAL_WITHOUT_PARAMETERS: u8 = 1;

static TABLE: LazyLock<HashMap<String, Vec<&'static Entry>>> = LazyLock::new(|| {
    let entries: Vec<Entry> =
        serde_json::from_str(PARAMETERS_JSON).expect("bundled ParameterMeanings.json is valid");
    let entries: &'static [Entry] = entries.leak();
    let mut table = HashMap::<_, Vec<_>>::new();
    for entry in entries {
        for behavior in &entry.behaviors {
            table.entry(behavior.clone()).or_default().push(entry);
        }
    }
    table
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Engine {
    Retail,
    Decomp,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    behaviors: Vec<String>,
    parameter: usize,
    name: String,
    engine: Option<Engine>,
    fields: Vec<Field>,
}

#[derive(Debug, Deserialize)]
struct Field {
    #[serde(default = "whole_byte")]
    mask: u8,
    /// When it differs from the name of the parameter.
    name: Option<String>,
    when: Option<Condition>,
    #[serde(flatten)]
    meaning: FieldMeaning,
}

fn whole_byte() -> u8 {
    0xFF
}

/// On another parameter of the object.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Condition {
    parameter: usize,
    #[serde(default)]
    is: Vec<u8>,
    #[serde(default)]
    is_not: Vec<u8>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FieldMeaning {
    Values {
        /// By value, from 0.
        list: Vec<Choice>,
        others: Option<Choice>,
    },
    Flag(String),
    Number(NumberText),
    /// The numbers of the bits that are set, from 1.
    Bits {
        text: String,
        none: String,
    },
    Goombas,
    WarpTo,
    WarpHere,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Choice {
    Text(String),
    Coins { text: String, coins: u32 },
}

impl Choice {
    fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Coins { text, .. } => text,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NumberText {
    text: String,
    zero: Option<String>,
    one: Option<String>,
    #[serde(default = "one")]
    scale: f64,
    #[serde(default)]
    offset: f64,
    /// The parameter that has the upper byte of the number.
    upper: Option<usize>,
}

fn one() -> f64 {
    1.0
}

impl NumberText {
    fn text(&self, value: u8, params: [u8; 4]) -> String {
        let upper = self.upper.map_or(0, |p| params[p - 1]);
        let value = u32::from(u16::from_be_bytes([upper, value]));
        let special = match value {
            0 => self.zero.as_ref(),
            1 => self.one.as_ref(),
            _ => None,
        };
        special.cloned().unwrap_or_else(|| {
            let number = f64::from(value) * self.scale + self.offset;
            self.text.replace("{}", &number.round().to_string())
        })
    }
}

impl Condition {
    fn holds(&self, params: [u8; 4]) -> bool {
        let value = params[self.parameter - 1];
        (self.is.is_empty() || self.is.contains(&value)) && !self.is_not.contains(&value)
    }
}

impl Field {
    fn value(&self, params: [u8; 4], parameter: usize) -> u8 {
        (params[parameter - 1] & self.mask) >> self.mask.trailing_zeros()
    }

    fn applies(&self, params: [u8; 4]) -> bool {
        self.when.as_ref().is_none_or(|when| when.holds(params))
    }

    fn choice(&self, value: u8) -> Option<&Choice> {
        match &self.meaning {
            FieldMeaning::Values { list, others } => {
                list.get(usize::from(value)).or(others.as_ref())
            }
            _ => None,
        }
    }

    /// The first value after the list stands for all others.
    fn choices(&self) -> Vec<(u16, &str)> {
        let FieldMeaning::Values { list, others } = &self.meaning else {
            return Vec::new();
        };
        let limit = u16::from(self.mask >> self.mask.trailing_zeros());
        let others = others
            .iter()
            .filter(|others| list.iter().all(|c| c.text() != others.text()));
        let texts = list.iter().chain(others).map(Choice::text);
        (0..=limit).zip(texts).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterMeaning {
    pub name: &'static str,
    pub text: String,
    pub is_known: bool,
    pub fields: Vec<ParameterField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParameterControl {
    Choice(Vec<(u16, &'static str)>),
    Flag,
    Number,
}

/// A part of a parameter that can be edited by its meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterField {
    pub name: &'static str,
    pub text: Option<String>,
    pub control: ParameterControl,
    parameter: usize,
    mask: u8,
    upper: Option<usize>,
}

impl ParameterField {
    /// A parameter, counted from 1, whose values are not known.
    pub fn plain(parameter: usize) -> Self {
        Self {
            name: "",
            text: None,
            control: ParameterControl::Number,
            parameter,
            mask: whole_byte(),
            upper: None,
        }
    }

    pub fn limit(&self) -> u16 {
        let lower = self.mask >> self.mask.trailing_zeros();
        u16::from_be_bytes([self.upper.map_or(0, |_| 0xFF), lower])
    }

    pub fn value(&self, params: [u8; 4]) -> u16 {
        let lower = (params[self.parameter - 1] & self.mask) >> self.mask.trailing_zeros();
        u16::from_be_bytes([self.upper.map_or(0, |p| params[p - 1]), lower])
    }

    /// Keeps the bits of the parameter that belong to other fields.
    pub fn set(&self, params: &mut [u8; 4], value: u16) {
        let [upper, lower] = value.min(self.limit()).to_be_bytes();
        let stored = &mut params[self.parameter - 1];
        *stored = *stored & !self.mask | lower << self.mask.trailing_zeros();
        if let Some(parameter) = self.upper {
            params[parameter - 1] = upper;
        }
    }

    pub fn parameters(&self) -> impl Iterator<Item = usize> {
        [Some(self.parameter), self.upper].into_iter().flatten()
    }
}

impl RomSession {
    /// What the parameters of an object mean, as the game reads them.
    pub fn parameter_meanings(
        &self,
        object: &LevelObject,
        area_id: u8,
    ) -> [Option<ParameterMeaning>; 4] {
        let mut data = *object.data();
        data.behavior_params = object.game_params();
        self.meanings_of(&data, area_id)
    }

    fn meanings_of(&self, data: &ObjectData, area_id: u8) -> [Option<ParameterMeaning>; 4] {
        let entries = self
            .known_object(data.behavior)
            .and_then(|known| TABLE.get(known.name.as_deref()?));
        let engine = if self.is_decomp() {
            Engine::Decomp
        } else {
            Engine::Retail
        };
        [1, 2, 3, 4].map(|parameter| {
            let entry = entries?
                .iter()
                .find(|e| e.parameter == parameter && e.engine.is_none_or(|e| e == engine))?;
            self.meaning(entry, data.behavior_params, area_id)
        })
    }

    fn meaning(
        &self,
        entry: &'static Entry,
        params: [u8; 4],
        area_id: u8,
    ) -> Option<ParameterMeaning> {
        let fields: Vec<_> = entry
            .fields
            .iter()
            .filter(|f| f.applies(params))
            .map(|f| self.parameter_field(entry, f, params, area_id))
            .collect();
        let texts: Vec<_> = fields
            .iter()
            .filter(|f| f.control != ParameterControl::Flag || f.value(params) != 0)
            .map(|f| f.text.as_deref().unwrap_or(UNKNOWN_VALUE))
            .collect();
        let text = texts.join(", ");
        (!text.is_empty()).then(|| ParameterMeaning {
            name: &entry.name,
            text,
            is_known: fields.iter().all(|f| f.text.is_some()),
            fields,
        })
    }

    fn parameter_field(
        &self,
        entry: &'static Entry,
        field: &'static Field,
        params: [u8; 4],
        area_id: u8,
    ) -> ParameterField {
        let value = field.value(params, entry.parameter);
        let text = match &field.meaning {
            FieldMeaning::Values { .. } => field.choice(value).map(|c| c.text().to_string()),
            FieldMeaning::Flag(text) => Some(text.clone()),
            FieldMeaning::Number(number) => Some(number.text(value, params)),
            FieldMeaning::Bits { none, .. } if value == 0 => Some(none.clone()),
            FieldMeaning::Bits { text, .. } => {
                let bits = (0..8).filter(|bit| value >> bit & 1 != 0);
                let bits: Vec<_> = bits.map(|bit| (bit + 1).to_string()).collect();
                Some(text.replace("{}", &bits.join(", ")))
            }
            FieldMeaning::Goombas => Some(format!("{} Goombas", goombas_left(value << 2, 0))),
            FieldMeaning::WarpTo | FieldMeaning::WarpHere => {
                let leaves = matches!(field.meaning, FieldMeaning::WarpTo);
                self.warp_text(value, area_id, leaves)
            }
        };
        let control = match &field.meaning {
            FieldMeaning::Values { .. } => ParameterControl::Choice(field.choices()),
            FieldMeaning::Flag(_) => ParameterControl::Flag,
            _ => ParameterControl::Number,
        };
        ParameterField {
            name: field.name.as_ref().unwrap_or(&entry.name),
            text,
            control,
            parameter: entry.parameter,
            mask: field.mask,
            upper: match &field.meaning {
                FieldMeaning::Number(number) => number.upper,
                _ => None,
            },
        }
    }

    fn warp_text(&self, id: u8, area_id: u8, leaves: bool) -> Option<String> {
        let warps = self.list_warps(area_id).ok()?;
        let warp = warps.iter().find_map(|entry| match entry.warp {
            LevelWarp::Normal(warp) if warp.from_id == id => Some(warp),
            _ => None,
        });
        Some(match warp {
            None => format!("No warp 0x{id:02X} in this area"),
            Some(_) if !leaves => format!("Arrival of warp 0x{id:02X}"),
            Some(warp) => {
                let level = self.warp_target(warp.to_level);
                let (area, to) = (warp.to_area, warp.to_warp_id);
                format!("To {level}, area {area}, warp 0x{to:02X}")
            }
        })
    }
}

impl LevelObject {
    /// The parameters that the object has in the game. Special presets store how they are placed and a default instead.
    pub fn game_params(&self) -> [u8; 4] {
        let stored = self.data().behavior_params;
        match self {
            Self::Special(special) => match (special.length, stored) {
                (12, _) => stored,
                (10, [placement, default, ..]) if placement != SPECIAL_WITHOUT_PARAMETERS => {
                    [default, 0, 0, 0]
                }
                _ => [0; 4],
            },
            _ => stored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coins::{CoinContext, CoinRule};
    use crate::object_table::KnownObject;

    fn entries() -> impl Iterator<Item = (&'static KnownObject, &'static Entry)> {
        TABLE.iter().flat_map(|(name, entries)| {
            let known = KnownObject::named(name).unwrap_or_else(|| panic!("{name} is not known"));
            entries.iter().map(move |entry| (known, *entry))
        })
    }

    #[test]
    fn the_table_is_consistent() {
        for (known, entry) in entries() {
            assert!((1..=4).contains(&entry.parameter), "{known:?}");
            assert!(!entry.name.is_empty() && !entry.fields.is_empty());
            for field in &entry.fields {
                assert!(field.mask != 0);
                let limit = field.mask >> field.mask.trailing_zeros();
                if let FieldMeaning::Values { list, .. } = &field.meaning {
                    assert!(list.len() <= usize::from(limit) + 1, "{known:?}");
                }
            }
        }
    }

    #[test]
    fn fields_change_only_their_own_bits() {
        let field = |mask, upper| ParameterField {
            mask,
            upper,
            ..ParameterField::plain(2)
        };
        let mut params = [1, 0x13, 3, 4];
        let shape = field(0x07, None);
        assert_eq!((shape.value(params), shape.limit()), (3, 7));
        shape.set(&mut params, 4);
        assert_eq!(params, [1, 0x14, 3, 4]);
        let flying = field(0x10, None);
        flying.set(&mut params, 0);
        assert_eq!((params, flying.limit()), ([1, 0x04, 3, 4], 1));
        let height = field(0xFF, Some(1));
        assert_eq!((height.value(params), height.limit()), (0x104, 0xFFFF));
        height.set(&mut params, 0x0234);
        assert_eq!(params, [2, 0x34, 3, 4]);
    }

    #[test]
    fn every_choice_selects_its_own_text() {
        for (known, entry) in entries() {
            for field in &entry.fields {
                for (value, text) in field.choices() {
                    let choice = field.choice(value as u8).map(Choice::text);
                    assert_eq!(choice, Some(text), "{known:?}");
                }
            }
        }
    }

    #[test]
    fn the_coin_counter_agrees_with_every_value() {
        let mut compared = 0;
        for (known, entry) in entries() {
            let engines = [Engine::Retail, Engine::Decomp];
            for engine in engines.map(|e| entry.engine.unwrap_or(e)) {
                for value in 0..=0xFF {
                    let mut params = [0; 4];
                    params[entry.parameter - 1] = value;
                    let coins = entry
                        .fields
                        .iter()
                        .filter(|f| f.applies(params))
                        .find_map(|f| match f.choice(f.value(params, entry.parameter))? {
                            Choice::Coins { coins, .. } => Some(*coins),
                            Choice::Text(_) => None,
                        });
                    let Some(coins) = coins else { continue };
                    let context = CoinContext {
                        level_id: 0x09,
                        is_decomp: engine == Engine::Decomp,
                    };
                    let counted = known.coins.map(|rule| rule.value(params, context));
                    assert_eq!(counted, Some(coins), "{known:?} {params:?}");
                    compared += 1;
                }
            }
        }
        assert!(compared > 4000, "{compared}");
    }

    #[test]
    fn rules_for_coins_have_meanings() {
        let without: Vec<_> = KnownObject::all()
            .filter(|known| matches!(known.coins, Some(CoinRule::Kind(_))))
            .filter_map(|known| known.name.as_deref())
            .filter(|name| !TABLE.contains_key(*name))
            .collect();
        assert_eq!(without, ["bhvCoinInsideBoo"]);
    }
}
