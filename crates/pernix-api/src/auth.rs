//! CLI token, one-use open tokens, sessions (DE12), Host/Origin checks (R5).
//!
//! Secrets never reach `Debug` output (R5.12): every holder has a redacting `Debug`.

use std::fmt;
use std::io::{self, Write as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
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

/// `Set-Cookie` value; `Max-Age` keeps it across browser restarts for the idle span (R5.7).
pub fn session_cookie_header(port: u16, id: &str) -> String {
    let age = u64::from(SESSION_IDLE_DAYS) * 86_400;
    format!(
        "{}={id}; HttpOnly; SameSite=Strict; Path=/; Max-Age={age}",
        cookie_name(port)
    )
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

/// In memory, ≤ 16 live, 60 s, one use; each bound to the listener it redeems on (DD6).
#[derive(Default)]
pub struct OpenTokens {
    /// `(token, minted at, added address)`; `None` = loopback.
    live: Vec<([u8; TOKEN_LEN], u64, Option<IpAddr>)>,
}

impl fmt::Debug for OpenTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OpenTokens({} live)", self.live.len())
    }
}

impl OpenTokens {
    /// Hex token redeemable only on listener `at` (`None` = loopback); the oldest is dropped
    /// past `OPEN_MAX`.
    pub fn issue(&mut self, now_mono: u64, entropy: &dyn Entropy, at: Option<IpAddr>) -> Box<str> {
        self.live
            .retain(|&(_, t, _)| now_mono.saturating_sub(t) < OPEN_TTL_MS);
        if self.live.len() >= OPEN_MAX {
            self.live.remove(0);
        }
        let t = random(entropy);
        self.live.push((t, now_mono, at));
        hex(&t).into()
    }

    /// One use: a hit is removed, also when `at` is another listener (refused).
    pub fn redeem(&mut self, token: &str, now_mono: u64, at: Option<IpAddr>) -> bool {
        let Some(t) = unhex(token.as_bytes()) else {
            return false;
        };
        let Some(i) = self.live.iter().position(|(l, _, _)| ct_eq(l, &t)) else {
            return false;
        };
        let (_, minted, bound) = self.live.remove(i);
        bound == at && now_mono.saturating_sub(minted) < OPEN_TTL_MS
    }
}

/// Where a session was created (R4.6): a `Remote` one may not change exposure (RL13).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionKind {
    Loopback,
    Remote,
}

/// `<data>/sessions`: `sha256(session_key ‖ session_id)` + last-used day, ` r` for `Remote`;
/// `<data>/session.key`.
pub struct Sessions {
    path: PathBuf,
    key: [u8; TOKEN_LEN],
    rows: Vec<([u8; TOKEN_LEN], u32, SessionKind)>,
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
        s.rows.retain(|&(_, d, _)| !idle(today, d));
        if fresh || s.rows.len() != n {
            s.save()?;
        }
        Ok(s)
    }

    /// New session id (cookie value, hex).
    pub fn create(
        &mut self,
        now: Millis,
        entropy: &dyn Entropy,
        kind: SessionKind,
    ) -> io::Result<Box<str>> {
        let id = random(entropy);
        self.rows.push((self.hash(&id), day(now), kind));
        if let Err(e) = self.save() {
            self.rows.pop();
            return Err(e);
        }
        Ok(hex(&id).into())
    }

    /// The session's kind when valid and not idle past 30 days; refreshes the last-used day.
    pub fn check(&mut self, cookie: &str, now: Millis) -> Option<SessionKind> {
        let id = unhex(cookie.as_bytes())?;
        let h = self.hash(&id);
        let i = self.rows.iter().position(|(r, _, _)| ct_eq(r, &h))?;
        let today = day(now);
        let (_, last, kind) = self.rows[i];
        if idle(today, last) {
            self.rows.remove(i);
        } else if today > last {
            self.rows[i].1 = today;
        } else {
            return Some(kind);
        }
        // Best effort: a failed write keeps the in-memory state; the next change rewrites the file.
        let _ = self.save();
        (!idle(today, last)).then_some(kind)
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
        for (h, d, kind) in &self.rows {
            out.push_str(&hex(h));
            out.push(' ');
            out.push_str(&d.to_string());
            if *kind == SessionKind::Remote {
                out.push_str(" r");
            }
            out.push('\n');
        }
        write_private(&self.path, out.as_bytes())
    }
}

/// `<hash> <day>` (Loopback, the old format) or `<hash> <day> r` (Remote); anything else drops.
fn parse_row(line: &str) -> Option<([u8; TOKEN_LEN], u32, SessionKind)> {
    let mut w = line.split(' ');
    let (h, d) = (w.next()?, w.next()?);
    let kind = match w.next() {
        None => SessionKind::Loopback,
        Some("r") => SessionKind::Remote,
        Some(_) => return None,
    };
    if w.next().is_some() {
        return None;
    }
    Some((unhex(h.as_bytes())?, d.parse().ok()?, kind))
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

/// Added listener (RL8): `Host` is exactly `<ip>:<port>`, IPv6 only as `[ip]:port`, compared as
/// parsed addresses; hostnames never parse (RL9).
pub fn host_is(host: Option<&[u8]>, ip: IpAddr, port: u16) -> bool {
    let Some(h) = host.and_then(|h| std::str::from_utf8(h).ok()) else {
        return false;
    };
    let Some((name, p)) = h.rsplit_once(':') else {
        return false;
    };
    if p != port.to_string() {
        return false;
    }
    match ip {
        IpAddr::V4(v) => name.parse::<Ipv4Addr>().is_ok_and(|n| n == v),
        IpAddr::V6(v) => name
            .strip_prefix('[')
            .and_then(|n| n.strip_suffix(']'))
            .and_then(|n| n.parse::<Ipv6Addr>().ok())
            .is_some_and(|n| n == v),
    }
}

/// Mutating request on an added listener: `Origin` absent or `http://` + `host_is` (RL14).
pub fn origin_is(origin: Option<&[u8]>, ip: IpAddr, port: u16) -> bool {
    let Some(o) = origin else { return true };
    o.strip_prefix(b"http://")
        .is_some_and(|rest| host_is(Some(rest), ip, port))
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

    fn scratch(name: &str) -> crate::testutil::Scratch {
        let d = crate::testutil::Scratch::new(&format!("a-{name}"));
        std::fs::create_dir_all(&d.0).unwrap();
        d
    }

    const DAY: i64 = DAY_MS;

    #[test]
    fn open_token_one_use() {
        let e = seq();
        let mut o = OpenTokens::default();
        let t = o.issue(0, &e, None);
        assert_eq!(t.len(), 64);
        assert!(o.redeem(&t, 10, None));
        assert!(!o.redeem(&t, 10, None), "second use");
        assert!(!o.redeem("zz", 10, None));
        assert!(!o.redeem(&"0".repeat(64), 10, None));
    }

    #[test]
    fn open_token_expires_after_60s() {
        let e = seq();
        let mut o = OpenTokens::default();
        let a = o.issue(1_000, &e, None);
        let b = o.issue(1_000, &e, None);
        assert!(o.redeem(&a, 1_000 + OPEN_TTL_MS - 1, None));
        assert!(!o.redeem(&b, 1_000 + OPEN_TTL_MS, None));
    }

    #[test]
    fn open_tokens_cap_drops_oldest() {
        let e = seq();
        let mut o = OpenTokens::default();
        let first = o.issue(0, &e, None);
        let rest: Vec<_> = (0..OPEN_MAX).map(|_| o.issue(0, &e, None)).collect();
        assert_eq!(o.live.len(), OPEN_MAX);
        assert!(!o.redeem(&first, 0, None));
        assert!(rest.iter().all(|t| o.redeem(t, 0, None)));
    }

    /// DD6: a token redeems only on the listener it was minted for, and a miss burns it.
    #[test]
    fn open_token_bound_to_its_listener() {
        let e = seq();
        let mut o = OpenTokens::default();
        let ts: IpAddr = "100.101.102.103".parse().unwrap();
        let lan: IpAddr = "192.168.1.20".parse().unwrap();
        let pair = o.issue(0, &e, Some(ts));
        assert!(o.redeem(&pair, 1, Some(ts)));
        for at in [None, Some(lan)] {
            let pair = o.issue(0, &e, Some(ts));
            assert!(!o.redeem(&pair, 1, at), "{at:?}");
            assert!(!o.redeem(&pair, 1, Some(ts)), "burnt by the miss");
        }
        let desk = o.issue(0, &e, None);
        assert!(
            !o.redeem(&desk, 1, Some(ts)),
            "loopback token on an added listener"
        );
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
    }

    #[test]
    fn session_idle_30_days_and_restart_keeps() {
        let d = scratch("sess");
        let e = seq();
        let t0 = Millis(100 * DAY);
        let mut s = Sessions::load(&d, &e, t0).unwrap();
        let id = s.create(t0, &e, SessionKind::Loopback).unwrap();
        assert!(
            s.check(&id, Millis(t0.0 + 30 * DAY)).is_some(),
            "30 d idle still valid"
        );
        // Refreshed at day 130: restart keeps it, valid until day 160.
        let mut s = Sessions::load(&d, &e, Millis(t0.0 + 60 * DAY)).unwrap();
        assert!(s.check(&id, Millis(t0.0 + 60 * DAY)).is_some());
        assert!(s.check(&id, Millis(t0.0 + 91 * DAY)).is_none(), "31 d idle");
        assert!(s.check(&id, Millis(t0.0 + 91 * DAY)).is_none(), "removed");
        assert!(s.check("nothex", t0).is_none());
        assert!(format!("{s:?}").starts_with("Sessions("));
    }

    #[test]
    fn session_key_replacement_invalidates() {
        let d = scratch("key");
        let e = seq();
        let now = Millis(10 * DAY);
        let mut s = Sessions::load(&d, &e, now).unwrap();
        let id = s.create(now, &e, SessionKind::Loopback).unwrap();
        std::fs::remove_file(d.0.join("session.key")).unwrap();
        let mut s = Sessions::load(&d, &e, now).unwrap();
        assert!(s.check(&id, now).is_none());
        assert!(s.rows.is_empty());
    }

    #[test]
    fn revoke_all_counts_and_persists() {
        let d = scratch("revoke");
        let e = seq();
        let now = Millis(DAY);
        let mut s = Sessions::load(&d, &e, now).unwrap();
        let a = s.create(now, &e, SessionKind::Loopback).unwrap();
        let b = s.create(now, &e, SessionKind::Remote).unwrap();
        assert_eq!(s.revoke_all().unwrap(), 2);
        let mut s = Sessions::load(&d, &e, now).unwrap();
        assert!(s.check(&a, now).is_none());
        assert!(s.check(&b, now).is_none(), "remote revoked too (R4.8)");
    }

    /// R4.6: the kind survives a restart; old two-field rows read as Loopback; an unknown
    /// marker drops the row (fail closed).
    #[test]
    fn session_kind_rows_round_trip() {
        let d = scratch("kind");
        let e = seq();
        let now = Millis(5 * DAY);
        let mut s = Sessions::load(&d, &e, now).unwrap();
        let desk = s.create(now, &e, SessionKind::Loopback).unwrap();
        let phone = s.create(now, &e, SessionKind::Remote).unwrap();
        let text = std::fs::read_to_string(d.0.join("sessions")).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].split(' ').count(), 2, "{text}");
        assert!(lines[1].ends_with(" 5 r"), "{text}");
        let mut s = Sessions::load(&d, &e, now).unwrap();
        assert_eq!(s.check(&desk, now), Some(SessionKind::Loopback));
        assert_eq!(s.check(&phone, now), Some(SessionKind::Remote));

        let row = |id: &str| format!("{} 5", hex(&s.hash(&unhex(id.as_bytes()).unwrap())));
        let old = format!("{}\n{} x\n{} r r\n", row(&desk), row(&phone), row(&phone));
        std::fs::write(d.0.join("sessions"), old).unwrap();
        let mut s = Sessions::load(&d, &e, now).unwrap();
        assert_eq!(s.check(&desk, now), Some(SessionKind::Loopback), "old row");
        assert_eq!(s.check(&phone, now), None, "unknown markers dropped");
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

    /// R3.2, R3.4-R3.6: each listener accepts only its own `<addr>:<port>`.
    #[test]
    fn host_is_table() {
        let p = 4417;
        let ts: IpAddr = "100.101.102.103".parse().unwrap();
        let v6: IpAddr = "fd7a:115c:a1e0::1".parse().unwrap();
        for (ip, h, ok) in [
            (ts, Some(&b"100.101.102.103:4417"[..]), true),
            (ts, Some(b"192.168.1.20:4417"), false), // another configured address
            (ts, Some(b"100.101.102.103:4418"), false),
            (ts, Some(b"100.101.102.103"), false),
            (ts, Some(b"100.101.102.103:04417"), false),
            (ts, Some(b"100.101.102.103:"), false),
            (ts, Some(b"100.101.102.103.evil:4417"), false),
            (ts, Some(b"100.101.102.0103:4417"), false),
            (ts, Some(b"phone.tailnet.ts.net:4417"), false),
            (ts, Some(b"localhost:4417"), false),
            (ts, Some(b"127.0.0.1:4417"), false),
            (ts, Some(b"[::ffff:100.101.102.103]:4417"), false),
            (ts, Some(b"\xff:4417"), false),
            (ts, None, false),
            (v6, Some(b"[fd7a:115c:a1e0::1]:4417"), true),
            (v6, Some(b"[fd7a:115c:a1e0:0:0:0:0:1]:4417"), true), // canonical compare
            (v6, Some(b"[FD7A:115C:A1E0::1]:4417"), true),
            (v6, Some(b"fd7a:115c:a1e0::1:4417"), false), // bare IPv6
            (v6, Some(b"[fd7a:115c:a1e0::2]:4417"), false),
            (v6, Some(b"[fd7a:115c:a1e0::1%en0]:4417"), false),
            (v6, Some(b"[fd7a:115c:a1e0::1]"), false),
            (v6, Some(b"100.101.102.103:4417"), false),
        ] {
            let shown = h.map(String::from_utf8_lossy);
            assert_eq!(host_is(h, ip, p), ok, "{ip} {shown:?}");
        }
    }

    /// R3.3: `Origin` absent or `http://` + the listener's own address.
    #[test]
    fn origin_is_table() {
        let p = 4417;
        let ts: IpAddr = "100.101.102.103".parse().unwrap();
        let v6: IpAddr = "fd7a:115c:a1e0::1".parse().unwrap();
        for (ip, o, ok) in [
            (ts, None, true),
            (ts, Some(&b"http://100.101.102.103:4417"[..]), true),
            (ts, Some(b"https://100.101.102.103:4417"), false),
            (ts, Some(b"http://100.101.102.103:4418"), false),
            (ts, Some(b"http://192.168.1.20:4417"), false),
            (ts, Some(b"http://127.0.0.1:4417"), false),
            (ts, Some(b"http://evil.example"), false),
            (ts, Some(b"null"), false),
            (v6, Some(b"http://[fd7a:115c:a1e0::1]:4417"), true),
            (v6, Some(b"http://fd7a:115c:a1e0::1:4417"), false),
        ] {
            let shown = o.map(String::from_utf8_lossy);
            assert_eq!(origin_is(o, ip, p), ok, "{ip} {shown:?}");
        }
    }
}
