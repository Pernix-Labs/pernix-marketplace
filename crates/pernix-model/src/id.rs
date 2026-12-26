//! Typed 5-byte ids rendered as `<prefix>_<10 lowercase hex>` (R1.1, R1.2, design D5).

use serde::{Deserialize, Serialize};

use core::fmt;
use core::marker::PhantomData;

/// Id kind: fixes the text prefix.
pub trait Kind {
    /// Two-letter prefix before `_`.
    const PREFIX: &'static str;
}

macro_rules! kinds {
    ($($kind:ident $alias:ident $prefix:literal),* $(,)?) => {$(
        #[doc = concat!("Kind marker for `", $prefix, "_` ids.")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $kind {}
        impl Kind for $kind {
            const PREFIX: &'static str = $prefix;
        }
        #[doc = concat!("`", $prefix, "_` id.")]
        pub type $alias = Id<$kind>;
    )*};
}

kinds! {
    ItemK ItemId "it",
    ThreadK ThreadId "th",
    PostK PostId "po",
    AttachmentK AttachmentId "at",
    NoteK NoteId "nt",
    SubmissionK SubmissionId "rc",
    ProjectEventK ProjectEventId "pe",
    MessageK MessageId "ms",
    ConsultK ConsultId "cs",
}

/// 5 caller-supplied random bytes tagged with a kind. 5 B, `Copy`.
pub struct Id<K> {
    raw: [u8; 5],
    _k: PhantomData<fn() -> K>,
}

// Manual impls: derives would wrongly require `K: Trait`.
impl<K> Clone for Id<K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> Copy for Id<K> {}
impl<K> PartialEq for Id<K> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}
impl<K> Eq for Id<K> {}
impl<K> PartialOrd for Id<K> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<K> Ord for Id<K> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}
impl<K> core::hash::Hash for Id<K> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

/// Why an id string was rejected.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IdError {
    /// Missing or wrong `<prefix>_`.
    Prefix,
    /// Not exactly 10 chars after the prefix.
    Length,
    /// A char that is not lowercase hex.
    Hex,
}

impl<K> Id<K> {
    /// Builds an id from caller entropy.
    pub const fn from_raw(raw: [u8; 5]) -> Self {
        Self {
            raw,
            _k: PhantomData,
        }
    }

    /// The raw bytes.
    pub const fn raw(self) -> [u8; 5] {
        self.raw
    }
}

impl<K: Kind> Id<K> {
    /// Parses exactly `<prefix>_<10 lowercase hex>`.
    pub fn parse(s: &str) -> Result<Self, IdError> {
        let hex = s
            .strip_prefix(K::PREFIX)
            .and_then(|r| r.strip_prefix('_'))
            .ok_or(IdError::Prefix)?;
        if hex.len() != 10 {
            return Err(IdError::Length);
        }
        let mut raw = [0u8; 5];
        if !decode_hex(hex.as_bytes(), &mut raw) {
            return Err(IdError::Hex);
        }
        Ok(Self::from_raw(raw))
    }
}

impl<K: Kind> fmt::Display for Id<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(K::PREFIX)?;
        f.write_str("_")?;
        self.raw.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl<K: Kind> fmt::Debug for Id<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Wire form: the `Display` text.
impl<K: Kind> serde::Serialize for Id<K> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

crate::ts_as!([K: Kind] Id<K> => String);

/// Validates through `Id::parse`; the error names the `IdError`.
impl<'de, K: Kind> serde::Deserialize<'de> for Id<K> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(crate::text::StrVisitor(|s: &str| {
            Self::parse(s).map_err(|e| format!("invalid {} id: {e:?}", K::PREFIX))
        }))
    }
}

/// Lowercase hex digit value.
const fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Decodes lowercase hex `src` (exactly `2 * dst.len()` chars) into `dst`.
pub(crate) fn decode_hex(src: &[u8], dst: &mut [u8]) -> bool {
    let (pairs, []) = src.as_chunks::<2>() else {
        return false;
    };
    pairs.len() == dst.len()
        && pairs.iter().zip(dst.iter_mut()).all(|(&[hi, lo], out)| {
            match (hex_val(hi), hex_val(lo)) {
                (Some(hi), Some(lo)) => {
                    *out = hi << 4 | lo;
                    true
                }
                _ => false,
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size() {
        assert_eq!(size_of::<ItemId>(), 5);
        assert_eq!(size_of::<SubmissionId>(), 5);
    }

    #[test]
    fn round_trip_every_kind() {
        let raw = [0x3f, 0x9a, 0x01, 0xc2, 0xd4];
        assert_eq!(ItemId::from_raw(raw).to_string(), "it_3f9a01c2d4");
        for s in ["it_3f9a01c2d4", "it_0000000000", "it_ffffffffff"] {
            assert_eq!(ItemId::parse(s).unwrap().to_string(), s);
        }
        assert_eq!(ThreadId::from_raw(raw).to_string(), "th_3f9a01c2d4");
        assert_eq!(PostId::from_raw(raw).to_string(), "po_3f9a01c2d4");
        assert_eq!(AttachmentId::from_raw(raw).to_string(), "at_3f9a01c2d4");
        assert_eq!(NoteId::from_raw(raw).to_string(), "nt_3f9a01c2d4");
        assert_eq!(SubmissionId::from_raw(raw).to_string(), "rc_3f9a01c2d4");
        assert_eq!(ProjectEventId::from_raw(raw).to_string(), "pe_3f9a01c2d4");
        assert_eq!(ConsultId::from_raw(raw).to_string(), "cs_3f9a01c2d4");
        assert_eq!(ItemId::parse("it_3f9a01c2d4").unwrap().raw(), raw);
    }

    #[test]
    fn rejects() {
        assert_eq!(ItemId::parse("th_3f9a01c2d4"), Err(IdError::Prefix));
        assert_eq!(ItemId::parse("it3f9a01c2d4"), Err(IdError::Prefix));
        assert_eq!(ItemId::parse("IT_3f9a01c2d4"), Err(IdError::Prefix));
        assert_eq!(ItemId::parse(""), Err(IdError::Prefix));
        assert_eq!(ItemId::parse("it_3f9a01c2d"), Err(IdError::Length));
        assert_eq!(ItemId::parse("it_3f9a01c2d4e"), Err(IdError::Length));
        assert_eq!(ItemId::parse("it_3F9A01C2D4"), Err(IdError::Hex));
        assert_eq!(ItemId::parse("it_3f9a01c2dg"), Err(IdError::Hex));
        assert_eq!(ItemId::parse("it_3f9a01c2d "), Err(IdError::Hex));
        // 10 bytes but not 10 chars of ASCII.
        assert_eq!(ItemId::parse("it_3f9a01c2é"), Err(IdError::Hex));
    }
}
