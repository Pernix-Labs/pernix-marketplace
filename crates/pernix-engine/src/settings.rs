//! Daemon settings in `<data>/settings.json` (FD10, auto-merge-default D7):
//! `{"inProgressLimit":n,"autoMergeDefault":{..}}`, machine-local, never committed.
//! Keys parse independently; save overwrites the keys this daemon owns and keeps every other
//! key as read (an unreadable `autoMergeDefault`, a newer daemon's key).

use std::fs;
use std::io;

use pernix_model::Millis;
use pernix_model::wire::AutoMergeDefault;
use serde_json::{Map, Value};

use crate::core::DataDir;
use crate::roots::write_atomic;

const FILE: &str = "settings.json";

/// Values `set_limit` accepts and `load` keeps (R13.2).
pub const LIMIT_RANGE: std::ops::RangeInclusive<u16> = 1..=99;

/// Stored values; `None` = key absent or unreadable (daemon default applies).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub in_progress: Option<u16>,
    pub auto_merge: Option<AutoMergeDefault>,
    /// The file's object as read; `save` writes it back with the stored keys overwritten.
    pub file: Map<String, Value>,
}

/// The stored settings. A file that is not a JSON object, or has an `inProgressLimit` out of
/// range, is renamed `.bad-<ms>` (daemon log line). A bad `autoMergeDefault` reads as absent
/// (off), with a log line, and the file stays (R2.5, DQ1).
pub fn load(data: &DataDir, now: Millis) -> Settings {
    let path = data.0.join(FILE);
    let bytes = match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Settings::default(),
        r => r.ok(),
    };
    if let Some(s) = bytes.as_deref().and_then(parse) {
        return s;
    }
    let bad = format!("{FILE}.bad-{}", now.0);
    match fs::rename(&path, data.0.join(&bad)) {
        Ok(()) => eprintln!("pernixd: {} malformed, renamed {bad}", path.display()),
        Err(e) => eprintln!("pernixd: {}: {e}", path.display()),
    }
    Settings::default()
}

/// `None` = malformed file (rename).
fn parse(b: &[u8]) -> Option<Settings> {
    let Value::Object(m) = serde_json::from_slice(b).ok()? else {
        return None;
    };
    let in_progress = match m.get("inProgressLimit") {
        None => None,
        Some(n) => {
            let n = u16::try_from(n.as_u64()?).ok()?;
            Some(LIMIT_RANGE.contains(&n).then_some(n)?)
        }
    };
    let auto_merge = m.get("autoMergeDefault").and_then(|d| {
        serde_json::from_value(d.clone())
            .inspect_err(|_| {
                eprintln!("pernixd: settings.json autoMergeDefault unreadable, using off");
            })
            .ok()
    });
    Some(Settings {
        in_progress,
        auto_merge,
        file: m,
    })
}

/// Atomic write of the file as read, stored keys overwritten.
pub fn save(data: &DataDir, s: &Settings) -> io::Result<()> {
    let mut m = s.file.clone();
    if let Some(n) = s.in_progress {
        m.insert("inProgressLimit".into(), n.into());
    }
    if let Some(d) = &s.auto_merge {
        m.insert(
            "autoMergeDefault".into(),
            serde_json::to_value(d).map_err(io::Error::other)?,
        );
    }
    write_atomic(data, FILE, &Value::Object(m).to_string())
}
