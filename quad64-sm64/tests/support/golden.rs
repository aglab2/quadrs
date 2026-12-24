use serde_json::Value;
use std::sync::LazyLock;

static US: LazyLock<Value> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ROMs/golden/us.json");
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap()
});

pub fn records(section: &str) -> &'static [Value] {
    US[section].as_array().unwrap()
}

pub fn find(section: &str, id: &str) -> Option<&'static Value> {
    records(section).iter().find(|r| r["id"] == id)
}

pub fn record(section: &str, id: &str) -> &'static Value {
    find(section, id).unwrap_or_else(|| panic!("no {id} in {section}"))
}

pub fn id(record: &Value) -> &str {
    text(record, "id")
}

pub fn text<'a>(record: &'a Value, field: &str) -> &'a str {
    record[field].as_str().unwrap()
}

pub fn address(record: &Value, field: &str) -> Option<u32> {
    Some(u32::from_str_radix(record[field].as_str()?, 16).unwrap())
}

pub fn commands(section: &str, prefix: &str) -> Vec<[&'static str; 3]> {
    let rows = records(section).iter();
    rows.filter(|r| id(r).starts_with(prefix) && r["error"].is_null())
        .map(|r| {
            let rom = r["rom"].as_str().unwrap_or("FFFFFFFF");
            [text(r, "seg"), rom, text(r, "bytes")]
        })
        .collect()
}
