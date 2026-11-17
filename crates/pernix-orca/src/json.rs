//! Zero-allocation pull scanner over one response line (DD2).
#![allow(dead_code)] // tasks 4, 6, 7 use the API

use crate::error::{JsonType, ProtocolReason};

/// Nesting deeper than this is `Shape` `TooDeep`.
pub const MAX_DEPTH: u32 = 64;
/// Number tokens longer than this are `Shape` `TooLong`.
pub const MAX_NUMBER: usize = 32;
/// Arrays longer than this are `Shape` `TooMany`.
pub const MAX_ROWS: u32 = 10_000;

const BAD: ScanError = ScanError::Malformed(ProtocolReason::NotJson);

/// Byte range of a token in the scanned line. Strings exclude quotes and stay escaped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    /// The span's bytes, or empty if it lies outside `src`.
    pub fn bytes(self, src: &[u8]) -> &[u8] {
        src.get(self.start as usize..self.end as usize)
            .unwrap_or_default()
    }
}

/// `Scanner::new` rejects lines over `u32::MAX` bytes, so positions fit.
fn span(start: usize, end: usize) -> Span {
    Span {
        start: u32::try_from(start).unwrap_or(u32::MAX),
        end: u32::try_from(end).unwrap_or(u32::MAX),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    ObjStart,
    ObjEnd,
    ArrStart,
    ArrEnd,
    Key(Span),
    Str(Span),
    Num(Span),
    Bool(bool),
    Null,
}

/// Scanner failure before any schema context: malformed bytes or a cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanError {
    /// Maps to `ErrorKind::Protocol`.
    Malformed(ProtocolReason),
    /// Maps to `ErrorKind::Shape` with `got` = `TooDeep | TooLong | TooMany`.
    Cap(JsonType),
}

/// What the grammar allows next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    /// Top-level value or a value after `:`.
    Value,
    /// Right after `{` or `[`: a close, a key (object) or a value (array).
    FirstOrClose,
    /// After a value inside a container: `,` or the close.
    CommaOrClose,
    /// The top-level value is complete.
    Done,
}

pub struct Scanner<'a> {
    src: &'a [u8],
    pos: usize,
    depth: u32,
    /// Bit per level: 1 = object, 0 = array.
    stack: u64,
    expect: Expect,
    /// Offset of the last token's first byte.
    tok_start: usize,
}

impl<'a> Scanner<'a> {
    /// Validates UTF-8 once for the whole line.
    pub fn new(line: &'a [u8]) -> Result<Scanner<'a>, ScanError> {
        if u32::try_from(line.len()).is_err() {
            return Err(ScanError::Cap(JsonType::TooLong));
        }
        std::str::from_utf8(line).map_err(|_| ScanError::Malformed(ProtocolReason::Utf8))?;
        Ok(Scanner {
            src: line,
            pos: 0,
            depth: 0,
            stack: 0,
            expect: Expect::Value,
            tok_start: 0,
        })
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn in_obj(&self) -> bool {
        self.depth > 0 && self.stack & 1 == 1
    }

    fn after_value(&mut self) {
        self.expect = if self.depth == 0 {
            Expect::Done
        } else {
            Expect::CommaOrClose
        };
    }

    /// Next token, `None` at the end of the top-level value.
    pub fn next_token(&mut self) -> Result<Option<Token>, ScanError> {
        self.skip_ws();
        let obj = self.in_obj();
        match self.expect {
            Expect::Done => return Ok(None),
            Expect::FirstOrClose | Expect::CommaOrClose
                if self.peek() == Some(if obj { b'}' } else { b']' }) =>
            {
                self.tok_start = self.pos;
                self.pos += 1;
                self.stack >>= 1;
                self.depth = self.depth.saturating_sub(1);
                self.after_value();
                return Ok(Some(if obj { Token::ObjEnd } else { Token::ArrEnd }));
            }
            Expect::CommaOrClose => {
                if self.peek() != Some(b',') {
                    return Err(BAD);
                }
                self.pos += 1;
                self.skip_ws();
            }
            Expect::FirstOrClose | Expect::Value => {}
        }
        self.tok_start = self.pos;
        if obj && self.expect != Expect::Value {
            let key = self.string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(BAD);
            }
            self.pos += 1;
            self.expect = Expect::Value;
            return Ok(Some(Token::Key(key)));
        }
        let tok = match self.peek() {
            Some(c @ (b'{' | b'[')) => {
                if self.depth >= MAX_DEPTH {
                    return Err(ScanError::Cap(JsonType::TooDeep));
                }
                self.pos += 1;
                self.stack = self.stack << 1 | u64::from(c == b'{');
                self.depth += 1;
                self.expect = Expect::FirstOrClose;
                return Ok(Some(if c == b'{' {
                    Token::ObjStart
                } else {
                    Token::ArrStart
                }));
            }
            Some(b'"') => Token::Str(self.string()?),
            Some(b'-' | b'0'..=b'9') => Token::Num(self.number()?),
            Some(b't') => self.literal(b"true", Token::Bool(true))?,
            Some(b'f') => self.literal(b"false", Token::Bool(false))?,
            Some(b'n') => self.literal(b"null", Token::Null)?,
            _ => return Err(BAD),
        };
        self.after_value();
        Ok(Some(tok))
    }

    fn literal(&mut self, word: &[u8], tok: Token) -> Result<Token, ScanError> {
        let rest = self.src.get(self.pos..).unwrap_or_default();
        if !rest.starts_with(word) {
            return Err(BAD);
        }
        self.pos += word.len();
        Ok(tok)
    }

    /// At the opening quote: validates escapes and control bytes, returns the inner span.
    fn string(&mut self) -> Result<Span, ScanError> {
        if self.peek() != Some(b'"') {
            return Err(BAD);
        }
        let start = self.pos + 1;
        let mut i = start;
        loop {
            match self.src.get(i) {
                Some(b'"') => {
                    self.pos = i + 1;
                    return Ok(span(start, i));
                }
                Some(b'\\') => {
                    let tail = self.src.get(i + 1..).unwrap_or_default();
                    i += 1 + escape(tail)?.1;
                }
                Some(0..=0x1f) | None => return Err(BAD),
                Some(_) => i += 1,
            }
        }
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`, at most `MAX_NUMBER` bytes.
    fn number(&mut self) -> Result<Span, ScanError> {
        let src = self.src;
        let digits = |mut i: usize| {
            while matches!(src.get(i), Some(b'0'..=b'9')) {
                i += 1;
            }
            i
        };
        let start = self.pos;
        let mut i = start;
        if src.get(i) == Some(&b'-') {
            i += 1;
        }
        i = match src.get(i) {
            Some(b'0') => i + 1,
            Some(b'1'..=b'9') => digits(i + 1),
            _ => return Err(BAD),
        };
        if src.get(i) == Some(&b'.') {
            let end = digits(i + 1);
            if end == i + 1 {
                return Err(BAD);
            }
            i = end;
        }
        if matches!(src.get(i), Some(b'e' | b'E')) {
            i += 1;
            if matches!(src.get(i), Some(b'+' | b'-')) {
                i += 1;
            }
            let end = digits(i);
            if end == i {
                return Err(BAD);
            }
            i = end;
        }
        if i - start > MAX_NUMBER {
            return Err(ScanError::Cap(JsonType::TooLong));
        }
        self.pos = i;
        Ok(span(start, i))
    }

    /// Skips the value whose first token is next, returning its span (strings with quotes).
    pub fn skip_value(&mut self) -> Result<Span, ScanError> {
        let depth = self.depth;
        let first = self.next_token()?;
        let start = self.tok_start;
        match first {
            Some(Token::ObjStart | Token::ArrStart) => {
                while self.depth > depth {
                    self.next_token()?.ok_or(BAD)?;
                }
            }
            Some(Token::Str(_) | Token::Num(_) | Token::Bool(_) | Token::Null) => {}
            Some(Token::ObjEnd | Token::ArrEnd | Token::Key(_)) | None => return Err(BAD),
        }
        Ok(span(start, self.pos))
    }

    /// Inside an object: the next key (its value is next), or `None` after consuming `}`.
    pub fn next_key(&mut self) -> Result<Option<Span>, ScanError> {
        match self.next_token()? {
            Some(Token::Key(key)) => Ok(Some(key)),
            Some(Token::ObjEnd) => Ok(None),
            _ => Err(BAD),
        }
    }

    /// Inside an array: `true` if element number `index` (0-based) follows, `false` after
    /// consuming `]`. An element at `index >= MAX_ROWS` is `TooMany`.
    pub fn next_elem(&mut self, index: u32) -> Result<bool, ScanError> {
        if self.depth == 0 || self.in_obj() {
            return Err(BAD);
        }
        self.skip_ws();
        match (self.expect, self.peek()) {
            (Expect::FirstOrClose | Expect::CommaOrClose, Some(b']')) => {
                self.next_token()?;
                return Ok(false);
            }
            (Expect::CommaOrClose, Some(b',')) => self.pos += 1,
            (Expect::FirstOrClose, _) => {}
            _ => return Err(BAD),
        }
        if index >= MAX_ROWS {
            return Err(ScanError::Cap(JsonType::TooMany));
        }
        self.expect = Expect::Value;
        Ok(true)
    }

    /// Fails on bytes after the top-level value other than whitespace.
    pub fn finish(&mut self) -> Result<(), ScanError> {
        self.skip_ws();
        if self.expect != Expect::Done || self.pos < self.src.len() {
            return Err(BAD);
        }
        Ok(())
    }
}

fn hex4(d: [u8; 4]) -> Result<u32, ScanError> {
    d.iter().try_fold(0, |v, &h| {
        char::from(h).to_digit(16).map(|x| v << 4 | x).ok_or(BAD)
    })
}

/// One escape; `rest` starts after the backslash. Returns the char and bytes consumed.
fn escape(rest: &[u8]) -> Result<(char, usize), ScanError> {
    let c = match rest {
        [b'u', a, b, c, d, tail @ ..] => {
            let hi = hex4([*a, *b, *c, *d])?;
            let (code, used) = match hi {
                0xD800..=0xDBFF => match tail {
                    [b'\\', b'u', e, f, g, h, ..] => {
                        let lo = hex4([*e, *f, *g, *h])?;
                        if !(0xDC00..=0xDFFF).contains(&lo) {
                            return Err(BAD);
                        }
                        (0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00), 11)
                    }
                    _ => return Err(BAD),
                },
                _ => (hi, 5),
            };
            // Lone low surrogates fail here: `from_u32` rejects 0xDC00..=0xDFFF.
            return Ok((char::from_u32(code).ok_or(BAD)?, used));
        }
        [b'"', ..] => '"',
        [b'\\', ..] => '\\',
        [b'/', ..] => '/',
        [b'b', ..] => '\u{8}',
        [b'f', ..] => '\u{c}',
        [b'n', ..] => '\n',
        [b'r', ..] => '\r',
        [b't', ..] => '\t',
        _ => return Err(BAD),
    };
    Ok((c, 1))
}

/// Owned string from an escaped span: every escape, surrogate pairs; lone surrogate is malformed.
pub fn unescape(raw: &[u8]) -> Result<Box<str>, ScanError> {
    let mut rest =
        std::str::from_utf8(raw).map_err(|_| ScanError::Malformed(ProtocolReason::Utf8))?;
    // No escape: one exact allocation (R9.2 changed-tick bound).
    if !raw.contains(&b'\\') {
        return Ok(rest.into());
    }
    let mut out = String::with_capacity(raw.len());
    while let Some(i) = rest.find('\\') {
        let (c, used) = escape(rest.as_bytes().get(i + 1..).unwrap_or_default())?;
        out.push_str(rest.get(..i).ok_or(BAD)?);
        out.push(c);
        rest = rest.get(i + 1 + used..).ok_or(BAD)?;
    }
    out.push_str(rest);
    Ok(out.into_boxed_str())
}

/// Integer value of a number token; `None` if it has a fraction, exponent or overflows.
pub fn parse_i64(raw: &[u8]) -> Option<i64> {
    let (neg, digits) = match raw {
        [b'-', rest @ ..] => (true, rest),
        _ => (false, raw),
    };
    if digits.is_empty() || (digits.len() > 1 && digits.starts_with(b"0")) {
        return None;
    }
    digits.iter().try_fold(0i64, |v, &d| {
        if !d.is_ascii_digit() {
            return None;
        }
        let d = i64::from(d - b'0');
        let v = v.checked_mul(10)?;
        if neg {
            v.checked_sub(d)
        } else {
            v.checked_add(d)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::Value;

    const UTF8: ScanError = ScanError::Malformed(ProtocolReason::Utf8);
    const DEEP: ScanError = ScanError::Cap(JsonType::TooDeep);
    const LONG: ScanError = ScanError::Cap(JsonType::TooLong);
    const MANY: ScanError = ScanError::Cap(JsonType::TooMany);

    /// Whole document to a `Value` through the scanner; a duplicate key keeps the last value.
    fn to_value(line: &[u8]) -> Result<Value, ScanError> {
        let mut s = Scanner::new(line)?;
        let v = build(&mut s)?;
        s.finish()?;
        Ok(v)
    }

    fn build(s: &mut Scanner<'_>) -> Result<Value, ScanError> {
        let src = s.src();
        Ok(match s.next_token()?.ok_or(BAD)? {
            Token::ObjStart => {
                let mut m = serde_json::Map::new();
                while let Some(k) = s.next_key()? {
                    let v = build(s)?;
                    m.insert(unescape(k.bytes(src))?.into(), v);
                }
                Value::Object(m)
            }
            Token::ArrStart => {
                let mut a = Vec::new();
                while s.next_elem(u32::try_from(a.len()).unwrap())? {
                    a.push(build(s)?);
                }
                Value::Array(a)
            }
            Token::Str(sp) => Value::String(unescape(sp.bytes(src))?.into()),
            Token::Num(sp) => {
                let raw = sp.bytes(src);
                // serde_json rejects out-of-range floats (1e400); the scanner leaves floats unread.
                let v: Value = serde_json::from_slice(raw).map_err(|_| BAD)?;
                let want = if raw == b"-0" { Some(0) } else { v.as_i64() };
                assert_eq!(
                    parse_i64(raw),
                    want,
                    "parse_i64 {:?}",
                    String::from_utf8_lossy(raw)
                );
                v
            }
            Token::Bool(b) => Value::Bool(b),
            Token::Null => Value::Null,
            Token::ObjEnd | Token::ArrEnd | Token::Key(_) => return Err(BAD),
        })
    }

    /// Accept/reject agreement with serde_json and equal values; caps are ours only.
    fn agree(doc: &[u8]) -> Result<(), TestCaseError> {
        let theirs = serde_json::from_slice::<Value>(doc);
        match (to_value(doc), theirs) {
            (Ok(a), Ok(b)) => prop_assert_eq!(a, b),
            (Err(ScanError::Cap(_)), _) | (Err(ScanError::Malformed(_)), Err(_)) => {}
            (a, b) => prop_assert!(
                false,
                "disagree on {:?}: ours {:?}, serde {:?}",
                String::from_utf8_lossy(doc),
                a,
                b
            ),
        }
        Ok(())
    }

    fn tokens(doc: &str) -> Result<Vec<Token>, ScanError> {
        let mut s = Scanner::new(doc.as_bytes())?;
        let mut out = Vec::new();
        while let Some(t) = s.next_token()? {
            out.push(t);
        }
        s.finish()?;
        Ok(out)
    }

    fn nested(depth: usize, obj: bool) -> String {
        let (open, close) = if obj { (r#"{"k":"#, "}") } else { ("[", "]") };
        format!("{}0{}", open.repeat(depth), close.repeat(depth))
    }

    #[test]
    fn token_table() {
        let sp = |start, end| Span { start, end };
        assert_eq!(
            tokens(r#" {"a" : [1,"x",true,false,null], "b":{}} "#),
            Ok(vec![
                Token::ObjStart,
                Token::Key(sp(3, 4)),
                Token::ArrStart,
                Token::Num(sp(9, 10)),
                Token::Str(sp(12, 13)),
                Token::Bool(true),
                Token::Bool(false),
                Token::Null,
                Token::ArrEnd,
                Token::Key(sp(34, 35)),
                Token::ObjStart,
                Token::ObjEnd,
                Token::ObjEnd,
            ])
        );
        assert_eq!(tokens("\"x\"\r\n"), Ok(vec![Token::Str(sp(1, 2))]));
        for bad in [
            "",
            " ",
            "{",
            "[1,]",
            r#"{"a":1,}"#,
            r#"{"a"}"#,
            r#"{a:1}"#,
            "[1 2]",
            "{} x",
            "1 2",
            "tru",
            "nul",
            "01",
            "-",
            "1.",
            ".5",
            "+1",
            "1e",
            "1e+",
            "\"abc",
            "\"\t\"",
            r#""\x""#,
            r#""\u12""#,
            r#""\u12g4""#,
            "]",
            "[}",
            r#"{"a":1]"#,
            "\u{feff}{}",
        ] {
            assert_eq!(tokens(bad), Err(BAD), "{bad:?}");
        }
        assert_eq!(tokens("[\"\u{e9}\u{1f600}\"]").map(|t| t.len()), Ok(3));
        assert_eq!(Scanner::new(b"[\"\xff\"]").err(), Some(UTF8));
        assert_eq!(Scanner::new(b"{}\xc3").err(), Some(UTF8));
    }

    #[test]
    fn escapes_and_surrogates() {
        let ok = [
            (r#"\"\\\/\b\f\n\r\t"#, "\"\\/\u{8}\u{c}\n\r\t"),
            (r#"\u0041\u00e9\u20AC"#, "A\u{e9}\u{20ac}"),
            (r#"\ud83d\ude00"#, "\u{1f600}"),
            (r#"\uDBFF\uDFFF"#, "\u{10ffff}"),
            (r"C:\\Users\\x", r"C:\Users\x"),
            ("plain \u{e9}", "plain \u{e9}"),
            ("", ""),
        ];
        for (raw, want) in ok {
            assert_eq!(unescape(raw.as_bytes()).as_deref(), Ok(want), "{raw}");
            assert!(tokens(&format!("\"{raw}\"")).is_ok(), "{raw}");
        }
        for raw in [
            r"\ud83d",
            r"\ude00",
            r"\ud83d\u0041",
            r"\ud83dx",
            r"\ud83d\ud83d",
            r"\x",
            r"\u12",
            "\\",
        ] {
            assert_eq!(unescape(raw.as_bytes()), Err(BAD), "{raw}");
            assert_eq!(tokens(&format!("\"{raw}\"")), Err(BAD), "{raw}");
        }
        assert_eq!(unescape(b"\xff"), Err(UTF8));
    }

    #[test]
    fn numbers_and_caps() {
        let cases = [
            ("0", Some(0)),
            ("-0", Some(0)),
            ("-9223372036854775808", Some(i64::MIN)),
            ("9223372036854775807", Some(i64::MAX)),
            ("9223372036854775808", None),
            ("-9223372036854775809", None),
            ("18446744073709551615", None),
            ("1.5", None),
            ("1e3", None),
            ("-1.25E-7", None),
        ];
        for (raw, want) in cases {
            assert_eq!(parse_i64(raw.as_bytes()), want, "{raw}");
            assert_eq!(tokens(raw).map(|t| t.len()), Ok(1), "{raw}");
        }
        for raw in ["", "-", "01", "+1", "1a", "--1"] {
            assert_eq!(parse_i64(raw.as_bytes()), None, "{raw}");
        }
        let n32 = "1".repeat(MAX_NUMBER);
        assert!(tokens(&n32).is_ok());
        assert_eq!(tokens(&format!("{n32}1")), Err(LONG));
        assert_eq!(tokens(&format!("-{n32}")), Err(LONG));
        assert_eq!(tokens(&format!("[0.{}]", "0".repeat(31))), Err(LONG));

        for obj in [false, true] {
            assert!(tokens(&nested(64, obj)).is_ok());
            assert_eq!(tokens(&nested(65, obj)), Err(DEEP));
        }

        let rows = |n: usize| format!("[{}]", vec!["0"; n].join(","));
        let count = |doc: &str| {
            let mut s = Scanner::new(doc.as_bytes())?;
            assert_eq!(s.next_token()?, Some(Token::ArrStart));
            let mut i = 0;
            while s.next_elem(i)? {
                s.skip_value()?;
                i += 1;
            }
            s.finish().map(|()| i)
        };
        assert_eq!(count(&rows(0)), Ok(0));
        assert_eq!(count(&rows(10_000)), Ok(10_000));
        assert_eq!(count(&rows(10_001)), Err(MANY));
    }

    #[test]
    fn skip_value_and_helpers() {
        let doc = br#"{"a": {"b":[1,"}"]} , "c":"x\"y","d":[]}"#;
        let mut s = Scanner::new(doc).unwrap();
        assert_eq!(s.next_token(), Ok(Some(Token::ObjStart)));
        let mut seen = Vec::new();
        while let Some(k) = s.next_key().unwrap() {
            let v = s.skip_value().unwrap();
            seen.push((k.bytes(doc).to_vec(), v.bytes(doc).to_vec()));
        }
        s.finish().unwrap();
        let want: Vec<(Vec<u8>, Vec<u8>)> =
            [("a", r#"{"b":[1,"}"]}"#), ("c", r#""x\"y""#), ("d", "[]")]
                .iter()
                .map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec()))
                .collect();
        assert_eq!(seen, want);
        // Misuse is an error, never a panic.
        let mut s = Scanner::new(b"[1]").unwrap();
        assert_eq!(s.next_key(), Err(BAD));
        let mut s = Scanner::new(b"{}").unwrap();
        assert_eq!(s.next_elem(0), Err(BAD));
        assert_eq!(s.finish(), Err(BAD));
        assert_eq!(Span { start: 5, end: 99 }.bytes(b"abc"), b"");
    }

    const SAMPLES: [&str; 3] = [
        r#"{"id":"p42","ok":true,"result":{"terminals":[{"handle":"term_00000000-0000-4000-8000-000000000001","tabId":"t1","leafId":"l1","worktreeId":"repo-1::C:\\h\\u\\seg-1","connected":true,"writable":false,"lastOutputAt":1731800000000,"preview":"caf\u00e9 \ud83d\ude00","resource":{"archive":{"a":[1,2.5e3,null]}}}],"totalCount":1,"truncated":false},"_meta":{"runtimeId":"rt-1"}}"#,
        r#"{"id":"p7","ok":false,"error":{"code":"terminal_handle_stale","message":"gone \"x\""},"_meta":{"runtimeId":"rt-1"}}"#,
        r#"{"result":{"messages":[{"id":"msg_01","sequence":-9223372036854775808,"type":"worker_done","from":null,"payload":{"x":[[[]]],"y":{}}}],"page":{"hasMore":true,"cursor":"cursor-1"}},"keepalive":false}"#,
    ];

    /// Byte flip, insert, delete, truncate, or duplicate a span.
    fn mutate(doc: &[u8], op: u8, a: usize, b: usize, byte: u8) -> Vec<u8> {
        let mut v = doc.to_vec();
        let n = v.len().max(1);
        let (a, b) = (a % n, b % n);
        let (lo, hi) = (a.min(b), a.max(b).min(v.len()));
        match op % 5 {
            0 => {
                if let Some(x) = v.get_mut(a) {
                    *x ^= byte.max(1);
                }
            }
            1 => v.insert(a.min(v.len()), byte),
            2 => {
                if a < v.len() {
                    v.remove(a);
                }
            }
            3 => v.truncate(a),
            _ => {
                let dup = v[lo..hi].to_vec();
                v.splice(hi..hi, dup);
            }
        }
        v
    }

    /// Drives every entry point; any panic fails the property.
    fn exercise(line: &[u8]) {
        if let Ok(mut s) = Scanner::new(line) {
            let src = s.src();
            loop {
                match s.next_token() {
                    Ok(Some(Token::Str(sp) | Token::Key(sp))) => {
                        let _ = unescape(sp.bytes(src));
                    }
                    Ok(Some(Token::Num(sp))) => {
                        let _ = parse_i64(sp.bytes(src));
                    }
                    Ok(Some(_)) => {}
                    Ok(None) | Err(_) => break,
                }
            }
            let _ = s.finish();
            let _ = (s.next_token(), s.skip_value(), s.next_key(), s.next_elem(0));
        }
        if let Ok(mut s) = Scanner::new(line) {
            let _ = s.skip_value().and_then(|_| s.finish());
        }
        let _ = to_value(line);
        let _ = unescape(line);
        let _ = parse_i64(line);
    }

    fn ws() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec!["", "", " ", "\n", "\t", "\r\n "])
    }

    fn json_string() -> impl Strategy<Value = String> {
        let piece = prop_oneof![
            "[a-zA-Z0-9 ]{0,4}".boxed(),
            any::<char>()
                .prop_filter("no quote/backslash/control", |c| {
                    !matches!(c, '"' | '\\') && *c >= ' '
                })
                .prop_map(String::from)
                .boxed(),
            prop::sample::select(vec![
                r#"\""#,
                r"\\",
                r"\/",
                r"\b",
                r"\f",
                r"\n",
                r"\r",
                r"\t",
                r"\u0000",
                r"\u001f",
                r"\u00E9",
                r"\uFFFF",
                r"\ud83d\ude00",
                r"\uDBFF\uDFFF",
                r"\uD800\uDC00",
                // Invalid forms: both sides must reject.
                r"\ud83d",
                r"\ude00",
                r"\ud83d\u0041",
                r"\x",
                r"\u12",
                "\u{1}",
            ])
            .prop_map(String::from)
            .boxed(),
            (0u32..0xD800).prop_map(|c| format!("\\u{c:04x}")).boxed(),
            (0xD800u32..0xDC00, 0xDC00u32..0xE000)
                .prop_map(|(h, l)| format!("\\u{h:04X}\\u{l:04x}"))
                .boxed(),
        ];
        prop::collection::vec(piece, 0..6).prop_map(|p| format!("\"{}\"", p.concat()))
    }

    fn json_number() -> impl Strategy<Value = String> {
        prop_oneof![
            any::<i64>().prop_map(|n| n.to_string()),
            any::<u64>().prop_map(|n| n.to_string()),
            any::<f64>()
                .prop_filter("finite", |f| f.is_finite())
                .prop_map(|f| format!("{f:e}")),
            prop::sample::select(vec![
                "0",
                "-0",
                "-0.0",
                "1e5",
                "1E+5",
                "-1.5e-3",
                "1e400",
                "-1e400",
                "1e-400",
                "-9223372036854775808",
                "9223372036854775807",
                "18446744073709551615",
                "18446744073709551616",
                "-9223372036854775809",
                "12345678901234567890123456789012",
                "-1234567890123456789012345678901",
                "1.234567890123456789012345678901",
                "123456789012345678901234567890123",
                "01",
                "1.",
                "+1",
                ".5",
                "-",
            ])
            .prop_map(String::from),
        ]
    }

    fn json_doc() -> impl Strategy<Value = String> {
        let leaf = prop_oneof![
            json_number(),
            json_string(),
            prop::sample::select(vec!["true", "false", "null"]).prop_map(String::from),
        ];
        leaf.prop_recursive(6, 64, 5, |inner| {
            let key = prop_oneof![
                prop::sample::select(vec![r#""id""#, r#""a""#, r#""\u0061""#])
                    .prop_map(String::from),
                json_string(),
            ];
            prop_oneof![
                prop::collection::vec((ws(), inner.clone(), ws()), 0..5).prop_map(|v| {
                    let items: Vec<String> =
                        v.iter().map(|(a, x, b)| format!("{a}{x}{b}")).collect();
                    format!("[{}]", items.join(","))
                }),
                prop::collection::vec((key, ws(), inner), 0..5).prop_map(|v| {
                    let items: Vec<String> =
                        v.iter().map(|(k, w, x)| format!("{k}{w}:{w}{x}")).collect();
                    format!("{{{}}}", items.join(","))
                }),
            ]
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]
        #[test]
        fn robust_random_bytes(bytes in prop::collection::vec(any::<u8>(), 0..=65_536)) {
            exercise(&bytes);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]
        #[test]
        fn robust_sample_mutations(
            doc in prop::sample::select(SAMPLES.to_vec()),
            ops in prop::collection::vec((any::<u8>(), any::<usize>(), any::<usize>(), any::<u8>()), 1..4),
        ) {
            let mut d = doc.as_bytes().to_vec();
            for (op, a, b, byte) in ops {
                d = mutate(&d, op, a, b, byte);
            }
            exercise(&d);
            agree(&d)?;
        }

        #[test]
        fn differential_generated(doc in json_doc(), pre in ws(), post in ws()) {
            let line = format!("{pre}{doc}{post}");
            exercise(line.as_bytes());
            agree(line.as_bytes())?;
        }

        #[test]
        fn differential_mutated(doc in json_doc(), op in any::<u8>(), a in any::<usize>(), b in any::<usize>(), byte in any::<u8>()) {
            let d = mutate(doc.as_bytes(), op, a, b, byte);
            exercise(&d);
            agree(&d)?;
        }

        #[test]
        fn differential_depth(depth in 0usize..=70, obj in any::<bool>()) {
            let doc = nested(depth, obj);
            if depth <= 64 {
                prop_assert_eq!(to_value(doc.as_bytes()).ok(), serde_json::from_str::<Value>(&doc).ok());
            } else {
                prop_assert_eq!(to_value(doc.as_bytes()), Err(DEEP));
            }
        }
    }

    #[test]
    fn samples_match_serde() {
        for doc in SAMPLES {
            assert!(to_value(doc.as_bytes()).is_ok(), "{doc}");
            agree(doc.as_bytes()).unwrap();
        }
    }
}
