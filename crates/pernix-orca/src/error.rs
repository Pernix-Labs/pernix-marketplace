//! Read errors (design "Error Handling").

use std::{fmt, io};

use crate::method::Method;
use crate::route::Reason;
use crate::snapshot::Path;

/// One failed read. Never a panic and never returned from `tick`: it updates routes and state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    pub method: Method,
    pub path: Path,
    pub kind: ErrorKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// From `Method::from_name` only (DD9). Nothing was sent.
    NotAllowed,
    Discovery(Reason),
    Connect(io::ErrorKind),
    Timeout,
    TooLarge {
        cap: u32,
    },
    Protocol(ProtocolReason),
    /// `message` is token-scrubbed and capped before storage.
    Remote {
        code: Box<str>,
        message: Box<str>,
    },
    /// `path` like `terminals[3].handle`; caps report `got` = `TooDeep | TooLong | TooMany`.
    Shape {
        path: Box<str>,
        expected: JsonType,
        got: JsonType,
    },
    CliNotFound,
    CliSpawn(io::ErrorKind),
    CliTimeout,
    CliTooLarge,
    CliBadOutput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolReason {
    NotJson,
    IdMismatch,
    Envelope,
    Eof,
    Utf8,
}

/// First row a read dropped for row-level drift (R4.2): innermost field key, expected, got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowDrop {
    pub key: &'static str,
    pub expected: JsonType,
    pub got: JsonType,
}

/// JSON value kinds named in `Shape` errors, plus the cap and absence kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonType {
    Null,
    Bool,
    Num,
    Str,
    Arr,
    Obj,
    /// Expected only: any present value, null allowed.
    Any,
    /// Got only: the field is absent.
    Missing,
    TooDeep,
    TooLong,
    TooMany,
}

impl ErrorKind {
    /// The reason word this error routes and reports as (design "State").
    pub fn reason(&self) -> Reason {
        match self {
            ErrorKind::NotAllowed | ErrorKind::Protocol(_) => Reason::Protocol,
            ErrorKind::Discovery(r) => *r,
            ErrorKind::Connect(_) => Reason::Unreachable,
            ErrorKind::Timeout => Reason::Timeout,
            ErrorKind::TooLarge { .. } => Reason::TooLarge,
            ErrorKind::Remote { .. } => Reason::Remote,
            ErrorKind::Shape { .. } => Reason::Shape,
            ErrorKind::CliNotFound => Reason::CliNotFound,
            ErrorKind::CliSpawn(_) | ErrorKind::CliTooLarge | ErrorKind::CliBadOutput => {
                Reason::CliFailed
            }
            ErrorKind::CliTimeout => Reason::CliTimeout,
        }
    }
}

impl fmt::Display for JsonType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            JsonType::Null => "null",
            JsonType::Bool => "bool",
            JsonType::Num => "number",
            JsonType::Str => "string",
            JsonType::Arr => "array",
            JsonType::Obj => "object",
            JsonType::Any => "any",
            JsonType::Missing => "missing",
            JsonType::TooDeep => "too deep",
            JsonType::TooLong => "too long",
            JsonType::TooMany => "too many",
        })
    }
}

impl fmt::Display for ProtocolReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ProtocolReason::NotJson => "not json",
            ProtocolReason::IdMismatch => "id mismatch",
            ProtocolReason::Envelope => "bad envelope",
            ProtocolReason::Eof => "eof",
            ProtocolReason::Utf8 => "invalid utf-8",
        })
    }
}

/// Method, path and reason words only; the remote message is left to `Debug` (R8.5).
impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} via {}: ", self.method, self.path)?;
        match &self.kind {
            ErrorKind::NotAllowed => f.write_str("not allowed"),
            ErrorKind::Discovery(r) => write!(f, "discovery {r}"),
            ErrorKind::Connect(k) => write!(f, "connect {k}"),
            ErrorKind::Timeout => f.write_str("timeout"),
            ErrorKind::TooLarge { cap } => write!(f, "response over {cap} bytes"),
            ErrorKind::Protocol(r) => write!(f, "protocol {r}"),
            ErrorKind::Remote { code, .. } => write!(f, "remote {code}"),
            ErrorKind::Shape {
                path,
                expected,
                got,
            } => write!(f, "shape {path}: expected {expected}, got {got}"),
            ErrorKind::CliNotFound => f.write_str("cli not found"),
            ErrorKind::CliSpawn(k) => write!(f, "cli spawn {k}"),
            ErrorKind::CliTimeout => f.write_str("cli timeout"),
            ErrorKind::CliTooLarge => f.write_str("cli output too large"),
            ErrorKind::CliBadOutput => f.write_str("cli bad output"),
        }
    }
}

impl std::error::Error for ReadError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_method_path_and_reason() {
        let e = ReadError {
            method: Method::TerminalList,
            path: Path::Socket,
            kind: ErrorKind::Shape {
                path: "terminals[3].handle".into(),
                expected: JsonType::Str,
                got: JsonType::Num,
            },
        };
        assert_eq!(
            e.to_string(),
            "terminal.list via socket: shape terminals[3].handle: expected string, got number"
        );
        assert_eq!(e.kind.reason(), Reason::Shape);
    }
}
