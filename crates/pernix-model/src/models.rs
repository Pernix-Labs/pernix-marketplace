//! Own-model names: the intern table and the stored token (custom-models D4).
//!
//! A name outside the old shape is stored as a token: `px-` + 29 lowercase base32 chars of
//! SHA-256(name). The name itself lives in a process-wide table, leaked once per name. Older
//! Pernix reads the token as an ordinary narrow name, so it never fails on the new form.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

use sha2::{Digest as _, Sha256};

const PREFIX: &str = "px-";
const TOKEN_LEN: usize = 32;
const BASE32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

static TABLE: RwLock<BTreeMap<String, &'static str>> = RwLock::new(BTreeMap::new());

thread_local! {
    static STORED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` on this thread in stored form: a `ModelName` writes and reads as its token.
pub fn stored<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            STORED.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(STORED.with(|s| s.replace(true)));
    f()
}

pub fn is_stored() -> bool {
    STORED.with(Cell::get)
}

/// The token of `name`. The name is known to `name_of` from now on.
pub fn intern(name: &str) -> String {
    let token = token_of(name);
    TABLE
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(token.clone())
        .or_insert_with(|| Box::leak(name.into()));
    token
}

/// The name a token stands for, `None` for a token this computer has not read yet.
pub fn name_of(token: &str) -> Option<&'static str> {
    TABLE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(token)
        .copied()
}

/// Names of the known tokens in `bytes`, one entry per occurrence (the repo dictionary of D6).
pub fn tokens_in(bytes: &[u8]) -> Vec<&'static str> {
    let table = TABLE.read().unwrap_or_else(PoisonError::into_inner);
    bytes
        .windows(TOKEN_LEN)
        .filter(|w| w.starts_with(PREFIX.as_bytes()))
        .filter_map(|w| std::str::from_utf8(w).ok())
        .filter(|t| is_token(t))
        .filter_map(|t| table.get(t).copied())
        .collect()
}

/// `px-` + 29 chars of `a-z` and `2-7`.
pub fn is_token(s: &str) -> bool {
    s.strip_prefix(PREFIX).is_some_and(|rest| {
        rest.len() == TOKEN_LEN - PREFIX.len()
            && rest.bytes().all(|c| matches!(c, b'a'..=b'z' | b'2'..=b'7'))
    })
}

fn token_of(name: &str) -> String {
    let digest = Sha256::digest(name.as_bytes());
    let mut out = String::from(PREFIX);
    // `acc` holds the `bits` bits not yet written: fewer than 5 before each byte, so 12 at most.
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in digest {
        acc = ((acc << 8) | u32::from(b)) & 0xFFF;
        bits += 8;
        while bits >= 5 && out.len() < TOKEN_LEN {
            bits -= 5;
            if let Some(&c) = BASE32.get(((acc >> bits) & 31) as usize) {
                out.push(char::from(c));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_name_round_trips_through_its_token() {
        let name = "openrouter/anthropic/claude-sonnet-5.5";
        let token = intern(name);
        assert!(is_token(&token), "{token}");
        assert_eq!(token, intern(name));
        assert_eq!(name_of(&token), Some(name));
        assert_eq!(tokens_in(format!("x {token} y").as_bytes()), vec![name]);
    }

    #[test]
    fn narrow_name_stays_and_stored_switches_the_form() {
        use crate::text::ModelName;
        let narrow = ModelName::new("gpt-6-luna").unwrap_or_else(|| panic!("narrow"));
        assert_eq!(stored(|| narrow.as_str()), "gpt-6-luna");
        let wide = "openrouter/anthropic/claude-sonnet-5.5";
        let m = ModelName::new(wide).unwrap_or_else(|| panic!("wide"));
        let token = intern(wide);
        assert_eq!(m.as_str(), wide);
        assert_eq!(stored(|| m.as_str().to_owned()), token);
        assert_eq!(serde_json::to_string(&m).unwrap(), format!("\"{wide}\""));
        assert_eq!(
            stored(|| serde_json::to_string(&m).unwrap()),
            format!("\"{token}\"")
        );
    }
}
