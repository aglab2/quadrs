pub use crate::cases::{hex, sha1_hex};
pub use quad64_sm64::export::{hex_bytes, hex8, line, render};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::Value;

pub type Failure = Box<dyn std::error::Error>;
pub type Rows = Vec<String>;
pub type Sections = Result<Vec<(&'static str, Rows)>, Failure>;

pub struct Row(pub Vec<(&'static str, Value)>);

impl Serialize for Row {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in &self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

macro_rules! row {
    ($($name:literal: $value:expr),+ $(,)?) => {
        $crate::format::line(&$crate::format::Row(vec![
            $(($name, serde_json::json!($value))),+
        ]))
    };
}
pub(crate) use row;

pub fn hex2(value: impl Into<u32>) -> String {
    format!("{:02X}", value.into())
}

pub fn text_sha1(text: &str) -> String {
    sha1_hex(text.as_bytes())
}

pub fn lines_sha1(lines: &[String]) -> String {
    text_sha1(&lines.iter().map(|l| format!("{l}\n")).collect::<String>())
}
