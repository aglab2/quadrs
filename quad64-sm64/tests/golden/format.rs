pub use crate::cases::{hex, sha1_hex};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::Value;
use serde_json::ser::Formatter;
use std::io::{self, Write};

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

struct Aligned;

impl Formatter for Aligned {
    fn write_i16<W: ?Sized + Write>(&mut self, w: &mut W, value: i16) -> io::Result<()> {
        write!(w, "{value:>6}")
    }

    fn write_i32<W: ?Sized + Write>(&mut self, w: &mut W, value: i32) -> io::Result<()> {
        write!(w, "{value:>6}")
    }

    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        w.write_all(if first { b"" } else { b", " })
    }

    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        w.write_all(if first { b"" } else { b", " })
    }

    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}

pub fn line(row: &impl Serialize) -> String {
    let mut out = Vec::new();
    row.serialize(&mut serde_json::Serializer::with_formatter(
        &mut out, Aligned,
    ))
    .unwrap();
    String::from_utf8(out).unwrap()
}

pub fn hex2(value: impl Into<u32>) -> String {
    format!("{:02X}", value.into())
}

pub fn hex8(value: u32) -> String {
    format!("{value:08X}")
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    let parts: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    parts.join(" ")
}

pub fn text_sha1(text: &str) -> String {
    sha1_hex(text.as_bytes())
}

pub fn lines_sha1(lines: &[String]) -> String {
    text_sha1(&lines.iter().map(|l| format!("{l}\n")).collect::<String>())
}

pub fn render(sections: &[(&'static str, Rows)]) -> String {
    let sections: Vec<String> = sections
        .iter()
        .map(|(name, rows)| format!("\"{name}\": [\n{}\n]", rows.join(",\n")))
        .collect();
    format!("{{\n{}\n}}\n", sections.join(",\n\n"))
}
