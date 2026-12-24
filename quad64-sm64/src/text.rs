const END: u8 = 0xFF;
const DAKUTEN: u8 = 0xF0;
const HANDAKUTEN: u8 = 0xF1;
const HIRAGANA: &str =
    "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん";
const KATAKANA: &str =
    "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン";
const SMALL_HIRAGANA: &str = "ぇっゃゅょぁぃぅぉ";
const SMALL_KATAKANA: &str = "ェッャュョァィゥォ";
const ACCENTS: [(u8, &str); 9] = [
    (0x60, "àâä"),
    (0x64, "ÀÂÄ"),
    (0x70, "èêëéÈÊËÉ"),
    (0x80, "ùûü"),
    (0x84, "ÙÛÜ"),
    (0x91, "ôö"),
    (0x95, "ÔÖ"),
    (0xA1, "îï"),
    (0xEC, "ßÇç"),
];

const SMALL_WORDS: [&str; 13] = [
    "a", "an", "and", "as", "at", "by", "for", "in", "of", "on", "or", "the", "to",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Charset {
    Western,
    Japanese,
    Ascii,
}

fn at(characters: &str, first: u8, byte: u8) -> Option<char> {
    characters.chars().nth(byte.checked_sub(first)? as usize)
}

fn shared(byte: u8) -> Option<char> {
    Some(match byte {
        0x00..=0x09 => (b'0' + byte) as char,
        0x0A..=0x23 => (b'A' + byte - 0x0A) as char,
        0x24..=0x3D => (b'a' + byte - 0x24) as char,
        0x3E => '\'',
        0x3F => '.',
        0x6F => ',',
        0x9E | 0xFE => ' ',
        0xE1 => '(',
        0xE3 => ')',
        0xE4 => '+',
        0xE5 => '&',
        0xE6 => ':',
        0xF2 => '!',
        0xF3 => '%',
        0xF4 => '?',
        0xF7 => '~',
        0xF8 => '…',
        0xF9 => '$',
        0xFA => '★',
        0xFB => '×',
        0xFC => '・',
        0xFD => '☆',
        _ => return None,
    })
}

fn western(byte: u8) -> Option<char> {
    let accent = || ACCENTS.iter().find_map(|(first, c)| at(c, *first, byte));
    match byte {
        0x9F => Some('-'),
        0xD0 => Some('/'),
        0xF5 | 0xF6 => Some('"'),
        _ => shared(byte).or_else(accent),
    }
}

fn japanese(byte: u8) -> Option<char> {
    match byte {
        0x6E => Some('。'),
        0x9F => Some('ー'),
        0xF5 => Some('『'),
        0xF6 => Some('』'),
        _ => shared(byte)
            .or_else(|| at(HIRAGANA, 0x40, byte))
            .or_else(|| at(KATAKANA, 0x70, byte))
            .or_else(|| at(SMALL_HIRAGANA, 0xA0, byte))
            .or_else(|| at(SMALL_KATAKANA, 0xD0, byte)),
    }
}

/// Voiced kana follow the plain ones in Unicode.
fn voiced(byte: u8, offset: u32) -> Option<char> {
    char::from_u32(japanese(byte)? as u32 + offset)
}

pub(crate) fn decode_text(data: &[u8], charset: Charset) -> Option<String> {
    if charset == Charset::Ascii {
        let end = data.iter().position(|b| *b == 0)?;
        let text = std::str::from_utf8(&data[..end]).ok()?;
        return (!text.contains(char::is_control)).then(|| text.to_owned());
    }
    let end = data.iter().position(|b| *b == END)?;
    let mut bytes = data[..end].iter().copied();
    let mut text = String::new();
    while let Some(byte) = bytes.next() {
        match (charset, byte) {
            (Charset::Japanese, DAKUTEN) => text.push(voiced(bytes.next()?, 1)?),
            (Charset::Japanese, HANDAKUTEN) => text.push(voiced(bytes.next()?, 2)?),
            (Charset::Japanese, _) => text.push(japanese(byte)?),
            (_, 0xD1) => text.push_str("the"),
            (_, 0xD2) => text.push_str("you"),
            _ => text.push(western(byte)?),
        }
    }
    Some(text)
}

/// Names in capitals become titles, others are kept.
pub(crate) fn title_case(text: &str) -> String {
    if text.contains(char::is_lowercase) {
        return text.to_owned();
    }
    let is_letter = |c: char| c.is_alphabetic() || c == '\'';
    let mut title = String::new();
    let mut starts_phrase = true;
    for part in text.split_inclusive(|c| !is_letter(c)) {
        let word = part.trim_end_matches(|c| !is_letter(c)).to_lowercase();
        let separator = part.trim_start_matches(is_letter);
        let is_small = SMALL_WORDS.contains(&word.as_str()) && !starts_phrase;
        if is_small || word == "omb" && title.ends_with("Bob-") {
            title.push_str(&word);
        } else {
            let first = word.find(char::is_alphabetic).unwrap_or(0);
            let (quotes, letters) = word.split_at(first);
            let mut letters = letters.chars();
            title.push_str(quotes);
            title.extend(letters.next().into_iter().flat_map(char::to_uppercase));
            title.push_str(letters.as_str());
        }
        if !word.is_empty() {
            starts_phrase = false;
        }
        title.push_str(separator);
        starts_phrase |= title.ends_with([':', '!', '?', '(']) || title.ends_with(" -");
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_decoded_up_to_their_end() {
        let western = [0x01, 0x9E, 0x0B, 0x32, 0x9F, 0x73, 0xD1, 0x3E, 0xFF, 0x0A];
        assert_eq!(
            decode_text(&western, Charset::Western).as_deref(),
            Some("1 Bo-éthe'")
        );
        let japanese = [0x5E, 0xF0, 0x82, 0xF1, 0x5B, 0xD1, 0x9F, 0xFF];
        assert_eq!(
            decode_text(&japanese, Charset::Japanese).as_deref(),
            Some("まデぷッー")
        );
        assert_eq!(
            decode_text(b"City Escape\0x", Charset::Ascii).as_deref(),
            Some("City Escape")
        );
    }

    #[test]
    fn names_in_capitals_become_titles() {
        for title in [
            "1 Azure Abyss",
            "1 Bob-omb Battlefield",
            "2 Whomp's Fortress",
            "4 Cool, Cool Mountain",
            "11 Wet-Dry World",
            "12 Slip on a Banana Peel",
            "Bowser in the Dark World",
            "The Princess's Secret Slide",
            "Quantum Qube - The Tilted Side",
        ] {
            assert_eq!(title_case(&title.to_uppercase()), title);
        }
        for kept in [
            "City Escape",
            "Vs Bowser",
            "1 ボムへいの せんじょう",
            "8",
            "",
        ] {
            assert_eq!(title_case(kept), kept);
        }
    }

    #[test]
    fn other_data_is_no_text() {
        assert_eq!(decode_text(&[0x0A, 0xC8, 0xFF], Charset::Western), None);
        assert_eq!(decode_text(&[0x0A], Charset::Western), None);
        assert_eq!(decode_text(&[0xF0, 0xFF], Charset::Japanese), None);
        assert_eq!(decode_text(b"a\x02\0", Charset::Ascii), None);
        assert_eq!(decode_text(b"abc", Charset::Ascii), None);
    }
}
