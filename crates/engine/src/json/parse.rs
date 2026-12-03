//! A JSON parser that keeps where each value sits, which `serde_json` does not.

/// Offsets in UTF-16 code units: the front's strings count in them, and "Voir dans le code"
/// puts a caret with one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Object(Vec<(String, Node)>),
    Array(Vec<Node>),
    String(String),
    /// As written: `1e3` stays `1e3`, and a number past `f64` loses nothing.
    Number(String),
    Bool(bool),
    Null,
    /// A TOML date or time, as written.
    Datetime(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Node {
    pub(crate) value: Value,
    pub(crate) span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonErrorReason {
    UnexpectedEnd,
    UnexpectedCharacter,
    InvalidNumber,
    InvalidEscape,
    ControlCharacter,
    TrailingCharacters,
    TooDeep,
    /// What a YAML, TOML or XML reader refused: its own reasons are words, and no word crosses.
    Malformed,
    /// Aliases are copies: past what can be read, a document of aliases to aliases stops.
    TooLarge,
}

/// One-based line and column, the column in UTF-16 units like the offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonError {
    pub reason: JsonErrorReason,
    pub line: u32,
    pub column: u32,
    pub offset: u32,
}

/// Recursion is bounded here rather than by the stack: a text of ten thousand `[` would
/// otherwise take the process down.
pub(crate) const MAX_DEPTH: usize = 256;

pub(crate) fn parse(text: &str) -> Result<Node, JsonError> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        at: 0,
        utf16: 0,
    };

    let root = parser
        .value(0)
        .map_err(|reason| parser.error(text, reason))?;
    parser.whitespace();
    if parser.at < parser.bytes.len() {
        return Err(parser.error(text, JsonErrorReason::TrailingCharacters));
    }
    Ok(root)
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
    utf16: u32,
}

type Parsed<T> = Result<T, JsonErrorReason>;

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// A continuation byte adds nothing, a four-byte sequence's lead a surrogate pair.
    fn bump(&mut self) {
        let byte = self.bytes[self.at];
        self.at += 1;
        self.utf16 += match byte {
            0x80..=0xBF => 0,
            0xF0..=0xFF => 2,
            _ => 1,
        };
    }

    fn whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.bump();
        }
    }

    fn expect(&mut self, byte: u8) -> Parsed<()> {
        match self.peek() {
            Some(found) if found == byte => {
                self.bump();
                Ok(())
            }
            Some(_) => Err(JsonErrorReason::UnexpectedCharacter),
            None => Err(JsonErrorReason::UnexpectedEnd),
        }
    }

    fn value(&mut self, depth: usize) -> Parsed<Node> {
        if depth > MAX_DEPTH {
            return Err(JsonErrorReason::TooDeep);
        }
        self.whitespace();
        let start = self.utf16;
        let value = match self.peek() {
            None => return Err(JsonErrorReason::UnexpectedEnd),
            Some(b'{') => self.object(depth)?,
            Some(b'[') => self.array(depth)?,
            Some(b'"') => Value::String(self.string()?),
            Some(b't') => self.literal("true", Value::Bool(true))?,
            Some(b'f') => self.literal("false", Value::Bool(false))?,
            Some(b'n') => self.literal("null", Value::Null)?,
            Some(b'-' | b'0'..=b'9') => Value::Number(self.number()?),
            Some(_) => return Err(JsonErrorReason::UnexpectedCharacter),
        };
        Ok(Node {
            value,
            span: Span {
                start,
                end: self.utf16,
            },
        })
    }

    fn object(&mut self, depth: usize) -> Parsed<Value> {
        self.bump();
        let mut members = Vec::new();
        self.whitespace();
        if self.peek() == Some(b'}') {
            self.bump();
            return Ok(Value::Object(members));
        }
        loop {
            self.whitespace();
            match self.peek() {
                Some(b'"') => {}
                Some(_) => return Err(JsonErrorReason::UnexpectedCharacter),
                None => return Err(JsonErrorReason::UnexpectedEnd),
            }
            let key = self.string()?;
            self.whitespace();
            self.expect(b':')?;
            members.push((key, self.value(depth + 1)?));
            self.whitespace();
            match self.peek() {
                Some(b',') => self.bump(),
                Some(b'}') => {
                    self.bump();
                    return Ok(Value::Object(members));
                }
                Some(_) => return Err(JsonErrorReason::UnexpectedCharacter),
                None => return Err(JsonErrorReason::UnexpectedEnd),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Parsed<Value> {
        self.bump();
        let mut items = Vec::new();
        self.whitespace();
        if self.peek() == Some(b']') {
            self.bump();
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            self.whitespace();
            match self.peek() {
                Some(b',') => self.bump(),
                Some(b']') => {
                    self.bump();
                    return Ok(Value::Array(items));
                }
                Some(_) => return Err(JsonErrorReason::UnexpectedCharacter),
                None => return Err(JsonErrorReason::UnexpectedEnd),
            }
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Parsed<Value> {
        for expected in word.bytes() {
            self.expect(expected)?;
        }
        Ok(value)
    }

    fn digits(&mut self) -> usize {
        let from = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.bump();
        }
        self.at - from
    }

    fn number(&mut self) -> Parsed<String> {
        let from = self.at;
        if self.peek() == Some(b'-') {
            self.bump();
        }
        match self.peek() {
            Some(b'0') => self.bump(),
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(JsonErrorReason::InvalidNumber),
        }
        if self.peek() == Some(b'.') {
            self.bump();
            if self.digits() == 0 {
                return Err(JsonErrorReason::InvalidNumber);
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.bump();
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.bump();
            }
            if self.digits() == 0 {
                return Err(JsonErrorReason::InvalidNumber);
            }
        }
        Ok(String::from_utf8_lossy(&self.bytes[from..self.at]).into_owned())
    }

    fn string(&mut self) -> Parsed<String> {
        self.bump();
        let mut text: Vec<u8> = Vec::new();
        loop {
            match self.peek() {
                None => return Err(JsonErrorReason::UnexpectedEnd),
                Some(b'"') => {
                    self.bump();
                    return Ok(String::from_utf8_lossy(&text).into_owned());
                }
                Some(b'\\') => {
                    self.bump();
                    let decoded = self.escape()?;
                    let mut buffer = [0; 4];
                    text.extend_from_slice(decoded.encode_utf8(&mut buffer).as_bytes());
                }
                Some(0x00..=0x1F) => return Err(JsonErrorReason::ControlCharacter),
                Some(byte) => {
                    text.push(byte);
                    self.bump();
                }
            }
        }
    }

    fn escape(&mut self) -> Parsed<char> {
        let Some(byte) = self.peek() else {
            return Err(JsonErrorReason::UnexpectedEnd);
        };
        self.bump();
        Ok(match byte {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => return self.unicode(),
            _ => return Err(JsonErrorReason::InvalidEscape),
        })
    }

    /// A lone surrogate is written as U+FFFD: valid JSON, but no character.
    fn unicode(&mut self) -> Parsed<char> {
        let first = self.hex4()?;
        if !(0xD800..=0xDBFF).contains(&first) {
            return Ok(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        if self.bytes.get(self.at..self.at + 2) != Some(b"\\u") {
            return Ok(char::REPLACEMENT_CHARACTER);
        }
        let after_first = (self.at, self.utf16);
        self.bump();
        self.bump();
        let second = self.hex4()?;
        if !(0xDC00..=0xDFFF).contains(&second) {
            (self.at, self.utf16) = after_first;
            return Ok(char::REPLACEMENT_CHARACTER);
        }
        let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
        Ok(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER))
    }

    fn hex4(&mut self) -> Parsed<u32> {
        let mut code = 0;
        for _ in 0..4 {
            let digit = match self.peek() {
                None => return Err(JsonErrorReason::UnexpectedEnd),
                Some(byte) => char::from(byte)
                    .to_digit(16)
                    .ok_or(JsonErrorReason::InvalidEscape)?,
            };
            self.bump();
            code = code * 16 + digit;
        }
        Ok(code)
    }

    fn error(&self, text: &str, reason: JsonErrorReason) -> JsonError {
        // An escape ends a byte into the character after it: back to where that one starts.
        let mut at = self.at.min(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        let before = &text[..at];
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let column = before[line_start..].encode_utf16().count();

        JsonError {
            reason,
            line: count(before.matches('\n').count()) + 1,
            column: count(column) + 1,
            offset: self.utf16,
        }
    }
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Value {
        parse(text).unwrap().value
    }

    fn string(text: &str) -> Value {
        Value::String(text.to_string())
    }

    fn number(text: &str) -> Value {
        Value::Number(text.to_string())
    }

    fn error(text: &str) -> JsonError {
        parse(text).expect_err("an invalid document")
    }

    fn items(text: &str) -> Vec<Node> {
        match read(text) {
            Value::Array(items) => items,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_kind_of_value_is_read_with_blanks_around_it() {
        for (text, value) in [
            (" \n 42 \t\r", number("42")),
            ("\"é\"", string("é")),
            ("true", Value::Bool(true)),
            ("false", Value::Bool(false)),
            ("null", Value::Null),
            ("[ ]", Value::Array(Vec::new())),
            ("{ }", Value::Object(Vec::new())),
        ] {
            assert_eq!(read(text), value, "{text}");
        }
    }

    /// In the order they were written, a key said twice twice.
    #[test]
    fn members_keep_their_order_and_their_doubles() {
        let Value::Object(members) = read(r#"{"b": 1, "a" : [2 , 3] , "b": { "c": 4 }}"#) else {
            panic!("an object");
        };

        let keys: Vec<&str> = members.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["b", "a", "b"]);
        assert!(
            matches!(&members[1].1.value, Value::Array(items) if items[1].value == number("3"))
        );
        assert!(
            matches!(&members[2].1.value, Value::Object(inner) if inner[0].1.value == number("4"))
        );
    }

    /// `1e3` stays `1e3`, and a number past `f64` loses nothing.
    #[test]
    fn a_number_is_kept_as_written() {
        for text in [
            "0",
            "-0",
            "10",
            "-1.50",
            "1e3",
            "1E+3",
            "-1.5e-10",
            "123456789012345678901234567890",
        ] {
            assert_eq!(read(text), number(text));
        }
    }

    #[test]
    fn an_escape_is_read_as_its_character() {
        for (text, read_as) in [
            (r#""a\"b\\c\/d""#, "a\"b\\c/d"),
            (r#""\b\f\n\r\t""#, "\u{8}\u{c}\n\r\t"),
            (r#""\u00e9\u00E9""#, "éé"),
            (r#""\ud83d\ude00!""#, "😀!"),
            ("\"\u{1f600}\"", "😀"),
        ] {
            assert_eq!(read(text), string(read_as), "{text}");
        }
    }

    /// Valid JSON, but no character: what follows is read as any other (#1772).
    #[test]
    fn half_a_surrogate_pair_is_one_replacement_and_what_follows_is_read() {
        for (text, read_as) in [
            (r#""\ud83d""#, "\u{fffd}"),
            (r#""\ud83db""#, "\u{fffd}b"),
            (r#""\ud83d\u0041b""#, "\u{fffd}Ab"),
            (r#""\ud83d\n""#, "\u{fffd}\n"),
            (r#""\ud83d\ud83d\ude00""#, "\u{fffd}😀"),
            (r#""\ude00\u0041""#, "\u{fffd}A"),
        ] {
            assert_eq!(read(text), string(read_as), "{text}");
        }
    }

    /// The front's strings count in UTF-16: an emoji is two units, and four bytes.
    #[test]
    fn a_value_says_where_it_sits_in_utf16_units() {
        let text = r#" ["😀", "é", {"a": 1}] "#;
        let root = parse(text).unwrap();

        let spans: Vec<(u32, u32)> = items(text)
            .iter()
            .map(|item| (item.span.start, item.span.end))
            .collect();
        assert_eq!(root.span, Span { start: 1, end: 22 });
        assert_eq!(spans, [(2, 6), (8, 11), (13, 21)]);
    }

    #[test]
    fn what_is_wrong_is_named() {
        use JsonErrorReason as Reason;
        for (text, reason) in [
            ("", Reason::UnexpectedEnd),
            ("[1,", Reason::UnexpectedEnd),
            ("[1", Reason::UnexpectedEnd),
            ("{", Reason::UnexpectedEnd),
            ("{\"a", Reason::UnexpectedEnd),
            ("{\"a\"", Reason::UnexpectedEnd),
            ("{\"a\":", Reason::UnexpectedEnd),
            ("{\"a\":1", Reason::UnexpectedEnd),
            ("{\"a\":1,", Reason::UnexpectedEnd),
            ("\"\\", Reason::UnexpectedEnd),
            ("\"\\u12", Reason::UnexpectedEnd),
            ("\"\\ud83d\\u00", Reason::UnexpectedEnd),
            ("tru", Reason::UnexpectedEnd),
            ("nul!", Reason::UnexpectedCharacter),
            ("?", Reason::UnexpectedCharacter),
            ("[,]", Reason::UnexpectedCharacter),
            ("[1 2]", Reason::UnexpectedCharacter),
            ("[1,]", Reason::UnexpectedCharacter),
            ("{1: 2}", Reason::UnexpectedCharacter),
            ("{\"a\" 1}", Reason::UnexpectedCharacter),
            ("{\"a\":1 \"b\":2}", Reason::UnexpectedCharacter),
            ("{\"a\":1,}", Reason::UnexpectedCharacter),
            ("-", Reason::InvalidNumber),
            ("-a", Reason::InvalidNumber),
            ("1.", Reason::InvalidNumber),
            ("1.e3", Reason::InvalidNumber),
            ("1e", Reason::InvalidNumber),
            ("1e+", Reason::InvalidNumber),
            ("\"\\x\"", Reason::InvalidEscape),
            ("\"\\u12G4\"", Reason::InvalidEscape),
            ("\"a\nb\"", Reason::ControlCharacter),
            ("\"\u{1f}\"", Reason::ControlCharacter),
            ("01", Reason::TrailingCharacters),
            ("{} {}", Reason::TrailingCharacters),
            ("1 // a comment", Reason::TrailingCharacters),
        ] {
            assert_eq!(error(text).reason, reason, "{text}");
        }
    }

    #[test]
    fn an_error_says_its_line_its_column_and_its_offset() {
        for (text, at) in [
            ("{\n  \"a\": 1,,\n}", (2, 10, 11)),
            ("?", (1, 1, 0)),
            ("[\n\n", (3, 1, 3)),
            ("[\"😀\" ?]", (1, 7, 6)),
        ] {
            let broken = error(text);
            assert_eq!((broken.line, broken.column, broken.offset), at, "{text}");
        }
    }

    /// The cursor stays on a character boundary, or the error's own message cuts inside one.
    #[test]
    fn an_escape_before_an_accent_is_said_on_that_accent() {
        let failed = error(r#"{"a": "x\é"}"#);

        assert_eq!(failed.reason, JsonErrorReason::InvalidEscape);
        assert_eq!((failed.line, failed.column), (1, 10));
    }

    #[test]
    fn a_nesting_deeper_than_can_be_walked_is_refused() {
        let nested = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let objects = |depth: usize| format!("{}1{}", "{\"a\":".repeat(depth), "}".repeat(depth));

        assert!(parse(&nested(MAX_DEPTH + 1)).is_ok());
        assert_eq!(
            error(&nested(MAX_DEPTH + 2)).reason,
            JsonErrorReason::TooDeep
        );
        assert_eq!(error(&"[".repeat(10_000)).reason, JsonErrorReason::TooDeep);
        assert!(parse(&objects(MAX_DEPTH)).is_ok());
        let too_deep = error(&objects(MAX_DEPTH + 1));
        assert_eq!(too_deep.reason, JsonErrorReason::TooDeep);
    }
}
