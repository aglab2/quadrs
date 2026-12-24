use std::fmt::Write as _;

#[derive(Debug, Clone, Copy)]
pub enum Field {
    Byte,
    Half,
    Word,
    Pair12,
}

use Field::{Byte as B, Half as H, Word as W};

pub type Layout = &'static [Field];

pub(crate) const HALF: &[Layout] = &[&[B, B, H]];
pub(crate) const WORD: &[Layout] = &[&[B, B, B, B, W]];
pub(crate) const TWO_WORDS: &[Layout] = &[&[B, B, B, B, W, W]];
pub(crate) const HALF_AND_WORD: &[Layout] = &[&[B, B, H, W]];

/// How a command looks in a script dump. The first layout is used if none has the length of the command.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Listing {
    pub indent: i8,
    pub layouts: &'static [Layout],
}

impl Listing {
    pub const PLAIN: Self = Self {
        indent: 0,
        layouts: &[],
    };
}

impl Field {
    fn size(self) -> usize {
        match self {
            Self::Byte => 1,
            Self::Half => 2,
            Self::Pair12 => 3,
            Self::Word => 4,
        }
    }
}

fn size(layout: Layout) -> usize {
    layout.iter().map(|f| f.size()).sum()
}

pub(crate) fn plain_bytes(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02X} ");
        out
    })
}

fn grouped(layout: Layout, mut bytes: &[u8]) -> Option<String> {
    let mut out = String::new();
    for field in layout {
        let (value, rest) = bytes.split_at_checked(field.size())?;
        let value = value.iter().fold(0, |v, b| v << 8 | u32::from(*b));
        let _ = match field {
            Field::Pair12 => write!(out, "{:03X} {:03X} ", value >> 12, value & 0xFFF),
            _ => write!(out, "{value:0width$X} ", width = 2 * field.size()),
        };
        bytes = rest;
    }
    Some(out)
}

/// Drops the bytes after the layout, like the original editor.
pub(crate) fn group_bytes(layouts: &[Layout], bytes: &[u8]) -> String {
    let exact = layouts.iter().find(|l| size(l) == bytes.len());
    exact
        .or(layouts.first())
        .and_then(|layout| grouped(layout, bytes))
        .unwrap_or_else(|| plain_bytes(bytes))
}

pub(crate) fn group_bytes_losslessly(layouts: &[Layout], bytes: &[u8]) -> String {
    let exact = layouts.iter().find(|l| size(l) == bytes.len());
    exact
        .and_then(|layout| grouped(layout, bytes))
        .unwrap_or_else(|| plain_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_grouped_by_the_layout_of_their_length() {
        let layouts: &[Layout] = &[&[B, H], &[B, H, W], &[B, Field::Pair12]];
        for (bytes, lossy, lossless) in [
            (&[1, 2, 3][..], "01 0203 ", "01 0203 "),
            (&[1, 2, 3, 4], "01 020 304 ", "01 020 304 "),
            (&[1, 2, 3, 4, 5], "01 0203 ", "01 02 03 04 05 "),
            (
                &[1, 2, 3, 4, 5, 6, 7],
                "01 0203 04050607 ",
                "01 0203 04050607 ",
            ),
            (&[1, 2], "01 02 ", "01 02 "),
        ] {
            assert_eq!(group_bytes(layouts, bytes), lossy);
            assert_eq!(group_bytes_losslessly(layouts, bytes), lossless);
        }
        assert_eq!(group_bytes(&[], &[0xAB]), "AB ");
    }
}
