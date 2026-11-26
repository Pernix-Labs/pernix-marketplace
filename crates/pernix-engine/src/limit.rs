//! In-progress item limit stored in `<data>/settings.json` `{"inProgressLimit":n}` (FD10):
//! machine-local, never committed.

use std::fs;
use std::io;

use pernix_model::Millis;
use serde_json::Value;

use crate::core::DataDir;
use crate::roots::write_atomic;

const FILE: &str = "settings.json";

/// Values `set_limit` accepts and `load` keeps (R13.2).
pub const RANGE: std::ops::RangeInclusive<u16> = 1..=99;

/// The stored limit, else `default`. A malformed file is renamed `.bad-<ms>` (daemon log line).
pub fn load(data: &DataDir, default: u16, now: Millis) -> u16 {
    let path = data.0.join(FILE);
    let bytes = match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return default,
        r => r.ok(),
    };
    if let Some(n) = bytes.as_deref().and_then(parse) {
        return n;
    }
    let bad = format!("{FILE}.bad-{}", now.0);
    match fs::rename(&path, data.0.join(&bad)) {
        Ok(()) => eprintln!("pernixd: {} malformed, renamed {bad}", path.display()),
        Err(e) => eprintln!("pernixd: {}: {e}", path.display()),
    }
    default
}

fn parse(b: &[u8]) -> Option<u16> {
    let v: Value = serde_json::from_slice(b).ok()?;
    let n = u16::try_from(v.get("inProgressLimit")?.as_u64()?).ok()?;
    RANGE.contains(&n).then_some(n)
}

pub fn save(data: &DataDir, n: u16) -> io::Result<()> {
    write_atomic(
        data,
        FILE,
        &serde_json::json!({ "inProgressLimit": n }).to_string(),
    )
}
