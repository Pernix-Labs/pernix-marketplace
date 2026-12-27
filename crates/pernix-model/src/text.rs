//! Bounded text: `InlineStr<N>`, shape and limit validators, hashes (R1.4-1.6, R15.1, design D4).

use serde::{Deserialize, Serialize};

use core::fmt;

use crate::id::decode_hex;
use crate::models;

/// Text field a validator checks. Named in every `TextError`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextField {
    Title,
    Reason,
    Quote,
    Body,
    Branch,
    WorktreePath,
    FileName,
    Handle,
    AgentName,
    ModelName,
    DispatchId,
    TaskId,
    RepoKey,
    ProjectKey,
    IdemKey,
    GitSha,
    ContentHash,
    Machine,
}

/// Which limit the input broke.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum TextError {
    /// Shorter than `min` (bytes, or chars for a title).
    TooShort { field: TextField, min: usize },
    /// Longer than `max` (bytes, or chars for a title).
    TooLong { field: TextField, max: usize },
    /// Length fits but a char, prefix or segment is not allowed.
    Shape { field: TextField },
}

/// `Copy` ASCII string of at most `N` bytes (`N <= 255`), validated on construction.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct InlineStr<const N: usize> {
    len: u8,
    buf: [u8; N],
}

impl<const N: usize> InlineStr<N> {
    /// `None` if `s` is not ASCII or longer than `N` (or 255).
    pub fn new(s: &str) -> Option<Self> {
        if !s.is_ascii() {
            return None;
        }
        let len = u8::try_from(s.len()).ok()?;
        let mut buf = [0u8; N];
        buf.get_mut(..s.len())?.copy_from_slice(s.as_bytes());
        Some(Self { len, buf })
    }

    pub fn as_str(&self) -> &str {
        // Construction guarantees ASCII within bounds, so the fallback is unreachable.
        self.buf
            .get(..usize::from(self.len))
            .and_then(|b| core::str::from_utf8(b).ok())
            .unwrap_or_default()
    }
}

impl<const N: usize> fmt::Debug for InlineStr<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<const N: usize> fmt::Display for InlineStr<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Orca terminal handle: `term_` + `[0-9a-f-]{1,43}`.
pub type Handle = InlineStr<48>;
/// `[a-z0-9-]{1,24}`.
pub type AgentName = InlineStr<24>;
/// `ctx_` + 12 lowercase hex.
pub type DispatchId = InlineStr<16>;
/// `task_` + 12 lowercase hex.
pub type TaskId = InlineStr<17>;
/// Orca repo id, `[A-Za-z0-9._:/-]{1,64}`.
pub type RepoKey = InlineStr<64>;
/// Same shape as `RepoKey`.
pub type ProjectKey = InlineStr<64>;
/// Idempotency key, `[A-Za-z0-9_-]{1,36}`.
pub type IdemKey = InlineStr<36>;
pub type MachineName = InlineStr<64>;

/// `prefix` then `min..=max` bytes each passing `ok`.
fn shaped<const N: usize>(
    field: TextField,
    s: &str,
    prefix: &str,
    min: usize,
    max: usize,
    ok: fn(u8) -> bool,
) -> Result<InlineStr<N>, TextError> {
    let rest = s.strip_prefix(prefix).ok_or(TextError::Shape { field })?;
    bytes_in(field, rest, min, max)?;
    if !rest.bytes().all(ok) {
        return Err(TextError::Shape { field });
    }
    InlineStr::new(s).ok_or(TextError::TooLong { field, max: N })
}

const fn lower_hex(c: u8) -> bool {
    matches!(c, b'0'..=b'9' | b'a'..=b'f')
}

pub fn parse_handle(s: &str) -> Result<Handle, TextError> {
    shaped(TextField::Handle, s, "term_", 1, 43, |c| {
        lower_hex(c) || c == b'-'
    })
}

pub fn parse_agent_name(s: &str) -> Result<AgentName, TextError> {
    shaped(TextField::AgentName, s, "", 1, 24, |c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'
    })
}

/// Model name (custom-models D3). `Copy`, 33 bytes: the name inline when it has the old shape
/// `[a-z0-9.-]{1,32}`, else the token of the name (`models::intern`). `as_str` and `Display` give
/// the name, inside `models::stored` the token.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelName(InlineStr<32>);

impl ModelName {
    /// `parse_model_name` without the reason of a refusal.
    pub fn new(s: &str) -> Option<Self> {
        parse_model_name(s).ok()
    }

    pub fn as_str(&self) -> &str {
        let stored = self.0.as_str();
        if models::is_stored() {
            return stored;
        }
        models::name_of(stored).unwrap_or(stored)
    }
}

impl fmt::Debug for ModelName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Display for ModelName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The old shape `[a-z0-9.-]{1,32}` stays as it is. Any other name of 1-128 printable ASCII
/// chars without a space is interned and held as its token.
pub fn parse_model_name(s: &str) -> Result<ModelName, TextError> {
    let field = TextField::ModelName;
    if !s.is_empty()
        && s.len() <= 32
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'.')
    {
        return InlineStr::new(s)
            .map(ModelName)
            .ok_or(TextError::TooLong { field, max: 32 });
    }
    bytes_in(field, s, 1, 128)?;
    if !s.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(TextError::Shape { field });
    }
    let token = models::intern(s);
    InlineStr::new(&token)
        .map(ModelName)
        .ok_or(TextError::Shape { field })
}

pub fn parse_dispatch_id(s: &str) -> Result<DispatchId, TextError> {
    shaped(TextField::DispatchId, s, "ctx_", 12, 12, lower_hex)
}

pub fn parse_task_id(s: &str) -> Result<TaskId, TextError> {
    shaped(TextField::TaskId, s, "task_", 12, 12, lower_hex)
}

const fn repo_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b':' | b'/' | b'-')
}

pub fn parse_repo_key(s: &str) -> Result<RepoKey, TextError> {
    shaped(TextField::RepoKey, s, "", 1, 64, repo_char)
}

pub fn parse_project_key(s: &str) -> Result<ProjectKey, TextError> {
    shaped(TextField::ProjectKey, s, "", 1, 64, repo_char)
}

pub fn parse_idem_key(s: &str) -> Result<IdemKey, TextError> {
    shaped(TextField::IdemKey, s, "", 1, 36, |c| {
        c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
    })
}

/// Refusals reuse `TextField::Body` (no new `TextField` member, R12.3).
pub fn parse_machine_name(s: &str) -> Result<MachineName, TextError> {
    if !s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric) {
        return Err(TextError::Shape {
            field: TextField::Body,
        });
    }
    shaped(TextField::Body, s, "", 1, 64, |c| {
        c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')
    })
}

fn bytes_in(field: TextField, s: &str, min: usize, max: usize) -> Result<(), TextError> {
    if s.len() < min {
        Err(TextError::TooShort { field, min })
    } else if s.len() > max {
        Err(TextError::TooLong { field, max })
    } else {
        Ok(())
    }
}

/// Title: 1-120 chars after trim. Returns the trimmed title (R1.4).
pub fn check_title(s: &str) -> Result<&str, TextError> {
    let field = TextField::Title;
    let t = s.trim();
    match t.chars().count() {
        0 => Err(TextError::TooShort { field, min: 1 }),
        121.. => Err(TextError::TooLong { field, max: 120 }),
        _ => Ok(t),
    }
}

/// Reason: 1-2048 B, not blank (R1.6).
pub fn check_reason(s: &str) -> Result<&str, TextError> {
    let field = TextField::Reason;
    bytes_in(field, s, 1, 2048)?;
    if s.trim().is_empty() {
        return Err(TextError::TooShort { field, min: 1 });
    }
    Ok(s)
}

/// Verbatim human quote: 1-8192 B, not blank.
pub fn check_quote(s: &str) -> Result<&str, TextError> {
    check_quote_stored(s)?;
    if s.trim().is_empty() {
        return Err(TextError::TooShort {
            field: TextField::Quote,
            min: 1,
        });
    }
    Ok(s)
}

/// A quote read back from a stored event: the size rule only. A verbal approval stored before
/// the blank check may hold a blank quote, and it must still load.
pub fn check_quote_stored(s: &str) -> Result<&str, TextError> {
    bytes_in(TextField::Quote, s, 1, 8192).map(|()| s)
}

/// Markdown body (description, post, note): 0-65536 B, stored verbatim (R15.1).
pub fn check_body(s: &str) -> Result<&str, TextError> {
    bytes_in(TextField::Body, s, 0, 65536).map(|()| s)
}

/// Foreman message text: a body (65536 B) that is not blank.
pub fn check_message_text(s: &str) -> Result<&str, TextError> {
    let s = check_body(s)?;
    if s.trim().is_empty() {
        return Err(TextError::TooShort {
            field: TextField::Body,
            min: 1,
        });
    }
    Ok(s)
}

/// Foreman message question, answer or result: 1-8192 B, not blank.
pub fn check_message_note(s: &str) -> Result<&str, TextError> {
    let field = TextField::Body;
    bytes_in(field, s, 1, 8192)?;
    if s.trim().is_empty() {
        return Err(TextError::TooShort { field, min: 1 });
    }
    Ok(s)
}

/// Branch: 1-255 B, no whitespace or control, no `..`, no leading `-`,
/// no trailing `/` or `.lock`.
pub fn check_branch(s: &str) -> Result<&str, TextError> {
    let field = TextField::Branch;
    bytes_in(field, s, 1, 255)?;
    let bad = s
        .bytes()
        .any(|c| c.is_ascii_whitespace() || c.is_ascii_control())
        || s.contains("..")
        || s.starts_with('-')
        || s.ends_with('/')
        || s.ends_with(".lock");
    if bad {
        Err(TextError::Shape { field })
    } else {
        Ok(s)
    }
}

/// Worktree path: 1-1024 B.
pub fn check_worktree_path(s: &str) -> Result<&str, TextError> {
    bytes_in(TextField::WorktreePath, s, 1, 1024).map(|()| s)
}

/// Context pointer path (project-store R3.3): 1-4096 B, repo-relative, no `..`, `\\`, drive
/// prefix or control char. Refusals name `Body` (no new `TextField` member).
pub fn check_context_path(s: &str) -> Result<&str, TextError> {
    let field = TextField::Body;
    bytes_in(field, s, 1, 4096)?;
    let b = s.as_bytes();
    let drive = b.get(1) == Some(&b':') && b.first().is_some_and(u8::is_ascii_alphabetic);
    if s.starts_with('/')
        || drive
        || s.contains("..")
        || s.contains('\\')
        || s.chars().any(char::is_control)
    {
        return Err(TextError::Shape { field });
    }
    Ok(s)
}

/// Context pointer link (project-store R3.3): 1-4096 B, `https://` or `http://`, no control char.
pub fn check_context_link(s: &str) -> Result<&str, TextError> {
    let field = TextField::Body;
    bytes_in(field, s, 1, 4096)?;
    if !(s.starts_with("https://") || s.starts_with("http://")) || s.chars().any(char::is_control) {
        return Err(TextError::Shape { field });
    }
    Ok(s)
}

/// Context `why`: a reason on one line (project-store R3.3).
pub fn check_context_why(s: &str) -> Result<&str, TextError> {
    if s.contains(['\n', '\r']) {
        return Err(TextError::Shape {
            field: TextField::Reason,
        });
    }
    check_reason(s)
}

/// One line of 1-`max` B, not blank, no control characters.
fn one_line(field: TextField, s: &str, max: usize) -> Result<&str, TextError> {
    bytes_in(field, s, 1, max)?;
    if s.trim().is_empty() || s.chars().any(char::is_control) {
        return Err(TextError::Shape { field });
    }
    Ok(s)
}

/// Note title: one line, 1-120 B, not blank.
pub fn check_note_title(s: &str) -> Result<&str, TextError> {
    one_line(TextField::Title, s, 120)
}

/// Note text: 1-2048 B, not blank.
pub fn check_note_text(s: &str) -> Result<&str, TextError> {
    let field = TextField::Body;
    bytes_in(field, s, 1, 2048)?;
    if s.trim().is_empty() {
        return Err(TextError::Shape { field });
    }
    Ok(s)
}

/// Note machine label: one line, 1-64 B, not blank.
pub fn check_note_machine(s: &str) -> Result<&str, TextError> {
    one_line(TextField::Machine, s, 64)
}

/// File name: 1-255 B, no `/` or `\`.
pub fn check_file_name(s: &str) -> Result<&str, TextError> {
    let field = TextField::FileName;
    bytes_in(field, s, 1, 255)?;
    if s.contains(['/', '\\']) {
        Err(TextError::Shape { field })
    } else {
        Ok(s)
    }
}

/// Git object id: SHA-1 (20 B) or SHA-256 (32 B). 33 B, `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct GitSha {
    len: u8,
    raw: [u8; 32],
}

impl GitSha {
    /// Parses 40 or 64 lowercase hex chars.
    pub fn parse(s: &str) -> Result<Self, TextError> {
        let field = TextField::GitSha;
        let len: u8 = match s.len() {
            40 => 20,
            64 => 32,
            _ => return Err(TextError::Shape { field }),
        };
        let mut raw = [0u8; 32];
        let ok = raw
            .get_mut(..usize::from(len))
            .is_some_and(|dst| decode_hex(s.as_bytes(), dst));
        if ok {
            Ok(Self { len, raw })
        } else {
            Err(TextError::Shape { field })
        }
    }

    /// The 20 or 32 raw bytes.
    pub fn as_bytes(&self) -> &[u8] {
        self.raw.get(..usize::from(self.len)).unwrap_or_default()
    }
}

impl fmt::Display for GitSha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_bytes()
            .iter()
            .try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for GitSha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// SHA-256 content hash. `Display` is the first 7 hex chars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash(pub [u8; 32]);

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, ..] = self.0;
        write!(f, "{a:02x}{b:02x}{c:02x}{:x}", d >> 4)
    }
}

/// Visits one string and validates it with `F`; the `String` error becomes the serde error.
pub(crate) struct StrVisitor<F>(pub(crate) F);

impl<T, F: FnOnce(&str) -> Result<T, String>> serde::de::Visitor<'_> for StrVisitor<F> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a string")
    }

    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<T, E> {
        (self.0)(v).map_err(E::custom)
    }
}

impl<const N: usize> Serialize for InlineStr<N> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

crate::ts_as!([const N: usize] InlineStr<N> => String);
crate::ts_as!(ModelName => String);
crate::ts_as!(GitSha => String);
crate::ts_as!(ContentHash => String);

/// Validates through the parser of the alias with this `N`; each alias has its own `N`
/// (`RepoKey` and `ProjectKey` share one shape). Other `N`: ASCII and length only.
impl<'de, const N: usize> serde::Deserialize<'de> for InlineStr<N> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(StrVisitor(|s: &str| {
            let parsed = match N {
                48 => parse_handle(s).map(|v| v.as_str().len()),
                24 => parse_agent_name(s).map(|v| v.as_str().len()),
                16 => parse_dispatch_id(s).map(|v| v.as_str().len()),
                17 => parse_task_id(s).map(|v| v.as_str().len()),
                64 => parse_repo_key(s).map(|v| v.as_str().len()),
                36 => parse_idem_key(s).map(|v| v.as_str().len()),
                _ => Ok(s.len()),
            };
            parsed.map_err(|e| format!("invalid text: {e:?}"))?;
            Self::new(s).ok_or_else(|| format!("invalid text: not ASCII or over {N} bytes"))
        }))
    }
}

impl Serialize for ModelName {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for ModelName {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(StrVisitor(|s: &str| {
            parse_model_name(s).map_err(|e| format!("invalid text: {e:?}"))
        }))
    }
}

impl Serialize for GitSha {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for GitSha {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(StrVisitor(|s: &str| {
            Self::parse(s).map_err(|e| format!("invalid git sha: {e:?}"))
        }))
    }
}

impl ContentHash {
    /// Wire form `sha256:<64 lowercase hex>`.
    pub fn parse(s: &str) -> Result<Self, TextError> {
        let mut raw = [0u8; 32];
        match s.strip_prefix("sha256:") {
            Some(hex) if decode_hex(hex.as_bytes(), &mut raw) => Ok(Self(raw)),
            _ => Err(TextError::Shape {
                field: TextField::ContentHash,
            }),
        }
    }
}

/// `sha256:<64 lowercase hex>` (the 7-char `Display` is for humans).
impl Serialize for ContentHash {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        struct Full<'a>(&'a [u8; 32]);
        impl fmt::Display for Full<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("sha256:")?;
                self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
            }
        }
        s.collect_str(&Full(&self.0))
    }
}

impl<'de> serde::Deserialize<'de> for ContentHash {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(StrVisitor(|s: &str| {
            Self::parse(s).map_err(|e| format!("invalid content hash: {e:?}"))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TextError::{Shape, TooLong, TooShort};

    #[test]
    fn machine_name_table() {
        let max = "a".repeat(64);
        for ok in ["mac-7f3a", "a", "linux-09bc", "A1._-z", max.as_str()] {
            assert_eq!(parse_machine_name(ok).unwrap().as_str(), ok);
        }
        let over = "a".repeat(65);
        for bad in [
            "",
            over.as_str(),
            "mac 7f3a",
            "mac\t1",
            "mac\n1",
            "mac\u{7f}",
            "mac/1",
            "mac\\1",
            "mac-\u{e9}",
            "\u{e9}",
            ".mac",
            "-mac",
            "_mac",
        ] {
            assert!(parse_machine_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn inline_str_bounds() {
        assert_eq!(InlineStr::<4>::new("abcd").unwrap().as_str(), "abcd");
        assert_eq!(InlineStr::<4>::new("").unwrap().as_str(), "");
        assert!(InlineStr::<4>::new("abcde").is_none());
        assert!(InlineStr::<4>::new("é").is_none());
        let big = "a".repeat(256);
        assert!(InlineStr::<300>::new(&big).is_none());
        assert_eq!(
            InlineStr::<300>::new(&big[..255]).unwrap().as_str().len(),
            255
        );
        assert_eq!(InlineStr::<4>::new("ab"), InlineStr::<4>::new("ab"));
        assert_eq!(
            format!("{:?}", InlineStr::<4>::new("ab").unwrap()),
            "\"ab\""
        );
    }

    #[test]
    fn handle() {
        let ok = format!("term_{}", "a".repeat(43));
        assert_eq!(parse_handle(&ok).unwrap().as_str(), ok);
        assert!(parse_handle("term_23bf40da-6520-467c-8067-1e0921d51553").is_ok());
        let f = TextField::Handle;
        assert_eq!(
            parse_handle(&format!("{ok}a")),
            Err(TooLong { field: f, max: 43 })
        );
        assert_eq!(parse_handle("term_"), Err(TooShort { field: f, min: 1 }));
        assert_eq!(parse_handle("tty_ab"), Err(Shape { field: f }));
        assert_eq!(parse_handle("term_AB"), Err(Shape { field: f }));
    }

    #[test]
    fn names() {
        let f = TextField::AgentName;
        assert!(parse_agent_name(&"a".repeat(24)).is_ok());
        assert_eq!(
            parse_agent_name(&"a".repeat(25)),
            Err(TooLong { field: f, max: 24 })
        );
        assert_eq!(parse_agent_name(""), Err(TooShort { field: f, min: 1 }));
        assert_eq!(parse_agent_name("Claude"), Err(Shape { field: f }));
        assert_eq!(parse_agent_name("a.b"), Err(Shape { field: f }));

        let f = TextField::ModelName;
        assert!(parse_model_name("claude-opus-5.5").is_ok());
        assert!(parse_model_name(&"a".repeat(32)).is_ok());
        assert!(parse_model_name("openrouter/anthropic/claude-sonnet-5.5").is_ok());
        assert_eq!(
            parse_model_name(&"a".repeat(129)),
            Err(TooLong { field: f, max: 128 })
        );
        assert_eq!(parse_model_name(""), Err(TooShort { field: f, min: 1 }));
        assert_eq!(parse_model_name("a b"), Err(Shape { field: f }));
    }

    #[test]
    fn dispatch_and_task_ids() {
        let f = TextField::DispatchId;
        assert!(parse_dispatch_id("ctx_9988bce1defc").is_ok());
        assert_eq!(
            parse_dispatch_id("ctx_9988bce1def"),
            Err(TooShort { field: f, min: 12 })
        );
        assert_eq!(
            parse_dispatch_id("ctx_9988bce1defc0"),
            Err(TooLong { field: f, max: 12 })
        );
        assert_eq!(
            parse_dispatch_id("ctx_9988BCE1DEFC"),
            Err(Shape { field: f })
        );
        assert_eq!(
            parse_dispatch_id("task_9988bce1defc"),
            Err(Shape { field: f })
        );

        let f = TextField::TaskId;
        assert!(parse_task_id("task_37bdc1a8564b").is_ok());
        assert_eq!(
            parse_task_id("task_37bdc1a8564"),
            Err(TooShort { field: f, min: 12 })
        );
        assert_eq!(
            parse_task_id("task_37bdc1a8564b0"),
            Err(TooLong { field: f, max: 12 })
        );
        assert_eq!(parse_task_id("task_37bdc1a8564g"), Err(Shape { field: f }));
    }

    #[test]
    fn keys() {
        for (parse, f) in [
            (
                parse_repo_key as fn(&str) -> Result<RepoKey, TextError>,
                TextField::RepoKey,
            ),
            (parse_project_key, TextField::ProjectKey),
        ] {
            assert!(parse("Pernix-Labs/pernix.marketplace:main_1").is_ok());
            assert!(parse(&"a".repeat(64)).is_ok());
            assert_eq!(parse(&"a".repeat(65)), Err(TooLong { field: f, max: 64 }));
            assert_eq!(parse(""), Err(TooShort { field: f, min: 1 }));
            assert_eq!(parse("a b"), Err(Shape { field: f }));
        }
        let f = TextField::IdemKey;
        assert!(parse_idem_key("0b4e7f5a-6c1d-4f7e-9a2b-3c4d5e6f7a8b").is_ok());
        assert_eq!(
            parse_idem_key(&"a".repeat(37)),
            Err(TooLong { field: f, max: 36 })
        );
        assert_eq!(parse_idem_key(""), Err(TooShort { field: f, min: 1 }));
        assert_eq!(parse_idem_key("a.b"), Err(Shape { field: f }));
    }

    #[test]
    fn title() {
        let f = TextField::Title;
        assert_eq!(check_title("  x  "), Ok("x"));
        let max = "é".repeat(120);
        assert_eq!(check_title(&max), Ok(max.as_str()));
        assert_eq!(
            check_title(&"é".repeat(121)),
            Err(TooLong { field: f, max: 120 })
        );
        assert_eq!(check_title(""), Err(TooShort { field: f, min: 1 }));
        assert_eq!(check_title(" \t "), Err(TooShort { field: f, min: 1 }));
    }

    #[test]
    fn byte_limits() {
        let f = TextField::Reason;
        assert!(check_reason("x").is_ok());
        assert!(check_reason(&"x".repeat(2048)).is_ok());
        assert_eq!(
            check_reason(&"x".repeat(2049)),
            Err(TooLong {
                field: f,
                max: 2048
            })
        );
        assert_eq!(check_reason(""), Err(TooShort { field: f, min: 1 }));
        assert_eq!(check_reason("  "), Err(TooShort { field: f, min: 1 }));

        let f = TextField::Quote;
        assert!(check_quote("x").is_ok());
        assert!(check_quote(&"x".repeat(8192)).is_ok());
        assert_eq!(
            check_quote(&"x".repeat(8193)),
            Err(TooLong {
                field: f,
                max: 8192
            })
        );
        assert_eq!(check_quote(""), Err(TooShort { field: f, min: 1 }));
        assert_eq!(check_quote("  "), Err(TooShort { field: f, min: 1 }));
        assert!(check_quote_stored("  ").is_ok());

        let f = TextField::Body;
        assert!(check_body("").is_ok());
        assert!(check_body(&"x".repeat(65536)).is_ok());
        assert_eq!(
            check_body(&"x".repeat(65537)),
            Err(TooLong {
                field: f,
                max: 65536
            })
        );

        let f = TextField::WorktreePath;
        assert!(check_worktree_path("/w").is_ok());
        assert!(check_worktree_path(&"x".repeat(1024)).is_ok());
        assert_eq!(
            check_worktree_path(&"x".repeat(1025)),
            Err(TooLong {
                field: f,
                max: 1024
            })
        );
        assert_eq!(check_worktree_path(""), Err(TooShort { field: f, min: 1 }));
    }

    #[test]
    fn branch() {
        let f = TextField::Branch;
        assert!(check_branch("avataraps/spec-model-rules").is_ok());
        assert!(check_branch("x").is_ok());
        assert!(check_branch(&"x".repeat(255)).is_ok());
        assert_eq!(
            check_branch(&"x".repeat(256)),
            Err(TooLong { field: f, max: 255 })
        );
        assert_eq!(check_branch(""), Err(TooShort { field: f, min: 1 }));
        for bad in ["a b", "a..b", "-a", "a/", "a.lock", "a\tb"] {
            assert_eq!(check_branch(bad), Err(Shape { field: f }), "{bad}");
        }
    }

    #[test]
    fn file_name() {
        let f = TextField::FileName;
        assert!(check_file_name("a.png").is_ok());
        assert!(check_file_name(&"x".repeat(255)).is_ok());
        assert_eq!(
            check_file_name(&"x".repeat(256)),
            Err(TooLong { field: f, max: 255 })
        );
        assert_eq!(check_file_name(""), Err(TooShort { field: f, min: 1 }));
        assert_eq!(check_file_name("a/b"), Err(Shape { field: f }));
        assert_eq!(check_file_name("a\\b"), Err(Shape { field: f }));
    }

    #[test]
    fn git_sha() {
        let f = TextField::GitSha;
        let s1 = "bd41c38".repeat(6);
        let sha1 = &s1[..40];
        let g = GitSha::parse(sha1).unwrap();
        assert_eq!(g.as_bytes().len(), 20);
        assert_eq!(g.to_string(), sha1);
        let s256 = "0123456789abcdef".repeat(4);
        let g = GitSha::parse(&s256).unwrap();
        assert_eq!(g.as_bytes().len(), 32);
        assert_eq!(g.to_string(), s256);
        assert_eq!(GitSha::parse(&s1[..39]), Err(Shape { field: f }));
        assert_eq!(GitSha::parse(&s1[..41]), Err(Shape { field: f }));
        assert_eq!(GitSha::parse(&sha1.to_uppercase()), Err(Shape { field: f }));
        assert_eq!(GitSha::parse(""), Err(Shape { field: f }));
    }

    #[test]
    fn content_hash() {
        let mut h = [0u8; 32];
        h[..4].copy_from_slice(&[0xab, 0xcd, 0xef, 0x12]);
        assert_eq!(ContentHash(h).to_string(), "abcdef1");
    }

    #[test]
    fn serde_forms() {
        let mut h = [0u8; 32];
        h[0] = 0xab;
        let json = serde_json::to_string(&ContentHash(h)).unwrap();
        assert_eq!(json, format!("\"sha256:ab{}\"", "0".repeat(62)));
        assert_eq!(
            serde_json::from_str::<ContentHash>(&json).unwrap(),
            ContentHash(h)
        );
        assert!(serde_json::from_str::<ContentHash>("\"ab00\"").is_err());

        let sha = "0123456789abcdef".repeat(4);
        let g: GitSha = serde_json::from_str(&format!("\"{sha}\"")).unwrap();
        assert_eq!(serde_json::to_string(&g).unwrap(), format!("\"{sha}\""));
        assert!(serde_json::from_str::<GitSha>("\"xyz\"").is_err());

        let m: ModelName = serde_json::from_str("\"claude-opus-5.5\"").unwrap();
        assert_eq!(serde_json::to_string(&m).unwrap(), "\"claude-opus-5.5\"");
        assert!(serde_json::from_str::<ModelName>("\"a b\"").is_err());
        assert!(serde_json::from_str::<Handle>("\"tty_1\"").is_err());
        assert!(serde_json::from_str::<IdemKey>("\"a.b\"").is_err());
        assert!(serde_json::from_str::<RepoKey>("\"a b\"").is_err());
        // The repo-name hint is the CLI's, for repo arguments only.
        let e = serde_json::from_str::<ProjectKey>("\"a b\"").unwrap_err();
        assert!(!e.to_string().contains("repo id"), "{e}");
        assert!(serde_json::from_str::<DispatchId>("\"ctx_9988bce1defc\"").is_ok());
        assert!(serde_json::from_str::<TaskId>("\"task_1\"").is_err());
        assert!(serde_json::from_str::<AgentName>("\"Claude\"").is_err());
    }
}
