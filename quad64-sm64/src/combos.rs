use crate::rom::RomRegion;
use quad64_core::{Quad64CoreError, Result};
use serde::Serialize;
use serde_json::{Map, Value};
use std::path::Path;

pub const UNDEFINED_BEHAVIOR: &str = "Undefined Behavior";
pub const BEHAVIOR_NAMES_FILE: &str = "BehaviorNames.json";

const BEHAVIOR_NAMES_JSON: &str = include_str!("../data/BehaviorNames.json");
const COMBOS_NA_JSON: &str = include_str!("../data/ObjectCombos_NA.json");
const COMBOS_EU_JSON: &str = include_str!("../data/ObjectCombos_EU.json");
const COMBOS_JP_JSON: &str = include_str!("../data/ObjectCombos_JP.json");
const COMBOS_JS_JSON: &str = include_str!("../data/ObjectCombos_JS.json");
const COMBOS_IQ_JSON: &str = include_str!("../data/ObjectCombos_IQ.json");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BehaviorNameEntry {
    pub name: String,
    pub behavior: u32,
    pub evidence: Option<String>,
}

impl BehaviorNameEntry {
    pub fn is_guess(&self) -> bool {
        self.evidence.is_some()
    }

    pub fn label(&self) -> String {
        let mark = if self.is_guess() { "?" } else { "" };
        format!("{}{mark}", self.name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BehaviorNames {
    entries: Vec<BehaviorNameEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectCombo {
    pub name: String,
    pub model_id: u16,
    pub model_address: u32,
    pub behavior: u32,
    pub behavior_name: String,
    pub bp_names: [Option<String>; 4],
    pub bp_descriptions: [Option<String>; 4],
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectCombos {
    entries: Vec<ObjectCombo>,
}

pub fn object_combos_file_name(region: RomRegion) -> &'static str {
    match region {
        RomRegion::NorthAmerica => "ObjectCombos_NA.json",
        RomRegion::Europe => "ObjectCombos_EU.json",
        RomRegion::Japan => "ObjectCombos_JP.json",
        RomRegion::JapanShindou => "ObjectCombos_JS.json",
        RomRegion::IQue => "ObjectCombos_IQ.json",
    }
}

pub fn behavior_names_file_name(_region: RomRegion) -> &'static str {
    BEHAVIOR_NAMES_FILE
}

fn bundled_combos_json(region: RomRegion) -> &'static str {
    match region {
        RomRegion::NorthAmerica => COMBOS_NA_JSON,
        RomRegion::Europe => COMBOS_EU_JSON,
        RomRegion::Japan => COMBOS_JP_JSON,
        RomRegion::JapanShindou => COMBOS_JS_JSON,
        RomRegion::IQue => COMBOS_IQ_JSON,
    }
}

fn parse_number<T>(
    s: &str,
    hex: fn(&str) -> std::result::Result<T, std::num::ParseIntError>,
    dec: fn(&str) -> std::result::Result<T, std::num::ParseIntError>,
) -> Result<T> {
    let parsed = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix('$')) {
        hex(h.trim())
    } else {
        dec(s.trim())
    };
    parsed.map_err(|e| Quad64CoreError::InvalidData(format!("invalid number {s:?}: {e}")))
}

fn parse_u32(s: &str) -> Result<u32> {
    parse_number(s, |h| u32::from_str_radix(h, 16), |d| d.parse())
}

fn parse_u16(s: &str) -> Result<u16> {
    parse_number(s, |h| u16::from_str_radix(h, 16), |d| d.parse())
}

fn token_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

fn entries_of<'a>(root: &'a Value, key: &str) -> Result<Vec<&'a Map<String, Value>>> {
    let Some(array) = root.get(key) else {
        return Ok(Vec::new());
    };
    array
        .as_array()
        .ok_or_else(|| Quad64CoreError::InvalidData(format!("{key} is not an array")))?
        .iter()
        .map(|v| {
            v.as_object().ok_or_else(|| {
                Quad64CoreError::InvalidData(format!("{key} entry is not an object"))
            })
        })
        .collect()
}

fn parse_root(json: &str) -> Result<Value> {
    Ok(serde_json::from_str(json.trim_start_matches('\u{feff}'))?)
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl FromIterator<BehaviorNameEntry> for BehaviorNames {
    fn from_iter<I: IntoIterator<Item = BehaviorNameEntry>>(entries: I) -> Self {
        Self {
            entries: entries.into_iter().collect(),
        }
    }
}

impl BehaviorNames {
    pub fn bundled() -> Self {
        Self::from_json_str(BEHAVIOR_NAMES_JSON).expect("bundled BehaviorNames.json is valid")
    }

    pub fn from_json_str(json: &str) -> Result<Self> {
        let root = parse_root(json)?;
        let mut entries = Vec::new();
        for e in entries_of(&root, "BehaviorNames")? {
            if let (Some(name), Some(behavior)) = (e.get("Name"), e.get("Behavior")) {
                entries.push(BehaviorNameEntry {
                    name: token_string(name),
                    behavior: parse_u32(&token_string(behavior))?,
                    evidence: None,
                });
            }
        }
        Ok(Self { entries })
    }

    pub fn from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        match read_optional(path.as_ref())? {
            Some(s) => Self::from_json_str(&s),
            None => Ok(Self::default()),
        }
    }

    pub fn entries(&self) -> &[BehaviorNameEntry] {
        &self.entries
    }

    pub fn get(&self, behavior: u32) -> Option<&BehaviorNameEntry> {
        self.entries.iter().find(|e| e.behavior == behavior)
    }

    pub fn name(&self, behavior: u32) -> Option<&str> {
        self.get(behavior).map(|e| e.name.as_str())
    }

    pub fn name_or_undefined(&self, behavior: u32) -> &str {
        self.name(behavior).unwrap_or(UNDEFINED_BEHAVIOR)
    }
}

impl ObjectCombos {
    pub fn bundled(region: RomRegion, names: &BehaviorNames) -> Self {
        Self::from_json_str(bundled_combos_json(region), names)
            .expect("bundled ObjectCombos json is valid")
    }

    pub fn from_json_str(json: &str, names: &BehaviorNames) -> Result<Self> {
        let root = parse_root(json)?;
        let mut entries = Vec::new();
        for e in entries_of(&root, "ObjectCombos")? {
            let (Some(name), Some(model_id), Some(model_address), Some(behavior)) = (
                e.get("Name"),
                e.get("ModelID"),
                e.get("ModelAddress"),
                e.get("Behavior"),
            ) else {
                continue;
            };
            let behavior = parse_u32(&token_string(behavior))?;
            let opt = |k: &str| e.get(k).map(token_string);
            entries.push(ObjectCombo {
                name: token_string(name),
                model_id: parse_u16(&token_string(model_id))?,
                model_address: parse_u32(&token_string(model_address))?,
                behavior,
                behavior_name: names.name_or_undefined(behavior).to_string(),
                bp_names: [
                    opt("BP1_NAME"),
                    opt("BP2_NAME"),
                    opt("BP3_NAME"),
                    opt("BP4_NAME"),
                ],
                bp_descriptions: [
                    opt("BP1_DESCRIPTION"),
                    opt("BP2_DESCRIPTION"),
                    opt("BP3_DESCRIPTION"),
                    opt("BP4_DESCRIPTION"),
                ],
            });
        }
        Ok(Self { entries })
    }

    pub fn from_path<P: AsRef<Path>>(path: P, names: &BehaviorNames) -> Result<Self> {
        match read_optional(path.as_ref())? {
            Some(s) => Self::from_json_str(&s, names),
            None => Ok(Self::default()),
        }
    }

    pub fn from_data_dir<P: AsRef<Path>>(
        dir: P,
        region: RomRegion,
        names: &BehaviorNames,
    ) -> Result<Self> {
        Self::from_path(dir.as_ref().join(object_combos_file_name(region)), names)
    }

    pub fn entries(&self) -> &[ObjectCombo] {
        &self.entries
    }

    pub fn by_behavior(&self, behavior: u32) -> impl Iterator<Item = &ObjectCombo> {
        self.entries.iter().filter(move |c| c.behavior == behavior)
    }

    pub fn by_model(
        &self,
        model_id: u16,
        model_address: u32,
    ) -> impl Iterator<Item = &ObjectCombo> {
        self.entries
            .iter()
            .filter(move |c| c.model_id == model_id && c.model_address == model_address)
    }

    pub fn without_model(&self) -> impl Iterator<Item = &ObjectCombo> {
        self.entries.iter().filter(|c| c.model_id == 0)
    }

    pub fn find(&self, model_id: u16, model_address: u32, behavior: u32) -> Option<&ObjectCombo> {
        self.entries.iter().find(|c| {
            c.model_id == model_id && c.behavior == behavior && c.model_address == model_address
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct ComboRow<'a> {
    name: &'a str,
    #[serde(rename = "ModelID")]
    model_id: String,
    model_address: String,
    behavior: String,
    #[serde(flatten)]
    params: std::collections::BTreeMap<String, &'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct ComboFile<'a> {
    object_combos: Vec<ComboRow<'a>>,
}

impl ObjectCombos {
    pub fn rename(
        &mut self,
        names: &BehaviorNames,
        model_id: u16,
        model_address: u32,
        behavior: u32,
        name: &str,
    ) {
        let found = self.entries.iter_mut().find(|c| {
            c.model_id == model_id && c.model_address == model_address && c.behavior == behavior
        });
        match found {
            Some(combo) => combo.name = name.into(),
            None => self.entries.push(ObjectCombo {
                name: name.into(),
                model_id,
                model_address,
                behavior,
                behavior_name: names.name_or_undefined(behavior).into(),
                bp_names: Default::default(),
                bp_descriptions: Default::default(),
            }),
        }
    }

    pub fn to_json_string(&self) -> Result<String> {
        let mut entries: Vec<&ObjectCombo> = self.entries.iter().collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let rows = entries.into_iter().map(|c| {
            let texts = |list: &'_ [Option<String>; 4], suffix: &'static str| {
                list.iter()
                    .enumerate()
                    .filter_map(|(i, t)| Some((format!("BP{}_{suffix}", i + 1), t.clone()?)))
                    .collect::<Vec<_>>()
            };
            (
                c,
                texts(&c.bp_names, "NAME"),
                texts(&c.bp_descriptions, "DESCRIPTION"),
            )
        });
        let rows: Vec<_> = rows.collect();
        let object_combos = rows
            .iter()
            .map(|(c, names, descriptions)| ComboRow {
                name: &c.name,
                model_id: format!("0x{:02X}", c.model_id),
                model_address: format!("0x{:08X}", c.model_address),
                behavior: format!("0x{:08X}", c.behavior),
                params: names
                    .iter()
                    .chain(descriptions)
                    .map(|(k, v)| (k.clone(), v.as_str()))
                    .collect(),
            })
            .collect();
        Ok(serde_json::to_string_pretty(&ComboFile { object_combos })?)
    }
}

pub fn undefined_combo_name(model_id: u16, behavior: u32) -> String {
    format!("Undefined Combo (0x{model_id:02X}, 0x{behavior:08X})")
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGIONS: [RomRegion; 5] = [
        RomRegion::NorthAmerica,
        RomRegion::Europe,
        RomRegion::Japan,
        RomRegion::JapanShindou,
        RomRegion::IQue,
    ];

    #[test]
    fn behavior_names_lookup() {
        let names = BehaviorNames::bundled();
        assert_eq!(names.entries().len(), 518);
        assert_eq!(names.name(0x1300_0000), Some("Sliding star door"));
        assert_eq!(names.name(0x1300_00AC), Some("Mr. I particle"));
        assert_eq!(names.name_or_undefined(0x13FF_FFFC), UNDEFINED_BEHAVIOR);
    }

    #[test]
    fn region_file_selection() {
        assert_eq!(
            object_combos_file_name(RomRegion::NorthAmerica),
            "ObjectCombos_NA.json"
        );
        assert_eq!(
            object_combos_file_name(RomRegion::Europe),
            "ObjectCombos_EU.json"
        );
        assert_eq!(
            object_combos_file_name(RomRegion::Japan),
            "ObjectCombos_JP.json"
        );
        assert_eq!(
            object_combos_file_name(RomRegion::JapanShindou),
            "ObjectCombos_JS.json"
        );
        assert_eq!(
            object_combos_file_name(RomRegion::IQue),
            "ObjectCombos_IQ.json"
        );
    }

    #[test]
    fn combo_lookup_in_every_region() {
        let names = BehaviorNames::bundled();
        for region in REGIONS {
            let combos = ObjectCombos::bundled(region, &names);
            assert!(!combos.entries().is_empty(), "{region:?}");
            let box_combo = combos.by_behavior(0x1300_2250).next().expect("[!] Box");
            assert_eq!(box_combo.name, "[!] Box", "{region:?}");
            assert_eq!(box_combo.model_id, 0x89);
            assert_eq!(box_combo.behavior_name, "[!] Box");
            assert_eq!(box_combo.bp_names[0].as_deref(), Some("Star #"));
            assert_eq!(box_combo.bp_names[2], None);
            assert_eq!(
                combos
                    .find(box_combo.model_id, box_combo.model_address, 0x1300_2250)
                    .map(|c| c.name.as_str()),
                Some("[!] Box")
            );
            let goomba_behavior = if region == RomRegion::Japan {
                0x1300_470C
            } else {
                0x1300_472C
            };
            let goomba = combos.by_behavior(goomba_behavior).next().expect("Goomba");
            assert_eq!(goomba.name, "Goomba", "{region:?}");
            assert_eq!(goomba.model_id, 0xC0);
        }
        let na = ObjectCombos::bundled(RomRegion::NorthAmerica, &names);
        assert_eq!(na.entries().len(), 497);
        assert_eq!(na.entries()[0].name, "[!] Box");
        assert!(na.without_model().all(|c| c.model_id == 0));
        assert!(
            na.by_model(0xD4, 0x1600_0E84)
                .any(|c| c.name == "1-up Mushroom")
        );
    }

    #[test]
    fn parse_rules_match_original() {
        let names = BehaviorNames::from_json_str(
            r#"{"BehaviorNames":[{"Name":"a","Behavior":"$13000010"},{"Name":"b","Behavior":"42"},{"Name":"skip"}]}"#,
        )
        .unwrap();
        assert_eq!(names.entries().len(), 2);
        assert_eq!(names.name(0x1300_0010), Some("a"));
        assert_eq!(names.name(42), Some("b"));
        assert!(
            BehaviorNames::from_json_str(r#"{"BehaviorNames":[{"Name":"a","Behavior":"zz"}]}"#)
                .is_err()
        );
        assert!(
            BehaviorNames::from_json_str("{}")
                .unwrap()
                .entries()
                .is_empty()
        );
        assert!(
            BehaviorNames::from_path("/nonexistent/BehaviorNames.json")
                .unwrap()
                .entries()
                .is_empty()
        );
        assert_eq!(
            undefined_combo_name(0x54, 0x1300_472C),
            "Undefined Combo (0x54, 0x1300472C)"
        );
    }

    #[test]
    fn renaming_updates_adds_and_survives_the_json_file() {
        let names = BehaviorNames::bundled();
        let mut combos = ObjectCombos::bundled(RomRegion::NorthAmerica, &names);
        let count = combos.entries().len();
        let first = combos.entries()[0].clone();
        combos.rename(
            &names,
            first.model_id,
            first.model_address,
            first.behavior,
            "Renamed",
        );
        combos.rename(&names, 0xFE, 0x1234, 0x1300_0000, "Brand new");
        assert_eq!(combos.entries().len(), count + 1);
        let json = combos.to_json_string().unwrap();
        let mut sorted = combos.entries().to_vec();
        sorted.sort_by(|a, b| a.name.cmp(&b.name));
        let loaded = ObjectCombos::from_json_str(&json, &names).unwrap();
        assert_eq!(loaded.entries(), sorted);
        let renamed = loaded
            .find(first.model_id, first.model_address, first.behavior)
            .unwrap();
        assert_eq!(renamed.name, "Renamed");
        assert_eq!(renamed.bp_names, first.bp_names);
    }
}
