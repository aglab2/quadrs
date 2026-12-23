use eframe::egui;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberFormat {
    #[default]
    Decimal,
    SignedHex,
    UnsignedHex,
}

impl NumberFormat {
    pub const ALL: [Self; 3] = [Self::Decimal, Self::SignedHex, Self::UnsignedHex];

    pub fn label(self) -> &'static str {
        match self {
            Self::Decimal => "No (Decimal Only)",
            Self::SignedHex => "Yes (Signed Hex)",
            Self::UnsignedHex => "Yes (Unsigned Hex)",
        }
    }
}

pub fn format_number(value: i64, bits: u32, format: NumberFormat) -> String {
    let width = bits as usize / 4;
    match format {
        NumberFormat::Decimal => value.to_string(),
        NumberFormat::SignedHex if value < 0 => format!("-0x{:0width$X}", -value),
        _ => format!("0x{:0width$X}", value & ((1i64 << bits) - 1)),
    }
}

pub fn parse_number(text: &str, bits: u32, range: &RangeInclusive<i64>) -> Option<i64> {
    let text = text.trim();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let hex = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
        .or_else(|| digits.strip_prefix('$'));
    let magnitude = match hex {
        Some(h) => i64::from_str_radix(h, 16).ok()?,
        None => digits.parse().ok()?,
    };
    let value = if negative { -magnitude } else { magnitude };
    if hex.is_some()
        && !negative
        && *range.start() < 0
        && value > *range.end()
        && value < 1i64 << bits
    {
        let wrapped = value - (1i64 << bits);
        return range.contains(&wrapped).then_some(wrapped);
    }
    range.contains(&value).then_some(value)
}

pub trait Number: Copy {
    const BITS: u32;
    const RANGE: RangeInclusive<i64>;
    fn get(self) -> i64;
    fn set(value: i64) -> Self;
}

macro_rules! number {
    ($($t:ty),*) => {$(
        impl Number for $t {
            const BITS: u32 = <$t>::BITS;
            const RANGE: RangeInclusive<i64> = <$t>::MIN as i64..=<$t>::MAX as i64;
            fn get(self) -> i64 {
                self as i64
            }
            fn set(value: i64) -> Self {
                value as $t
            }
        }
    )*};
}

number!(u8, i16, u16, i32, u32);

pub fn edit<T: Number>(ui: &mut egui::Ui, value: &mut T, format: NumberFormat) -> egui::Response {
    let mut v = value.get();
    let response = ui.add(
        egui::DragValue::new(&mut v)
            .range(T::RANGE)
            .update_while_editing(false)
            .custom_formatter(move |n, _| format_number(n as i64, T::BITS, format))
            .custom_parser(|s| parse_number(s, T::BITS, &T::RANGE).map(|n| n as f64)),
    );
    if response.changed() {
        *value = T::set(v);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_hex_number_type_converter() {
        use NumberFormat::*;
        assert_eq!(format_number(-5, 16, Decimal), "-5");
        assert_eq!(format_number(-5, 16, SignedHex), "-0x0005");
        assert_eq!(format_number(-5, 16, UnsignedHex), "0xFFFB");
        assert_eq!(format_number(0x1F, 8, SignedHex), "0x1F");
        assert_eq!(format_number(0x13001234, 32, UnsignedHex), "0x13001234");
    }

    #[test]
    fn parses_decimal_and_both_hex_prefixes() {
        let p = |s| parse_number(s, 16, &i16::RANGE);
        assert_eq!(p("-300"), Some(-300));
        assert_eq!(p("0x10"), Some(16));
        assert_eq!(p("$10"), Some(16));
        assert_eq!(p("0xFFFB"), Some(-5));
        assert_eq!(p("-0x0005"), Some(-5));
        assert_eq!(p("40000"), None);
        assert_eq!(p("0x12345"), None);
        assert_eq!(p("abc"), None);
        assert_eq!(parse_number("0x100", 8, &u8::RANGE), None);
        assert_eq!(
            parse_number("0xFFFFFFFF", 32, &u32::RANGE),
            Some(0xFFFF_FFFF)
        );
    }

    #[test]
    fn every_i16_round_trips_in_every_format() {
        for format in NumberFormat::ALL {
            for v in i16::MIN..=i16::MAX {
                let text = format_number(v as i64, 16, format);
                assert_eq!(parse_number(&text, 16, &i16::RANGE), Some(v as i64));
            }
        }
    }
}
