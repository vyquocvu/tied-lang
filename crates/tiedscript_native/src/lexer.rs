use crate::diagnostics::{make_error_notes, Diagnostic, Span};
use crate::wtf8;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TokenKind {
    #[serde(rename = "number")]
    Number,
    #[serde(rename = "string")]
    String,
    #[serde(rename = "noSubstitutionTemplate")]
    NoSubstitutionTemplate,
    #[serde(rename = "templateHead")]
    TemplateHead,
    #[serde(rename = "templateMiddle")]
    TemplateMiddle,
    #[serde(rename = "templateTail")]
    TemplateTail,
    #[serde(rename = "identifier")]
    Identifier,
    #[serde(rename = "eof")]
    Eof,
    #[serde(rename = "function")]
    Function,
    #[serde(rename = "let")]
    Let,
    #[serde(rename = "const")]
    Const,
    #[serde(rename = "return")]
    Return,
    #[serde(rename = "if")]
    If,
    #[serde(rename = "else")]
    Else,
    #[serde(rename = "while")]
    While,
    #[serde(rename = "for")]
    For,
    #[serde(rename = "break")]
    Break,
    #[serde(rename = "continue")]
    Continue,
    #[serde(rename = "match")]
    Match,
    #[serde(rename = "type")]
    Type,
    #[serde(rename = "enum")]
    Enum,
    #[serde(rename = "true")]
    True,
    #[serde(rename = "false")]
    False,
    #[serde(rename = "(")]
    LParen,
    #[serde(rename = ")")]
    RParen,
    #[serde(rename = "{")]
    LBrace,
    #[serde(rename = "}")]
    RBrace,
    #[serde(rename = "[")]
    LBracket,
    #[serde(rename = "]")]
    RBracket,
    #[serde(rename = ",")]
    Comma,
    #[serde(rename = ";")]
    Semicolon,
    #[serde(rename = ":")]
    Colon,
    #[serde(rename = ".")]
    Dot,
    #[serde(rename = "?")]
    Question,
    #[serde(rename = "??")]
    QuestionQuestion,
    #[serde(rename = "|>")]
    PipeGreater,
    #[serde(rename = "=>")]
    Arrow,
    #[serde(rename = "++")]
    PlusPlus,
    #[serde(rename = "--")]
    MinusMinus,
    #[serde(rename = "=")]
    Equal,
    #[serde(rename = "==")]
    EqualEqual,
    #[serde(rename = "!=")]
    BangEqual,
    #[serde(rename = "===")]
    EqualEqualEqual,
    #[serde(rename = "!==")]
    BangEqualEqual,
    #[serde(rename = "<")]
    Less,
    #[serde(rename = "<=")]
    LessEqual,
    #[serde(rename = ">")]
    Greater,
    #[serde(rename = ">=")]
    GreaterEqual,
    #[serde(rename = "+")]
    Plus,
    #[serde(rename = "-")]
    Minus,
    #[serde(rename = "*")]
    Star,
    #[serde(rename = "/")]
    Slash,
    #[serde(rename = "%")]
    Percent,
    #[serde(rename = "!")]
    Bang,
    #[serde(rename = "&&")]
    AndAnd,
    #[serde(rename = "||")]
    OrOr,
    #[serde(rename = "+=")]
    PlusEqual,
    #[serde(rename = "-=")]
    MinusEqual,
    #[serde(rename = "*=")]
    StarEqual,
    #[serde(rename = "/=")]
    SlashEqual,
    #[serde(rename = "%=")]
    PercentEqual,
}

impl TokenKind {
    pub fn text(self) -> &'static str {
        match self {
            TokenKind::Number => "number",
            TokenKind::String => "string",
            TokenKind::NoSubstitutionTemplate => "template literal",
            TokenKind::TemplateHead => "template literal",
            TokenKind::TemplateMiddle => "template literal",
            TokenKind::TemplateTail => "template literal",
            TokenKind::Identifier => "identifier",
            TokenKind::Eof => "eof",
            TokenKind::Function => "function",
            TokenKind::Let => "let",
            TokenKind::Const => "const",
            TokenKind::Return => "return",
            TokenKind::If => "if",
            TokenKind::Else => "else",
            TokenKind::While => "while",
            TokenKind::For => "for",
            TokenKind::Break => "break",
            TokenKind::Continue => "continue",
            TokenKind::Match => "match",
            TokenKind::Type => "type",
            TokenKind::Enum => "enum",
            TokenKind::True => "true",
            TokenKind::False => "false",
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::LBrace => "{",
            TokenKind::RBrace => "}",
            TokenKind::LBracket => "[",
            TokenKind::RBracket => "]",
            TokenKind::Comma => ",",
            TokenKind::Semicolon => ";",
            TokenKind::Colon => ":",
            TokenKind::Dot => ".",
            TokenKind::Question => "?",
            TokenKind::QuestionQuestion => "??",
            TokenKind::PipeGreater => "|>",
            TokenKind::Arrow => "=>",
            TokenKind::PlusPlus => "++",
            TokenKind::MinusMinus => "--",
            TokenKind::Equal => "=",
            TokenKind::EqualEqual => "==",
            TokenKind::BangEqual => "!=",
            TokenKind::EqualEqualEqual => "===",
            TokenKind::BangEqualEqual => "!==",
            TokenKind::Less => "<",
            TokenKind::LessEqual => "<=",
            TokenKind::Greater => ">",
            TokenKind::GreaterEqual => ">=",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Percent => "%",
            TokenKind::Bang => "!",
            TokenKind::AndAnd => "&&",
            TokenKind::OrOr => "||",
            TokenKind::PlusEqual => "+=",
            TokenKind::MinusEqual => "-=",
            TokenKind::StarEqual => "*=",
            TokenKind::SlashEqual => "/=",
            TokenKind::PercentEqual => "%=",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum TokenValue {
    Number(f64),
    String(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub value: Option<TokenValue>,
}

#[derive(Debug, Serialize)]
pub struct LexResult {
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<Diagnostic>,
}

fn keyword(text: &str) -> Option<TokenKind> {
    Some(match text {
        "function" => TokenKind::Function,
        "let" => TokenKind::Let,
        "const" => TokenKind::Const,
        "return" => TokenKind::Return,
        "if" => TokenKind::If,
        "else" => TokenKind::Else,
        "while" => TokenKind::While,
        "for" => TokenKind::For,
        "break" => TokenKind::Break,
        "continue" => TokenKind::Continue,
        "match" => TokenKind::Match,
        "type" => TokenKind::Type,
        "enum" => TokenKind::Enum,
        "true" => TokenKind::True,
        "false" => TokenKind::False,
        _ => return None,
    })
}

fn multi_char(text: &str) -> Option<TokenKind> {
    Some(match text {
        "===" => TokenKind::EqualEqualEqual,
        "!==" => TokenKind::BangEqualEqual,
        "=>" => TokenKind::Arrow,
        "++" => TokenKind::PlusPlus,
        "--" => TokenKind::MinusMinus,
        "==" => TokenKind::EqualEqual,
        "!=" => TokenKind::BangEqual,
        "<=" => TokenKind::LessEqual,
        ">=" => TokenKind::GreaterEqual,
        "&&" => TokenKind::AndAnd,
        "||" => TokenKind::OrOr,
        "??" => TokenKind::QuestionQuestion,
        "|>" => TokenKind::PipeGreater,
        "+=" => TokenKind::PlusEqual,
        "-=" => TokenKind::MinusEqual,
        "*=" => TokenKind::StarEqual,
        "/=" => TokenKind::SlashEqual,
        "%=" => TokenKind::PercentEqual,
        _ => return None,
    })
}

fn single_char(unit: u16) -> Option<TokenKind> {
    Some(match unit as u8 as char {
        '(' if unit == '(' as u16 => TokenKind::LParen,
        ')' if unit == ')' as u16 => TokenKind::RParen,
        '{' if unit == '{' as u16 => TokenKind::LBrace,
        '}' if unit == '}' as u16 => TokenKind::RBrace,
        '[' if unit == '[' as u16 => TokenKind::LBracket,
        ']' if unit == ']' as u16 => TokenKind::RBracket,
        ',' if unit == ',' as u16 => TokenKind::Comma,
        ';' if unit == ';' as u16 => TokenKind::Semicolon,
        ':' if unit == ':' as u16 => TokenKind::Colon,
        '.' if unit == '.' as u16 => TokenKind::Dot,
        '?' if unit == '?' as u16 => TokenKind::Question,
        '=' if unit == '=' as u16 => TokenKind::Equal,
        '<' if unit == '<' as u16 => TokenKind::Less,
        '>' if unit == '>' as u16 => TokenKind::Greater,
        '+' if unit == '+' as u16 => TokenKind::Plus,
        '-' if unit == '-' as u16 => TokenKind::Minus,
        '*' if unit == '*' as u16 => TokenKind::Star,
        '/' if unit == '/' as u16 => TokenKind::Slash,
        '%' if unit == '%' as u16 => TokenKind::Percent,
        '!' if unit == '!' as u16 => TokenKind::Bang,
        _ => return None,
    })
}

fn is_digit(unit: Option<u16>) -> bool {
    matches!(unit, Some(value) if (b'0' as u16..=b'9' as u16).contains(&value))
}

fn is_hex_digit(unit: Option<u16>) -> bool {
    matches!(unit, Some(value) if (b'0' as u16..=b'9' as u16).contains(&value) || (b'a' as u16..=b'f' as u16).contains(&value) || (b'A' as u16..=b'F' as u16).contains(&value))
}

fn is_identifier_start(unit: Option<u16>) -> bool {
    matches!(unit, Some(value) if (b'a' as u16..=b'z' as u16).contains(&value) || (b'A' as u16..=b'Z' as u16).contains(&value) || value == b'_' as u16)
}

fn is_identifier_continue(unit: Option<u16>) -> bool {
    is_identifier_start(unit) || is_digit(unit)
}

fn valid_digits_with_underscores(text: &str, digit: fn(char) -> bool) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || !digit(bytes[0] as char) {
        return false;
    }
    let mut previous_underscore = false;
    for &byte in &bytes[1..] {
        if byte == b'_' {
            if previous_underscore {
                return false;
            }
            previous_underscore = true;
        } else if digit(byte as char) {
            previous_underscore = false;
        } else {
            return false;
        }
    }
    !previous_underscore
}

fn is_hex_char(c: char) -> bool {
    c.is_ascii_hexdigit()
}

fn is_bin_char(c: char) -> bool {
    c == '0' || c == '1'
}

fn is_oct_char(c: char) -> bool {
    ('0'..='7').contains(&c)
}

fn is_dec_char(c: char) -> bool {
    c.is_ascii_digit()
}

fn valid_decimal_integer(text: &str) -> bool {
    if text == "0" {
        return true;
    }
    if text.is_empty() || text.starts_with('0') {
        return false;
    }
    valid_digits_with_underscores(text, is_dec_char)
}

struct Lexer {
    source: Vec<u16>,
    diagnostics: Vec<Diagnostic>,
    tokens: Vec<Token>,
    pos: usize,
    template_brace_depths: Vec<usize>,
}

impl Lexer {
    fn new(source: &str) -> Self {
        Lexer {
            source: source.encode_utf16().collect(),
            diagnostics: Vec::new(),
            tokens: Vec::new(),
            pos: 0,
            template_brace_depths: Vec::new(),
        }
    }

    fn run(mut self) -> LexResult {
        while self.pos < self.source.len() {
            self.skip_trivia();
            if self.pos >= self.source.len() {
                break;
            }
            self.scan_token();
        }
        let end = self.source.len();
        self.tokens.push(Token {
            kind: TokenKind::Eof,
            text: String::new(),
            start: end,
            end,
            value: None,
        });
        LexResult {
            tokens: self.tokens,
            diagnostics: self.diagnostics,
        }
    }

    fn char_at(&self, offset: usize) -> Option<u16> {
        self.source.get(self.pos + offset).copied()
    }

    fn starts_with(&self, text: &str) -> bool {
        let bytes: Vec<u16> = text.encode_utf16().collect();
        self.source.get(self.pos..self.pos + bytes.len()) == Some(bytes.as_slice())
    }

    fn slice(&self, start: usize, end: usize) -> String {
        String::from_utf16_lossy(&self.source[start..end])
    }

    fn skip_trivia(&mut self) {
        loop {
            let ch = self.char_at(0);
            if matches!(ch, Some(value) if value == b' ' as u16 || value == b'\t' as u16 || value == b'\r' as u16 || value == b'\n' as u16) {
                self.pos += 1;
                continue;
            }
            if ch == Some(b'/' as u16) && self.char_at(1) == Some(b'/' as u16) {
                self.pos += 2;
                while self.pos < self.source.len() {
                    let current = self.char_at(0);
                    if current == Some(b'\n' as u16) || current == Some(b'\r' as u16) {
                        break;
                    }
                    self.pos += 1;
                }
                continue;
            }
            if ch == Some(b'/' as u16) && self.char_at(1) == Some(b'*' as u16) {
                self.skip_block_comment();
                continue;
            }
            break;
        }
    }

    fn skip_block_comment(&mut self) {
        let start = self.pos;
        self.pos += 2;
        let mut depth = 1;
        while self.pos < self.source.len() {
            let ch = self.char_at(0);
            let next = self.char_at(1);
            if ch == Some(b'/' as u16) && next == Some(b'*' as u16) {
                depth += 1;
                self.pos += 2;
                continue;
            }
            if ch == Some(b'*' as u16) && next == Some(b'/' as u16) {
                depth -= 1;
                self.pos += 2;
                if depth == 0 {
                    return;
                }
                continue;
            }
            self.pos += 1;
        }
        self.diagnostics.push(make_error_notes(
            "E0004",
            "unterminated block comment",
            Span {
                start,
                end: self.source.len(),
            },
            vec!["close the comment with `*/`".to_string()],
        ));
    }

    fn scan_token(&mut self) {
        let start = self.pos;
        let ch = self.char_at(0);

        if is_identifier_start(ch) {
            self.scan_identifier();
            return;
        }
        if is_digit(ch) {
            self.scan_number();
            return;
        }
        if ch == Some(b'"' as u16) {
            self.scan_string();
            return;
        }
        if ch == Some(b'`' as u16) {
            self.pos += 1;
            self.scan_template(true, start);
            return;
        }

        for text in [
            "===", "!==", "=>", "++", "--", "==", "!=", "<=", ">=", "&&", "||", "??", "|>", "+=", "-=", "*=",
            "/=", "%=",
        ] {
            if self.starts_with(text) {
                self.pos += text.len();
                let kind = multi_char(text).unwrap();
                self.push_token(kind, start, None);
                return;
            }
        }

        if let Some(unit) = ch {
            if let Some(kind) = single_char(unit) {
                if kind == TokenKind::LBrace {
                    if let Some(depth) = self.template_brace_depths.last_mut() {
                        *depth += 1;
                    }
                } else if kind == TokenKind::RBrace {
                    if let Some(depth) = self.template_brace_depths.last_mut() {
                        if *depth == 0 {
                            self.template_brace_depths.pop();
                            self.pos += 1;
                            self.scan_template(false, start);
                            return;
                        }
                        *depth -= 1;
                    }
                }
                self.pos += 1;
                self.push_token(kind, start, None);
                return;
            }
        }

        if ch == Some(b'&' as u16) || ch == Some(b'|' as u16) {
            self.pos += 1;
            let symbol = if ch == Some(b'&' as u16) { '&' } else { '|' };
            let doubled = if symbol == '&' { "&&" } else { "||" };
            self.diagnostics.push(make_error_notes(
                "E0001",
                format!("unexpected character `{symbol}`"),
                Span {
                    start,
                    end: self.pos,
                },
                vec![format!(
                    "use `{doubled}` for logical {}",
                    if symbol == '&' { "and" } else { "or" }
                )],
            ));
            return;
        }

        let unexpected = if let Some(unit) = ch {
            if (0xD800..=0xDBFF).contains(&unit) {
                if let Some(low) = self.char_at(1) {
                    if (0xDC00..=0xDFFF).contains(&low) {
                        let high = unit as u32;
                        let low = low as u32;
                        let cp = 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00);
                        char::from_u32(cp).map(|c| (c, 2usize))
                    } else {
                        char::from_u32(unit as u32).map(|c| (c, 1usize))
                    }
                } else {
                    char::from_u32(unit as u32).map(|c| (c, 1usize))
                }
            } else {
                char::from_u32(unit as u32).map(|c| (c, 1usize))
            }
        } else {
            None
        };
        let (unexpected, width) = unexpected.unwrap_or(('\u{FFFD}', 1));
        self.pos += width.max(1);
        let quoted = serde_json::to_string(&unexpected.to_string()).unwrap_or_else(|_| "\"?\"".to_string());
        self.diagnostics.push(make_error_notes(
            "E0001",
            format!("unexpected character {quoted}"),
            Span {
                start,
                end: self.pos,
            },
            Vec::new(),
        ));
        // Remove notes if empty to match makeError behavior.
        if let Some(last) = self.diagnostics.last_mut() {
            if last.notes.as_ref().is_some_and(|notes| notes.is_empty()) {
                last.notes = None;
            }
        }
    }

    fn push_token(&mut self, kind: TokenKind, start: usize, value: Option<TokenValue>) {
        self.tokens.push(Token {
            kind,
            text: self.slice(start, self.pos),
            start,
            end: self.pos,
            value,
        });
    }

    fn scan_identifier(&mut self) {
        let start = self.pos;
        self.pos += 1;
        while is_identifier_continue(self.char_at(0)) {
            self.pos += 1;
        }
        let text = self.slice(start, self.pos);
        let kind = keyword(&text).unwrap_or(TokenKind::Identifier);
        self.push_token(kind, start, None);
    }

    fn scan_number(&mut self) {
        let start = self.pos;

        if self.char_at(0) == Some(b'0' as u16) {
            let prefix_char = self.char_at(1).map(|unit| char::from_u32(unit as u32).unwrap_or('\0'));
            if matches!(prefix_char, Some('x' | 'X' | 'b' | 'B' | 'o' | 'O')) {
                let prefix = prefix_char.unwrap().to_ascii_lowercase();
                self.pos += 2;
                let digits_start = self.pos;
                while is_identifier_continue(self.char_at(0)) {
                    self.pos += 1;
                }
                let digits = self.slice(digits_start, self.pos);
                let (valid, label, radix) = match prefix {
                    'x' => (valid_digits_with_underscores(&digits, is_hex_char), "hexadecimal", 16u32),
                    'b' => (valid_digits_with_underscores(&digits, is_bin_char), "binary", 2u32),
                    _ => (valid_digits_with_underscores(&digits, is_oct_char), "octal", 8u32),
                };
                if !valid {
                    let text = self.slice(start, self.pos);
                    self.diagnostics.push(make_error_notes(
                        "E0005",
                        format!("invalid {label} literal `{text}`"),
                        Span {
                            start,
                            end: self.pos,
                        },
                        Vec::new(),
                    ));
                    self.strip_empty_notes();
                    return;
                }
                let cleaned = self.slice(start, self.pos).replace('_', "");
                let digits_only = if radix == 16 {
                    &cleaned[2..]
                } else if radix == 2 {
                    &cleaned[2..]
                } else {
                    &cleaned[2..]
                };
                let mut value = 0.0f64;
                for ch in digits_only.chars() {
                    let digit = ch.to_digit(radix).unwrap_or(0) as f64;
                    value = value * radix as f64 + digit;
                }
                if !value.is_finite() {
                    let text = self.slice(start, self.pos);
                    self.diagnostics.push(make_error_notes(
                        "E0005",
                        format!("number literal `{text}` is out of range"),
                        Span {
                            start,
                            end: self.pos,
                        },
                        Vec::new(),
                    ));
                    self.strip_empty_notes();
                    return;
                }
                self.push_token(TokenKind::Number, start, Some(TokenValue::Number(value)));
                return;
            }
        }

        let integer_start = self.pos;
        while is_digit(self.char_at(0)) || self.char_at(0) == Some(b'_' as u16) {
            self.pos += 1;
        }
        let integer_part = self.slice(integer_start, self.pos);

        let mut fraction_part: Option<String> = None;
        if self.char_at(0) == Some(b'.' as u16) && is_digit(self.char_at(1)) {
            self.pos += 1;
            let fraction_start = self.pos;
            while is_digit(self.char_at(0)) || self.char_at(0) == Some(b'_' as u16) {
                self.pos += 1;
            }
            fraction_part = Some(self.slice(fraction_start, self.pos));
        }

        let mut exponent_part: Option<String> = None;
        if self.char_at(0) == Some(b'e' as u16) || self.char_at(0) == Some(b'E' as u16) {
            self.pos += 1;
            let sign_start = self.pos;
            if self.char_at(0) == Some(b'+' as u16) || self.char_at(0) == Some(b'-' as u16) {
                self.pos += 1;
            }
            let sign = self.slice(sign_start, self.pos);
            let digits_start = self.pos;
            while is_digit(self.char_at(0)) || self.char_at(0) == Some(b'_' as u16) {
                self.pos += 1;
            }
            exponent_part = Some(format!("{}{}", sign, self.slice(digits_start, self.pos)));
        }

        if is_identifier_start(self.char_at(0)) {
            while is_identifier_continue(self.char_at(0)) {
                self.pos += 1;
            }
            let text = self.slice(start, self.pos);
            self.diagnostics.push(make_error_notes(
                "E0005",
                format!("invalid number literal `{text}`"),
                Span {
                    start,
                    end: self.pos,
                },
                Vec::new(),
            ));
            self.strip_empty_notes();
            return;
        }

        let valid = valid_decimal_integer(&integer_part)
            && fraction_part
                .as_deref()
                .is_none_or(|part| valid_digits_with_underscores(part, is_dec_char))
            && exponent_part.as_deref().is_none_or(|part| {
                let unsigned = part.strip_prefix('+').or_else(|| part.strip_prefix('-')).unwrap_or(part);
                valid_digits_with_underscores(unsigned, is_dec_char)
            });

        if !valid {
            let text = self.slice(start, self.pos);
            self.diagnostics.push(make_error_notes(
                "E0005",
                format!("invalid number literal `{text}`"),
                Span {
                    start,
                    end: self.pos,
                },
                vec!["decimal literals cannot have leading zeros or adjacent underscores".to_string()],
            ));
            return;
        }

        let cleaned = self.slice(start, self.pos).replace('_', "");
        let value = cleaned.parse::<f64>().unwrap_or(f64::NAN);
        if !value.is_finite() {
            let text = self.slice(start, self.pos);
            self.diagnostics.push(make_error_notes(
                "E0005",
                format!("number literal `{text}` is out of range"),
                Span {
                    start,
                    end: self.pos,
                },
                Vec::new(),
            ));
            self.strip_empty_notes();
            return;
        }
        self.push_token(TokenKind::Number, start, Some(TokenValue::Number(value)));
    }

    fn strip_empty_notes(&mut self) {
        if let Some(last) = self.diagnostics.last_mut() {
            if last.notes.as_ref().is_some_and(|notes| notes.is_empty()) {
                last.notes = None;
            }
        }
    }

    fn scan_string(&mut self) {
        let start = self.pos;
        self.pos += 1;
        let mut string_value = String::new();
        let mut closed = false;

        while self.pos < self.source.len() {
            let ch = self.char_at(0);
            if ch == Some(b'"' as u16) {
                self.pos += 1;
                closed = true;
                break;
            }
            if ch == Some(b'\n' as u16) || ch == Some(b'\r' as u16) {
                break;
            }
            if ch == Some(b'\\' as u16) {
                let escape_start = self.pos;
                self.pos += 1;
                let escaped = self.char_at(0);
                if escaped.is_none()
                    || escaped == Some(b'\n' as u16)
                    || escaped == Some(b'\r' as u16)
                {
                    break;
                }
                self.pos += 1;
                match escaped.unwrap() {
                    value if value == b'n' as u16 => wtf8::push_char(&mut string_value, '\n'),
                    value if value == b'r' as u16 => wtf8::push_char(&mut string_value, '\r'),
                    value if value == b't' as u16 => wtf8::push_char(&mut string_value, '\t'),
                    value if value == b'0' as u16 => wtf8::push_char(&mut string_value, '\0'),
                    value if value == b'\\' as u16 => wtf8::push_char(&mut string_value, '\\'),
                    value if value == b'"' as u16 => wtf8::push_char(&mut string_value, '"'),
                    value if value == b'u' as u16 => {
                        let (code_point, end, valid) = self.scan_unicode_escape();
                        self.pos = end;
                        if !valid {
                            self.diagnostics.push(make_error_notes(
                                "E0003",
                                "invalid unicode escape sequence",
                                Span {
                                    start: escape_start,
                                    end: self.pos,
                                },
                                vec!["write unicode escapes as `\\u{1F600}` with 1 to 6 hex digits".to_string()],
                            ));
                        } else if code_point > 0x10FFFF {
                            self.diagnostics.push(make_error_notes(
                                "E0003",
                                "unicode escape is out of range",
                                Span {
                                    start: escape_start,
                                    end: self.pos,
                                },
                                vec!["the largest valid code point is `\\u{10FFFF}`".to_string()],
                            ));
                        } else {
                            wtf8::push_code_point(&mut string_value, code_point);
                        }
                    }
                    other => {
                        let escaped_char = char::from_u32(other as u32).unwrap_or('\u{FFFD}');
                        wtf8::push_code_point(&mut string_value, other as u32);
                        self.diagnostics.push(make_error_notes(
                            "E0003",
                            format!("unknown escape sequence `\\{escaped_char}`"),
                            Span {
                                start: escape_start,
                                end: self.pos,
                            },
                            vec!["valid escapes are `\\\\`, `\\\"`, `\\n`, `\\r`, `\\t`, `\\0`, and `\\u{...}`".to_string()],
                        ));
                    }
                }
                continue;
            }
            if let Some(unit) = ch {
                if (0xD800..=0xDBFF).contains(&unit) {
                    if let Some(low) = self.char_at(1) {
                        if (0xDC00..=0xDFFF).contains(&low) {
                            let high = unit as u32;
                            let low = low as u32;
                            let cp = 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00);
                            if let Some(character) = char::from_u32(cp) {
                                wtf8::push_char(&mut string_value, character);
                                self.pos += 2;
                                continue;
                            }
                        }
                    }
                }
                wtf8::push_unit(&mut string_value, unit);
                self.pos += 1;
            } else {
                break;
            }
        }

        if !closed {
            self.diagnostics.push(make_error_notes(
                "E0002",
                "unterminated string literal",
                Span {
                    start,
                    end: self.pos,
                },
                vec!["add a closing `\"` before the end of the line".to_string()],
            ));
            return;
        }
        self.push_token(TokenKind::String, start, Some(TokenValue::String(string_value)));
    }

    fn scan_template(&mut self, is_head: bool, start: usize) {
        let mut string_value = String::new();

        while self.pos < self.source.len() {
            let ch = self.char_at(0);
            if ch == Some(b'`' as u16) {
                self.pos += 1;
                let kind = if is_head {
                    TokenKind::NoSubstitutionTemplate
                } else {
                    TokenKind::TemplateTail
                };
                self.push_token(kind, start, Some(TokenValue::String(string_value)));
                return;
            }
            if ch == Some(b'$' as u16) && self.char_at(1) == Some(b'{' as u16) {
                self.pos += 2;
                let kind = if is_head {
                    TokenKind::TemplateHead
                } else {
                    TokenKind::TemplateMiddle
                };
                self.push_token(kind, start, Some(TokenValue::String(string_value)));
                self.template_brace_depths.push(0);
                return;
            }
            if ch == Some(b'\\' as u16) {
                let escape_start = self.pos;
                self.pos += 1;
                let Some(escaped) = self.char_at(0) else {
                    break;
                };
                self.pos += 1;
                match escaped {
                    value if value == b'n' as u16 => wtf8::push_char(&mut string_value, '\n'),
                    value if value == b'r' as u16 => wtf8::push_char(&mut string_value, '\r'),
                    value if value == b't' as u16 => wtf8::push_char(&mut string_value, '\t'),
                    value if value == b'0' as u16 => wtf8::push_char(&mut string_value, '\0'),
                    value if value == b'\\' as u16 => wtf8::push_char(&mut string_value, '\\'),
                    value if value == b'`' as u16 => wtf8::push_char(&mut string_value, '`'),
                    value if value == b'$' as u16 => wtf8::push_char(&mut string_value, '$'),
                    value if value == b'"' as u16 => wtf8::push_char(&mut string_value, '"'),
                    value if value == b'u' as u16 => {
                        let (code_point, end, valid) = self.scan_unicode_escape();
                        self.pos = end;
                        if !valid {
                            self.diagnostics.push(make_error_notes(
                                "E0003",
                                "invalid unicode escape sequence",
                                Span {
                                    start: escape_start,
                                    end: self.pos,
                                },
                                vec!["write unicode escapes as `\\u{1F600}` with 1 to 6 hex digits".to_string()],
                            ));
                        } else if code_point > 0x10FFFF {
                            self.diagnostics.push(make_error_notes(
                                "E0003",
                                "unicode escape is out of range",
                                Span {
                                    start: escape_start,
                                    end: self.pos,
                                },
                                vec!["the largest valid code point is `\\u{10FFFF}`".to_string()],
                            ));
                        } else {
                            wtf8::push_code_point(&mut string_value, code_point);
                        }
                    }
                    other => {
                        let escaped_char = char::from_u32(other as u32).unwrap_or('\u{FFFD}');
                        wtf8::push_code_point(&mut string_value, other as u32);
                        self.diagnostics.push(make_error_notes(
                            "E0003",
                            format!("unknown escape sequence `\\{escaped_char}`"),
                            Span {
                                start: escape_start,
                                end: self.pos,
                            },
                            vec!["valid escapes are `\\\\`, `\\``, `\\$`, `\\n`, `\\r`, `\\t`, `\\0`, and `\\u{...}`".to_string()],
                        ));
                    }
                }
                continue;
            }
            if let Some(unit) = ch {
                if (0xD800..=0xDBFF).contains(&unit) {
                    if let Some(low) = self.char_at(1) {
                        if (0xDC00..=0xDFFF).contains(&low) {
                            let high = unit as u32;
                            let low = low as u32;
                            let cp = 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00);
                            if let Some(character) = char::from_u32(cp) {
                                wtf8::push_char(&mut string_value, character);
                                self.pos += 2;
                                continue;
                            }
                        }
                    }
                }
                wtf8::push_unit(&mut string_value, unit);
                self.pos += 1;
            } else {
                break;
            }
        }

        self.diagnostics.push(make_error_notes(
            "E0002",
            "unterminated template literal",
            Span {
                start,
                end: self.pos,
            },
            vec!["add a closing `` ` ``".to_string()],
        ));
    }

    fn scan_unicode_escape(&self) -> (u32, usize, bool) {
        if self.char_at(0) != Some(b'{' as u16) {
            return (0, self.pos, false);
        }
        let mut cursor = self.pos + 1;
        let mut digits = String::new();
        while is_hex_digit(self.source.get(cursor).copied()) {
            let unit = self.source[cursor];
            digits.push(char::from_u32(unit as u32).unwrap_or('\0'));
            cursor += 1;
        }
        if digits.is_empty() || digits.len() > 6 || self.source.get(cursor).copied() != Some(b'}' as u16) {
            return (0, cursor.max(self.pos + 1), false);
        }
        let code_point = u32::from_str_radix(&digits, 16).unwrap_or(0);
        (code_point, cursor + 1, true)
    }
}


pub fn lex(source: &str) -> LexResult {
    Lexer::new(source).run()
}
