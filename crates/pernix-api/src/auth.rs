//! CLI token, one-use open tokens, sessions (DE12), Host/Origin checks (R5).
//!
//! Secrets never reach `Debug` output (R5.12): every holder has a redacting `Debug`.

use std::fmt;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use pernix_engine::{DataDir, Entropy};
use pernix_model::Millis;
use sha2::{Digest as _, Sha256};

pub const TOKEN_LEN: usize = 32;
/// Live open tokens at most.
pub const OPEN_MAX: usize = 16;
pub const OPEN_TTL_MS: u64 = 60_000;
/// Session idle expiry.
pub const SESSION_IDLE_DAYS: u32 = 30;
/// Session cookie name prefix; the cookie is `pernix_session_<ui port>` because browsers share
/// cookies across ports, so daemons on other 127.0.0.1 ports must not overwrite it.
pub const COOKIE: &str = "pernix_session";

pub fn cookie_name(port: u16) -> String {
    format!("{COOKIE}_{port}")
}

const DAY_MS: i64 = 86_400_000;

/// `<data>/cli.token` (0600).
pub struct CliToken([u8; TOKEN_LEN]);

impl fmt::Debug for CliToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CliToken(..)")
    }
}

impl CliToken {
    pub fn load_or_create(data: &DataDir, entropy: &dyn Entropy) -> io::Result<CliToken> {
        load_or_create_secret(&data.0.join("cli.token"), entropy).map(|(t, _)| CliToken(t))
    }

    /// Hex form from `X-Pernix-Token`; constant time.
    pub fn check(&self, header: &[u8]) -> bool {
        unhex(header).is_some_and(|t| ct_eq(&t, &self.0))
    }
}

/// In memory, ≤ 16 live, 60 s, one use.
#[derive(Default)]
pub struct OpenTokens {
    live: Vec<([u8; TOKEN_LEN], u64)>,
}

impl fmt::Debug for OpenTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OpenTokens({} live)", self.live.len())
    }
}

impl OpenTokens {
    /// Hex token; the oldest is dropped past `OPEN_MAX`.
    pub fn issue(&mut self, now_mono: u64, entropy: &dyn Entropy) -> Box<str> {
        self.live
            .retain(|&(_, at)| now_mono.saturating_sub(at) < OPEN_TTL_MS);
        if self.live.len() >= OPEN_MAX {
            self.live.remove(0);
        }
        let t = random(entropy);
        self.live.push((t, now_mono));
        hex(&t).into()
    }

    /// One use: a hit is removed.
    pub fn redeem(&mut self, token: &str, now_mono: u64) -> bool {
        let Some(t) = unhex(token.as_bytes()) else {
            return false;
        };
        let Some(i) = self.live.iter().position(|(l, _)| ct_eq(l, &t)) else {
            return false;
        };
        let (_, at) = self.live.remove(i);
        now_mono.saturating_sub(at) < OPEN_TTL_MS
    }
}

/// `<data>/sessions`: `sha256(session_key ‖ session_id)` + last-used day; `<data>/session.key`.
pub struct Sessions {
    path: PathBuf,
    key: [u8; TOKEN_LEN],
    rows: Vec<([u8; TOKEN_LEN], u32)>,
}

impl fmt::Debug for Sessions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Sessions({} live)", self.rows.len())
    }
}

impl Sessions {
    /// Rows idle past 30 days are dropped; a new `session.key` drops every row.
    pub fn load(data: &DataDir, entropy: &dyn Entropy, now: Millis) -> io::Result<Sessions> {
        let (key, fresh) = load_or_create_secret(&data.0.join("session.key"), entropy)?;
        let path = data.0.join("sessions");
        let mut s = Sessions {
            path,
            key,
            rows: Vec::new(),
        };
        if !fresh {
            match std::fs::read_to_string(&s.path) {
                Ok(text) => s.rows = text.lines().filter_map(parse_row).collect(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        let n = s.rows.len();
        let today = day(now);
        s.rows.retain(|&(_, d)| !idle(today, d));
        if fresh || s.rows.len() != n {
            s.save()?;
        }
        Ok(s)
    }

    /// New session id (cookie value, hex).
    pub fn create(&mut self, now: Millis, entropy: &dyn Entropy) -> io::Result<Box<str>> {
        let id = random(entropy);
        self.rows.push((self.hash(&id), day(now)));
        if let Err(e) = self.save() {
            self.rows.pop();
            return Err(e);
        }
        Ok(hex(&id).into())
    }

    /// Valid and not idle past 30 days; refreshes the last-used day.
    pub fn check(&mut self, cookie: &str, now: Millis) -> bool {
        let Some(id) = unhex(cookie.as_bytes()) else {
            return false;
        };
        let h = self.hash(&id);
        let Some(i) = self.rows.iter().position(|(r, _)| ct_eq(r, &h)) else {
            return false;
        };
        let today = day(now);
        let last = self.rows[i].1;
        if idle(today, last) {
            self.rows.remove(i);
        } else if today > last {
            self.rows[i].1 = today;
        } else {
            return true;
        }
        // Best effort: a failed write keeps the in-memory state; the next change rewrites the file.
        let _ = self.save();
        !idle(today, last)
    }

    /// Revokes every session; returns the count.
    pub fn revoke_all(&mut self) -> io::Result<usize> {
        let n = self.rows.len();
        let rows = std::mem::take(&mut self.rows);
        if let Err(e) = self.save() {
            self.rows = rows;
            return Err(e);
        }
        Ok(n)
    }

    fn hash(&self, id: &[u8; TOKEN_LEN]) -> [u8; TOKEN_LEN] {
        Sha256::new()
            .chain_update(self.key)
            .chain_update(id)
            .finalize()
            .into()
    }

    fn save(&self) -> io::Result<()> {
        let mut out = String::with_capacity(self.rows.len() * 76);
        for (h, d) in &self.rows {
            out.push_str(&hex(h));
            out.push(' ');
            out.push_str(&d.to_string());
            out.push('\n');
        }
        write_private(&self.path, out.as_bytes())
    }
}

fn parse_row(line: &str) -> Option<([u8; TOKEN_LEN], u32)> {
    let (h, d) = line.split_once(' ')?;
    Some((unhex(h.as_bytes())?, d.parse().ok()?))
}

fn day(now: Millis) -> u32 {
    u32::try_from(now.0.max(0) / DAY_MS).unwrap_or(u32::MAX)
}

fn idle(today: u32, last: u32) -> bool {
    today.saturating_sub(last) > SESSION_IDLE_DAYS
}

/// Reads a hex secret file or writes a fresh one; `true` when created.
fn load_or_create_secret(
    path: &Path,
    entropy: &dyn Entropy,
) -> io::Result<([u8; TOKEN_LEN], bool)> {
    match std::fs::read(path) {
        Ok(raw) => {
            if let Some(t) = unhex(raw.trim_ascii()) {
                restrict(path)?;
                return Ok((t, false));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    // Missing or unreadable content: a new secret (clients read the file again).
    let t = random(entropy);
    write_private(path, hex(&t).as_bytes())?;
    Ok((t, true))
}

/// Temp file + rename, 0600 on unix; on Windows the data dir's owner-only DACL is inherited.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&tmp)?;
    restrict(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

fn restrict(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn random(entropy: &dyn Entropy) -> [u8; TOKEN_LEN] {
    let mut t = [0u8; TOKEN_LEN];
    entropy.fill(&mut t);
    t
}

fn hex(b: &[u8; TOKEN_LEN]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(TOKEN_LEN * 2);
    for &x in b {
        s.push(char::from(D[usize::from(x >> 4)]));
        s.push(char::from(D[usize::from(x & 15)]));
    }
    s
}

fn unhex(s: &[u8]) -> Option<[u8; TOKEN_LEN]> {
    fn nib(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    }
    if s.len() != TOKEN_LEN * 2 {
        return None;
    }
    let mut out = [0u8; TOKEN_LEN];
    for (o, [hi, lo]) in out.iter_mut().zip(s.as_chunks::<2>().0) {
        *o = (nib(*hi)? << 4) | nib(*lo)?;
    }
    Some(out)
}

/// Xor fold over fixed 32 B.
pub fn ct_eq(a: &[u8; TOKEN_LEN], b: &[u8; TOKEN_LEN]) -> bool {
    let acc = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(acc) == 0
}

/// `Host` must be `127.0.0.1:<port>` or `localhost:<port>`; mismatch = 421.
pub fn host_ok(host: Option<&[u8]>, port: u16) -> bool {
    let Some(h) = host else { return false };
    let Some(i) = h.iter().rposition(|&c| c == b':') else {
        return false;
    };
    let (name, p) = (&h[..i], &h[i + 1..]);
    (name == b"127.0.0.1" || name.eq_ignore_ascii_case(b"localhost"))
        && p == port.to_string().as_bytes()
}

/// Mutating UI requests: `Origin` absent or same origin.
pub fn origin_ok(origin: Option<&[u8]>, port: u16) -> bool {
    let Some(o) = origin else { return true };
    o.strip_prefix(b"http://")
        .is_some_and(|rest| host_ok(Some(rest), port))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU8, Ordering};

    use super::*;

    /// Each fill is a distinct constant byte.
    struct Seq(AtomicU8);

    impl Entropy for Seq {
        fn fill(&self, buf: &mut [u8]) {
            let b = self.0.fetch_add(1, Ordering::Relaxed);
            buf.fill(b);
        }
    }

    fn seq() -> Seq {
        Seq(AtomicU8::new(1))
    }

    fn scratch(name: &str) -> DataDir {
        let d = std::env::temp_dir().join(format!("pernix-auth-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        DataDir(d)
    }

    const DAY: i64 = DAY_MS;

    #[test]
    fn open_token_one_use() {
        let e = seq();
        let mut o = OpenTokens::default();
        let t = o.issue(0, &e);
        assert_eq!(t.len(), 64);
        assert!(o.redeem(&t, 10));
        assert!(!o.redeem(&t, 10), "second use");
        assert!(!o.redeem("zz", 10));
        assert!(!o.redeem(&"0".repeat(64), 10));
    }

    #[test]
    fn open_token_expires_after_60s() {
        let e = seq();
        let mut o = OpenTokens::default();
        let a = o.issue(1_000, &e);
        let b = o.issue(1_000, &e);
        assert!(o.redeem(&a, 1_000 + OPEN_TTL_MS - 1));
        assert!(!o.redeem(&b, 1_000 + OPEN_TTL_MS));
    }

    #[test]
    fn open_tokens_cap_drops_oldest() {
        let e = seq();
        let mut o = OpenTokens::default();
        let first = o.issue(0, &e);
        let rest: Vec<_> = (0..OPEN_MAX).map(|_| o.issue(0, &e)).collect();
        assert_eq!(o.live.len(), OPEN_MAX);
        assert!(!o.redeem(&first, 0));
        assert!(rest.iter().all(|t| o.redeem(t, 0)));
    }

    #[test]
    fn constant_time_compare() {
        let a = [7u8; TOKEN_LEN];
        let mut b = a;
        assert!(ct_eq(&a, &b));
        b[31] ^= 1;
        assert!(!ct_eq(&a, &b));
        b = a;
        b[0] ^= 0x80;
        assert!(!ct_eq(&a, &b));
    }

    #[test]
    fn cli_token_persists_0600_and_checks() {
        let d = scratch("cli");
        let e = seq();
        let t = CliToken::load_or_create(&d, &e).unwrap();
        let again = CliToken::load_or_create(&d, &e).unwrap();
        assert!(ct_eq(&t.0, &again.0), "reloaded, not regenerated");
        let file = std::fs::read(d.0.join("cli.token")).unwrap();
        assert!(t.check(&file));
        assert!(t.check(&file.to_ascii_uppercase()));
        assert!(!t.check(b""));
        assert!(!t.check(&file[1..]));
        assert_eq!(format!("{t:?}"), "CliToken(..)");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let m = std::fs::metadata(d.0.join("cli.token"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(m & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&d.0);
    }

    #[test]
    fn session_idle_30_days_and_restart_keeps() {
        let d = scratch("sess");
        let e = seq();
        let t0 = Millis(100 * DAY);
        let mut s = Sessions::load(&d, &e, t0).unwrap();
        let id = s.create(t0, &e).unwrap();
        assert!(
            s.check(&id, Millis(t0.0 + 30 * DAY)),
            "30 d idle still valid"
        );
        // Refreshed at day 130: restart keeps it, valid until day 160.
        let mut s = Sessions::load(&d, &e, Millis(t0.0 + 60 * DAY)).unwrap();
        assert!(s.check(&id, Millis(t0.0 + 60 * DAY)));
        assert!(!s.check(&id, Millis(t0.0 + 91 * DAY)), "31 d idle");
        assert!(!s.check(&id, Millis(t0.0 + 91 * DAY)), "removed");
        assert!(!s.check("nothex", t0));
        assert!(format!("{s:?}").starts_with("Sessions("));
        let _ = std::fs::remove_dir_all(&d.0);
    }

    #[test]
    fn session_key_replacement_invalidates() {
        let d = scratch("key");
        let e = seq();
        let now = Millis(10 * DAY);
        let mut s = Sessions::load(&d, &e, now).unwrap();
        let id = s.create(now, &e).unwrap();
        std::fs::remove_file(d.0.join("session.key")).unwrap();
        let mut s = Sessions::load(&d, &e, now).unwrap();
        assert!(!s.check(&id, now));
        assert!(s.rows.is_empty());
        let _ = std::fs::remove_dir_all(&d.0);
    }

    #[test]
    fn revoke_all_counts_and_persists() {
        let d = scratch("revoke");
        let e = seq();
        let now = Millis(DAY);
        let mut s = Sessions::load(&d, &e, now).unwrap();
        let a = s.create(now, &e).unwrap();
        s.create(now, &e).unwrap();
        assert_eq!(s.revoke_all().unwrap(), 2);
        let mut s = Sessions::load(&d, &e, now).unwrap();
        assert!(!s.check(&a, now));
        let _ = std::fs::remove_dir_all(&d.0);
    }

    #[test]
    fn host_table() {
        let p = 4417;
        for (h, ok) in [
            (Some(&b"127.0.0.1:4417"[..]), true),
            (Some(b"localhost:4417"), true),
            (Some(b"LocalHost:4417"), true),
            (Some(b"127.0.0.1:4418"), false),
            (Some(b"127.0.0.1"), false),
            (Some(b"localhost"), false),
            (Some(b"evil.example:4417"), false),
            (Some(b"127.0.0.1.evil:4417"), false),
            (Some(b"[::1]:4417"), false),
            (Some(b"0.0.0.0:4417"), false),
            (None, false),
        ] {
            assert_eq!(host_ok(h, p), ok, "{:?}", h.map(String::from_utf8_lossy));
        }
    }

    #[test]
    fn origin_table() {
        let p = 4417;
        for (o, ok) in [
            (None, true),
            (Some(&b"http://127.0.0.1:4417"[..]), true),
            (Some(b"http://localhost:4417"), true),
            (Some(b"https://127.0.0.1:4417"), false),
            (Some(b"http://127.0.0.1:4418"), false),
            (Some(b"http://evil.example"), false),
            (Some(b"null"), false),
        ] {
            assert_eq!(origin_ok(o, p), ok, "{:?}", o.map(String::from_utf8_lossy));
        }
    }
}
