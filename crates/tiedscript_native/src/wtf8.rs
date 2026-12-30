/// Rust strings cannot store lone UTF-16 surrogates, but JavaScript strings can
/// (for example via `"\u{D800}"`, which the TypeScript implementation accepts).
/// Internally we represent a lone surrogate code unit with an escape pair:
/// `ESCAPE` followed by `MARKER_START + (unit - 0xD800)`. A literal `ESCAPE`
/// character is stored as two consecutive `ESCAPE` characters, which keeps the
/// encoding injective.

pub const ESCAPE: char = '\u{E000}';
pub const MARKER_START: char = '\u{E001}';
pub const MARKER_END: char = '\u{E800}';

pub fn push_char(out: &mut String, character: char) {
    if character == ESCAPE {
        out.push(ESCAPE);
        out.push(ESCAPE);
    } else {
        out.push(character);
    }
}

pub fn push_code_point(out: &mut String, code_point: u32) {
    if (0xD800..=0xDFFF).contains(&code_point) {
        out.push(ESCAPE);
        let marker = char::from_u32(MARKER_START as u32 + (code_point - 0xD800))
            .expect("surrogate marker must be a valid scalar");
        out.push(marker);
    } else if let Some(character) = char::from_u32(code_point) {
        push_char(out, character);
    }
}

pub fn push_unit(out: &mut String, unit: u16) {
    if (0xD800..=0xDFFF).contains(&(unit as u32)) {
        push_code_point(out, unit as u32);
    } else if let Some(character) = char::from_u32(unit as u32) {
        push_char(out, character);
    } else {
        push_char(out, '\u{FFFD}');
    }
}

/// Converts the internal marker encoding inside a JSON (or JS string literal)
/// fragment into lone-surrogate `\udxxx` escapes that JSON.parse / JavaScript
/// accept as UTF-16 code units.
pub fn escape_marks_for_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character != ESCAPE {
            out.push(character);
            continue;
        }
        match chars.peek().copied() {
            Some(next) if next == ESCAPE => {
                chars.next();
                out.push(ESCAPE);
            }
            Some(next) if (MARKER_START..=MARKER_END).contains(&next) => {
                chars.next();
                let offset = next as u32 - MARKER_START as u32;
                let unit = 0xD800 + offset;
                out.push_str(&format!("\\u{unit:04x}"));
            }
            _ => out.push(character),
        }
    }
    out
}

#[cfg(any(feature = "napi-binding", test))]
fn hex_value(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some((byte - b'0') as u32),
        b'a'..=b'f' => Some((byte - b'a' + 10) as u32),
        b'A'..=b'F' => Some((byte - b'A' + 10) as u32),
        _ => None,
    }
}

#[cfg(any(feature = "napi-binding", test))]
fn parse_hex4(bytes: &[u8], start: usize) -> Option<u32> {
    if start + 4 > bytes.len() {
        return None;
    }
    let mut value = 0u32;
    for index in 0..4 {
        value = value * 16 + hex_value(bytes[start + index])?;
    }
    Some(value)
}

/// Rewrites lone `\udxxx` escapes in JSON text into internal marker sequences so
/// serde_json (which requires valid Unicode scalar values) can decode tokens
/// produced by `JSON.stringify` on the JavaScript side. Surrogate pairs are
/// left alone because serde_json can decode them into a normal scalar.
#[cfg(any(feature = "napi-binding", test))]
pub fn decode_json_surrogates(json: &str) -> String {
    let bytes = json.as_bytes();
    let mut out = String::with_capacity(json.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'\\' || index + 1 >= bytes.len() {
            let character = json[index..].chars().next().unwrap();
            out.push(character);
            index += character.len_utf8();
            continue;
        }
        let next = bytes[index + 1];
        if next == b'\\' {
            out.push_str("\\\\");
            index += 2;
            continue;
        }
        if next != b'u' {
            let character = json[index..].chars().next().unwrap();
            out.push(character);
            index += character.len_utf8();
            continue;
        }
        let Some(unit) = parse_hex4(bytes, index + 2) else {
            out.push_str("\\u");
            index += 2;
            continue;
        };
        if (0xD800..=0xDBFF).contains(&unit) {
            let paired = index + 12 <= bytes.len()
                && bytes[index + 6] == b'\\'
                && bytes[index + 7] == b'u'
                && parse_hex4(bytes, index + 8)
                    .is_some_and(|low| (0xDC00..=0xDFFF).contains(&low));
            if paired {
                out.push_str(&json[index..index + 12]);
                index += 12;
                continue;
            }
            out.push(ESCAPE);
            out.push(
                char::from_u32(MARKER_START as u32 + (unit - 0xD800))
                    .expect("surrogate marker must be a valid scalar"),
            );
            index += 6;
            continue;
        }
        if (0xDC00..=0xDFFF).contains(&unit) {
            out.push(ESCAPE);
            out.push(
                char::from_u32(MARKER_START as u32 + (unit - 0xD800))
                    .expect("surrogate marker must be a valid scalar"),
            );
            index += 6;
            continue;
        }
        out.push_str(&json[index..index + 6]);
        index += 6;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_lone_surrogates_and_escape_characters() {
        let mut encoded = String::new();
        push_code_point(&mut encoded, 0xD800);
        push_char(&mut encoded, ESCAPE);
        push_code_point(&mut encoded, 0xDFFF);
        push_char(&mut encoded, 'a');
        let mut expected = String::from("\\ud800");
        expected.push(ESCAPE);
        expected.push_str("\\udfff");
        expected.push('a');
        assert_eq!(escape_marks_for_json(&encoded), expected);
    }

    #[test]
    fn decodes_lone_surrogate_json_escapes_but_not_pairs_or_backslashes() {
        let decoded = decode_json_surrogates(r#""\ud800 \ud83d\ude00 \\ud800""#);
        assert!(decoded.contains(ESCAPE));
        assert!(decoded.contains(r"\ud83d\ude00"));
        assert!(decoded.contains(r"\\ud800"));
        let parsed: String =
            serde_json::from_str(&decoded).expect("normalized JSON should parse");
        assert!(parsed.contains(ESCAPE));
        assert!(parsed.contains('\u{1F600}'));
        assert!(parsed.contains("\\ud800"));
    }
}
