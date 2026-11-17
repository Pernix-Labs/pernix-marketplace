//! Zero-allocation pull scanner over one response line (DD2). Task 2 fills the bodies.
#![allow(dead_code, unused_variables)] // stub: task 2 implements, tasks 4, 6, 7 use

use crate::error::{JsonType, ProtocolReason};

/// Nesting deeper than this is `Shape` `TooDeep`.
pub const MAX_DEPTH: u32 = 64;
/// Number tokens longer than this are `Shape` `TooLong`.
pub const MAX_NUMBER: usize = 32;
/// Arrays longer than this are `Shape` `TooMany`.
pub const MAX_ROWS: u32 = 10_000;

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

pub struct Scanner<'a> {
    src: &'a [u8],
    pos: usize,
    depth: u32,
    /// Bit per level: 1 = object, 0 = array.
    stack: u64,
}

impl<'a> Scanner<'a> {
    /// Validates UTF-8 once for the whole line.
    pub fn new(line: &'a [u8]) -> Result<Scanner<'a>, ScanError> {
        todo!()
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    /// Next token, `None` at the end of the top-level value.
    pub fn next_token(&mut self) -> Result<Option<Token>, ScanError> {
        todo!()
    }

    /// Skips the value whose first token is next, returning its span.
    pub fn skip_value(&mut self) -> Result<Span, ScanError> {
        todo!()
    }

    /// Fails on bytes after the top-level value other than whitespace.
    pub fn finish(&mut self) -> Result<(), ScanError> {
        todo!()
    }
}

/// Owned string from an escaped span: every escape, surrogate pairs; lone surrogate is malformed.
pub fn unescape(raw: &[u8]) -> Result<Box<str>, ScanError> {
    todo!()
}

/// Integer value of a number token; `None` if it has a fraction, exponent or overflows.
pub fn parse_i64(raw: &[u8]) -> Option<i64> {
    todo!()
}
