//! Per-method read path and the typed Orca state for System status (R8, design "State").

use std::fmt;

use crate::method::Method;
use crate::schedule::cli_ready;
use crate::snapshot::{Partial, Path, Status};

/// Orca connection state, 1:1 with the screen 12 card (R8.1).
/// `Display` prints method names, reason words and versions only (R8.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrcaState {
    Connected {
        app_version: Box<str>,
        runtime_id: Box<str>,
        protocol: Option<u32>,
        /// Other hosts whose terminals Orca did not read (R8.4).
        unread_hosts: u32,
        last_read: u64,
    },
    /// Also `Connected` with a cut list (empty `cli` and `off`).
    Degraded {
        app_version: Box<str>,
        protocol: Option<u32>,
        /// CLI-routed methods with reason and CLI-mode floor in seconds.
        cli: Box<[(Method, Reason, u32)]>,
        /// Switched-off methods (`terminal.show`, R8.2).
        off: Box<[(Method, Reason)]>,
        /// Lists Orca cut short (R8.4).
        partial: Box<[(Method, Partial)]>,
        unread_hosts: u32,
        last_read: u64,
    },
    Unsupported {
        app_version: Option<Box<str>>,
        reasons: Box<[(Method, Reason)]>,
    },
    Unavailable {
        reason: Reason,
        since: u64,
        last_good_read: Option<u64>,
    },
}

/// Short reason words shown per method or for the whole state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    DiscoveryMissing,
    DiscoveryInvalid,
    NoLocalTransport,
    UntrustedSocketDir,
    Unreachable,
    Timeout,
    Protocol,
    Remote,
    Shape,
    TooLarge,
    CliNotFound,
    CliFailed,
    CliTimeout,
    NotRunning,
}

/// One method's read path and its routing counters (design "State").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    path: Path,
    /// Why the method left the socket (or is off).
    why: Option<Reason>,
    transport_fails: u8,
    no_full: bool,
    /// Transport routing only; shape routing holds until re-probe (R5.3).
    socket_retry_at: Option<u64>,
    /// Methods without a CLI path (R8.2).
    off_until: Option<u64>,
    /// Last CLI failure; `Shape` or `CliNotFound` = no working path.
    cli_failed: Option<Reason>,
    last_cli_at: Option<u64>,
}

const RETRY_MS: u64 = 60_000;
const TRANSPORT_LIMIT: u8 = 3;

impl Route {
    pub(crate) const fn new() -> Route {
        Route {
            path: Path::Socket,
            why: None,
            transport_fails: 0,
            no_full: false,
            socket_retry_at: None,
            off_until: None,
            cli_failed: None,
            last_cli_at: None,
        }
    }

    pub(crate) fn path(&self) -> Path {
        self.path
    }

    /// Why the method left the socket (or is off); `None` on the socket.
    pub(crate) fn why(&self) -> Option<Reason> {
        self.why
    }

    /// Path for the next read of `m`, or `None` while off or held by the CLI-mode floor.
    pub(crate) fn next(&self, m: Method, now_ms: u64) -> Option<Path> {
        if self.off_until.is_some_and(|t| now_ms < t) {
            return None;
        }
        match self.path {
            Path::Socket => Some(Path::Socket),
            // CLI first: a due socket retry must not starve a slot the floor allows (R5.7).
            Path::Cli if cli_ready(m, self.last_cli_at, now_ms) => Some(Path::Cli),
            Path::Cli => self
                .socket_retry_at
                .is_some_and(|t| now_ms >= t)
                .then_some(Path::Socket),
        }
    }

    /// Whether the CLI call passes `--full` (R5.5).
    pub(crate) fn full(&self, m: Method) -> bool {
        m.cli_full() && !self.no_full
    }

    /// Socket read succeeded: back on the socket, counters cleared.
    pub(crate) fn socket_ok(&mut self) {
        *self = Route {
            no_full: self.no_full,
            last_cli_at: self.last_cli_at,
            ..Route::new()
        };
    }

    /// Socket read failed with `reason` (miss codes never reach here, R4.6). R5.3, R8.2.
    pub(crate) fn socket_failed(&mut self, m: Method, reason: Reason, now_ms: u64) {
        self.why = Some(reason);
        if m.cli_args().is_none() {
            self.off_until = Some(now_ms.saturating_add(RETRY_MS));
        } else if reason == Reason::Shape {
            self.path = Path::Cli;
            self.socket_retry_at = None;
        } else if self.path == Path::Cli {
            // Failed 60 s socket retry: stay on the CLI, retry again later.
            self.socket_retry_at = Some(now_ms.saturating_add(RETRY_MS));
        } else {
            self.transport_fails = self.transport_fails.saturating_add(1);
            if self.transport_fails >= TRANSPORT_LIMIT {
                self.path = Path::Cli;
                self.socket_retry_at = Some(now_ms.saturating_add(RETRY_MS));
            }
        }
    }

    /// R5.7: socket unreachable, CLI `status` answered: every CLI-capable method to `Cli`.
    pub(crate) fn route_cli(&mut self, m: Method, reason: Reason, now_ms: u64) {
        if self.path == Path::Cli || self.off_until.is_some() {
            return;
        }
        self.why = Some(reason);
        if m.cli_args().is_none() {
            self.off_until = Some(now_ms.saturating_add(RETRY_MS));
        } else {
            self.path = Path::Cli;
            self.socket_retry_at = Some(now_ms.saturating_add(RETRY_MS));
        }
    }

    /// An expired switch-off is cleared, so `derive` no longer lists the method as off.
    pub(crate) fn expire_off(&mut self, now_ms: u64) {
        if self.off_until.is_some_and(|t| now_ms >= t) {
            self.off_until = None;
            self.why = None;
        }
    }

    pub(crate) fn cli_ok(&mut self, now_ms: u64) {
        self.last_cli_at = Some(now_ms);
        self.cli_failed = None;
    }

    /// CLI read failed. The floor counts from this attempt too.
    pub(crate) fn cli_failed(&mut self, reason: Reason, now_ms: u64) {
        self.last_cli_at = Some(now_ms);
        self.cli_failed = Some(reason);
    }

    /// CLI rejected `--full`: omit it until re-probe (R5.5).
    pub(crate) fn rejects_full(&mut self) {
        self.no_full = true;
    }

    /// R6.7: clear the `Cli` route and `--full` omission; the CLI floor still counts.
    pub(crate) fn reprobe(&mut self) {
        *self = Route {
            last_cli_at: self.last_cli_at,
            ..Route::new()
        };
    }

    /// No working path: socket `Shape` and CLI `Shape` or `CliNotFound` (R8.1 `Unsupported`).
    fn dead(&self) -> Option<Reason> {
        let cli = self.cli_failed?;
        (self.why == Some(Reason::Shape) && matches!(cli, Reason::Shape | Reason::CliNotFound))
            .then_some(cli)
    }
}

/// DD8: spawn the CLI `status` probe only when Orca published an endpoint. Discovery failures cost 0 spawns.
pub(crate) fn should_probe_cli(socket_err: Reason) -> bool {
    !matches!(
        socket_err,
        Reason::DiscoveryMissing
            | Reason::DiscoveryInvalid
            | Reason::NoLocalTransport
            | Reason::UntrustedSocketDir
    )
}

/// `OrcaState` from routes and the last status (design "State", R8.1-R8.4). `down` = Unavailable reason and
/// since. Allocates; the caller derives only when an input changed (R9).
pub(crate) fn derive(
    routes: &[Route; Method::COUNT],
    status: Option<&Status>,
    down: Option<(Reason, u64)>,
    partial: &[(Method, Partial)],
    unread_hosts: u32,
    last_read: Option<u64>,
) -> OrcaState {
    if let Some((reason, since)) = down {
        return OrcaState::Unavailable {
            reason,
            since,
            last_good_read: last_read,
        };
    }
    let route = |m: Method| &routes[m.index()];
    let reasons: Box<[_]> = Method::ALL
        .into_iter()
        .filter_map(|m| Some((m, route(m).dead()?)))
        .collect();
    if !reasons.is_empty() {
        return OrcaState::Unsupported {
            app_version: status.map(|s| s.app_version.clone()),
            reasons,
        };
    }
    let not_found = |r: &Route| r.cli_failed == Some(Reason::CliNotFound);
    let cli: Box<[_]> = Method::ALL
        .into_iter()
        .filter(|&m| route(m).path == Path::Cli && !not_found(route(m)))
        .map(|m| {
            let why = route(m).why.unwrap_or(Reason::Unreachable);
            (m, why, m.cli_floor_s().unwrap_or(0))
        })
        .collect();
    let off: Box<[_]> = Method::ALL
        .into_iter()
        .filter_map(|m| {
            let r = route(m);
            if r.path == Path::Cli && not_found(r) {
                Some((m, Reason::CliNotFound))
            } else {
                r.off_until
                    .map(|_| (m, r.why.unwrap_or(Reason::Unreachable)))
            }
        })
        .collect();
    let app_version: Box<str> = status.map_or_else(|| "unknown".into(), |s| s.app_version.clone());
    let protocol = status.and_then(|s| s.protocol);
    let last_read = last_read.unwrap_or(0);
    if cli.is_empty() && off.is_empty() && partial.is_empty() {
        return OrcaState::Connected {
            app_version,
            runtime_id: status.map_or_else(|| "".into(), |s| s.runtime_id.clone()),
            protocol,
            unread_hosts,
            last_read,
        };
    }
    OrcaState::Degraded {
        app_version,
        protocol,
        cli,
        off,
        partial: partial.into(),
        unread_hosts,
        last_read,
    }
}

/// R8.3: one event per change. Read times alone are not a change.
pub(crate) fn state_changed(old: &OrcaState, new: &OrcaState) -> bool {
    use OrcaState::{Connected, Degraded};
    match (old, new) {
        (
            Connected {
                app_version: a,
                runtime_id: r,
                protocol: p,
                unread_hosts: h,
                ..
            },
            Connected {
                app_version: a2,
                runtime_id: r2,
                protocol: p2,
                unread_hosts: h2,
                ..
            },
        ) => (a, r, p, h) != (a2, r2, p2, h2),
        (
            Degraded {
                app_version: a,
                protocol: p,
                cli: c,
                off: o,
                partial: q,
                unread_hosts: h,
                ..
            },
            Degraded {
                app_version: a2,
                protocol: p2,
                cli: c2,
                off: o2,
                partial: q2,
                unread_hosts: h2,
                ..
            },
        ) => (a, p, c, o, q, h) != (a2, p2, c2, o2, q2, h2),
        _ => old != new,
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Reason::DiscoveryMissing => "discovery missing",
            Reason::DiscoveryInvalid => "discovery invalid",
            Reason::NoLocalTransport => "no local transport",
            Reason::UntrustedSocketDir => "untrusted socket dir",
            Reason::Unreachable => "unreachable",
            Reason::Timeout => "timeout",
            Reason::Protocol => "protocol",
            Reason::Remote => "remote error",
            Reason::Shape => "shape",
            Reason::TooLarge => "too large",
            Reason::CliNotFound => "cli not found",
            Reason::CliFailed => "cli failed",
            Reason::CliTimeout => "cli timeout",
            Reason::NotRunning => "not running",
        })
    }
}

fn list<T>(
    f: &mut fmt::Formatter<'_>,
    label: &str,
    items: &[T],
    item: impl Fn(&mut fmt::Formatter<'_>, &T) -> fmt::Result,
) -> fmt::Result {
    if items.is_empty() {
        return Ok(());
    }
    write!(f, "; {label}:")?;
    for (i, t) in items.iter().enumerate() {
        f.write_str(if i == 0 { " " } else { ", " })?;
        item(f, t)?;
    }
    Ok(())
}

impl fmt::Display for OrcaState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrcaState::Connected { app_version, .. } => write!(f, "connected (orca {app_version})"),
            OrcaState::Degraded {
                app_version,
                cli,
                off,
                partial,
                ..
            } => {
                write!(f, "degraded (orca {app_version})")?;
                list(f, "cli", cli, |f, (m, r, s)| {
                    write!(f, "{m} {r} every {s} s")
                })?;
                list(f, "off", off, |f, (m, r)| write!(f, "{m} {r}"))?;
                list(f, "partial", partial, |f, (m, p)| match p.total {
                    Some(t) => write!(f, "{m} {}/{t}", p.shown),
                    None => write!(f, "{m} {}", p.shown),
                })
            }
            OrcaState::Unsupported {
                app_version,
                reasons,
            } => {
                f.write_str("unsupported")?;
                if let Some(v) = app_version {
                    write!(f, " (orca {v})")?;
                }
                list(f, "methods", reasons, |f, (m, r)| write!(f, "{m} {r}"))
            }
            OrcaState::Unavailable { reason, .. } => write!(f, "unavailable: {reason}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_000;

    fn routes() -> [Route; Method::COUNT] {
        std::array::from_fn(|_| Route::new())
    }

    fn status() -> Status {
        Status {
            app_version: "1.4.259".into(),
            runtime_id: "rt-1".into(),
            protocol: Some(3),
        }
    }

    #[test]
    fn three_transport_failures_route_to_cli_then_retry_socket_after_60s() {
        let m = Method::TerminalList;
        let mut r = Route::new();
        for (i, why) in [Reason::Unreachable, Reason::Protocol]
            .into_iter()
            .enumerate()
        {
            r.socket_failed(m, why, i as u64 * T);
            assert_eq!(r.next(m, i as u64 * T), Some(Path::Socket));
        }
        r.socket_failed(m, Reason::Timeout, 2 * T);
        assert_eq!(r.path(), Path::Cli);
        assert_eq!(r.next(m, 2 * T), Some(Path::Cli));
        r.cli_ok(2 * T);
        assert_eq!(r.next(m, 3 * T), None, "CLI floor holds");
        assert_eq!(
            r.next(m, 62 * T),
            Some(Path::Socket),
            "socket retry after 60 s"
        );
        r.socket_failed(m, Reason::Unreachable, 62 * T);
        assert_eq!(r.path(), Path::Cli);
        assert_eq!(r.next(m, 121 * T), None);
        assert_eq!(r.next(m, 122 * T), Some(Path::Socket));
        r.socket_ok();
        assert_eq!(r.path(), Path::Socket);
        assert_eq!(r.next(m, 123 * T), Some(Path::Socket));
    }

    #[test]
    fn success_resets_transport_count() {
        let m = Method::Inbox;
        let mut r = Route::new();
        r.socket_failed(m, Reason::Timeout, 0);
        r.socket_failed(m, Reason::Timeout, 0);
        r.socket_ok();
        r.socket_failed(m, Reason::Timeout, 0);
        r.socket_failed(m, Reason::Timeout, 0);
        assert_eq!(r.path(), Path::Socket);
    }

    #[test]
    fn shape_routes_to_cli_until_reprobe() {
        let m = Method::WorktreePs;
        let mut r = Route::new();
        r.socket_failed(m, Reason::Shape, 0);
        assert_eq!(r.path(), Path::Cli);
        r.cli_ok(0);
        for t in [60, 299, 3_000] {
            assert_ne!(
                r.next(m, t * T),
                Some(Path::Socket),
                "no socket retry at {t} s"
            );
        }
        assert_eq!(r.next(m, 300 * T), Some(Path::Cli));
        r.cli_ok(300 * T);
        r.reprobe();
        assert_eq!(r.next(m, 301 * T), Some(Path::Socket));
        // Floor survives the re-probe if the method falls back again.
        r.socket_failed(m, Reason::Shape, 301 * T);
        assert_eq!(r.next(m, 301 * T), None);
    }

    #[test]
    fn full_omitted_until_reprobe() {
        let mut r = Route::new();
        assert!(r.full(Method::RunList));
        assert!(!r.full(Method::RepoList), "table has no --full");
        r.rejects_full();
        assert!(!r.full(Method::RunList));
        r.socket_ok();
        assert!(
            !r.full(Method::RunList),
            "socket success keeps the omission"
        );
        r.reprobe();
        assert!(r.full(Method::RunList));
    }

    #[test]
    fn terminal_show_off_60s_then_retried() {
        let m = Method::TerminalShow;
        let mut r = Route::new();
        r.socket_failed(m, Reason::Timeout, 0);
        assert_eq!(r.path(), Path::Socket, "no CLI path");
        assert_eq!(r.next(m, 59_999), None);
        assert_eq!(r.next(m, 60_000), Some(Path::Socket));
        let mut rs = routes();
        rs[m.index()] = r.clone();
        let s = derive(&rs, Some(&status()), None, &[], 0, Some(1));
        assert!(matches!(&s, OrcaState::Degraded { off, cli, .. }
            if **off == [(m, Reason::Timeout)] && cli.is_empty()));
        r.socket_ok();
        rs[m.index()] = r;
        assert!(matches!(
            derive(&rs, Some(&status()), None, &[], 0, Some(1)),
            OrcaState::Connected { .. }
        ));
    }

    #[test]
    fn route_cli_moves_cli_capable_methods_and_switches_show_off() {
        let mut rs = routes();
        rs[Method::RunList.index()].socket_failed(Method::RunList, Reason::Shape, 0);
        for m in Method::ALL {
            rs[m.index()].route_cli(m, Reason::Unreachable, 0);
        }
        for m in Method::ALL {
            let r = &rs[m.index()];
            match m {
                Method::TerminalShow | Method::ModelCatalog => assert_eq!(r.next(m, 0), None),
                _ => assert_eq!(r.path(), Path::Cli, "{m}"),
            }
        }
        assert_eq!(
            rs[Method::RunList.index()].why,
            Some(Reason::Shape),
            "shape route kept"
        );
        let s = derive(&rs, Some(&status()), None, &[], 0, Some(5));
        let OrcaState::Degraded { cli, off, .. } = &s else {
            panic!("{s:?}")
        };
        assert_eq!(cli.len(), 9);
        assert!(cli.contains(&(Method::TerminalList, Reason::Unreachable, 300)));
        assert!(cli.contains(&(Method::RunList, Reason::Shape, 600)));
        assert!(cli.contains(&(Method::StatusGet, Reason::Unreachable, 1800)));
        assert_eq!(
            **off,
            [
                (Method::TerminalShow, Reason::Unreachable),
                (Method::ModelCatalog, Reason::Unreachable)
            ]
        );
    }

    #[test]
    fn cli_shape_or_not_found_after_socket_shape_is_unsupported() {
        for cli_err in [Reason::Shape, Reason::CliNotFound] {
            let mut rs = routes();
            let r = &mut rs[Method::StatusGet.index()];
            r.socket_failed(Method::StatusGet, Reason::Shape, 0);
            r.cli_failed(cli_err, 0);
            assert_eq!(
                derive(&rs, Some(&status()), None, &[], 0, Some(1)),
                OrcaState::Unsupported {
                    app_version: Some("1.4.259".into()),
                    reasons: Box::new([(Method::StatusGet, cli_err)]),
                }
            );
            // CLI recovers: Degraded again.
            rs[Method::StatusGet.index()].cli_ok(1);
            assert!(matches!(
                derive(&rs, Some(&status()), None, &[], 0, Some(1)),
                OrcaState::Degraded { .. }
            ));
        }
    }

    #[test]
    fn cli_not_found_after_transport_failure_is_off() {
        let m = Method::RepoList;
        let mut rs = routes();
        for _ in 0..3 {
            rs[m.index()].socket_failed(m, Reason::Unreachable, 0);
        }
        rs[m.index()].cli_failed(Reason::CliNotFound, 0);
        let s = derive(&rs, Some(&status()), None, &[], 0, Some(1));
        assert!(
            matches!(&s, OrcaState::Degraded { cli, off, .. }
            if cli.is_empty() && **off == [(m, Reason::CliNotFound)]),
            "{s:?}"
        );
    }

    #[test]
    fn derive_connected_partial_and_unavailable() {
        let rs = routes();
        assert_eq!(
            derive(&rs, Some(&status()), None, &[], 0, Some(9)),
            OrcaState::Connected {
                app_version: "1.4.259".into(),
                runtime_id: "rt-1".into(),
                protocol: Some(3),
                unread_hosts: 0,
                last_read: 9,
            }
        );
        let p = Partial {
            shown: 4,
            total: Some(9),
            truncated: false,
            omitted_hosts: 0,
        };
        assert_eq!(
            derive(
                &rs,
                Some(&status()),
                None,
                &[(Method::WorktreePs, p)],
                0,
                Some(9)
            ),
            OrcaState::Degraded {
                app_version: "1.4.259".into(),
                protocol: Some(3),
                cli: Box::new([]),
                off: Box::new([]),
                partial: Box::new([(Method::WorktreePs, p)]),
                unread_hosts: 0,
                last_read: 9,
            }
        );
        assert_eq!(
            derive(
                &rs,
                Some(&status()),
                Some((Reason::DiscoveryMissing, 4)),
                &[],
                0,
                Some(3)
            ),
            OrcaState::Unavailable {
                reason: Reason::DiscoveryMissing,
                since: 4,
                last_good_read: Some(3),
            }
        );
    }

    #[test]
    fn dd8_probe_only_with_a_published_endpoint() {
        for r in [
            Reason::DiscoveryMissing,
            Reason::DiscoveryInvalid,
            Reason::NoLocalTransport,
            Reason::UntrustedSocketDir,
        ] {
            assert!(!should_probe_cli(r), "{r}");
        }
        for r in [Reason::Unreachable, Reason::Timeout, Reason::Protocol] {
            assert!(should_probe_cli(r), "{r}");
        }
    }

    #[test]
    fn state_changed_ignores_read_times() {
        let rs = routes();
        let a = derive(&rs, Some(&status()), None, &[], 0, Some(1));
        let b = derive(&rs, Some(&status()), None, &[], 0, Some(2));
        assert!(!state_changed(&a, &b));
        let mut rs2 = routes();
        for _ in 0..3 {
            rs2[1].socket_failed(Method::TerminalList, Reason::Timeout, 0);
        }
        let c = derive(&rs2, Some(&status()), None, &[], 0, Some(3));
        let d = derive(&rs2, Some(&status()), None, &[], 0, Some(4));
        assert!(state_changed(&b, &c));
        assert!(!state_changed(&c, &d));
        let mut s2 = status();
        s2.app_version = "1.4.260".into();
        assert!(state_changed(
            &a,
            &derive(&rs, Some(&s2), None, &[], 0, Some(1))
        ));
        // A change in the hosts whose terminals were not read is a change (R8.4).
        let h = derive(&rs, Some(&status()), None, &[], 2, Some(1));
        assert!(matches!(
            h,
            OrcaState::Connected {
                unread_hosts: 2,
                ..
            }
        ));
        assert!(state_changed(&a, &h));
        let u1 = derive(&rs, None, Some((Reason::Unreachable, 5)), &[], 0, None);
        let u2 = derive(&rs, None, Some((Reason::Unreachable, 5)), &[], 0, None);
        assert!(!state_changed(&u1, &u2));
        assert!(state_changed(&a, &u1));
    }

    #[test]
    fn display_and_debug_hold_no_token() {
        const TOKEN: &str = "tok-planted-7f3a9c";
        let secret = crate::discovery::Secret::new(TOKEN.as_bytes().into());
        let mut rs = routes();
        for m in Method::ALL {
            rs[m.index()].route_cli(m, Reason::Remote, 0);
        }
        let p = [(
            Method::TerminalList,
            Partial {
                shown: 1,
                total: None,
                truncated: false,
                omitted_hosts: 2,
            },
        )];
        let mut dead = routes();
        dead[0].socket_failed(Method::StatusGet, Reason::Shape, 0);
        dead[0].cli_failed(Reason::Shape, 0);
        let states = [
            derive(&routes(), Some(&status()), None, &[], 0, Some(1)),
            derive(&rs, Some(&status()), None, &p, 0, Some(1)),
            derive(&dead, Some(&status()), None, &[], 0, Some(1)),
            derive(&rs, None, Some((Reason::Unreachable, 1)), &[], 0, Some(1)),
        ];
        let mut out = format!("{secret:?} {rs:?}");
        for s in &states {
            fmt::Write::write_fmt(&mut out, format_args!("{s} {s:?}")).unwrap();
        }
        assert!(!out.contains(TOKEN), "{out}");
    }

    #[test]
    fn display_degraded_lists_methods_reasons_floors() {
        let s = OrcaState::Degraded {
            app_version: "1.4.259".into(),
            protocol: Some(3),
            cli: Box::new([(Method::TerminalList, Reason::Shape, 300)]),
            off: Box::new([(Method::TerminalShow, Reason::Timeout)]),
            partial: Box::new([(
                Method::WorktreePs,
                Partial {
                    shown: 4,
                    total: Some(9),
                    truncated: false,
                    omitted_hosts: 1,
                },
            )]),
            unread_hosts: 0,
            last_read: 7,
        };
        assert_eq!(
            s.to_string(),
            "degraded (orca 1.4.259); cli: terminal.list shape every 300 s; \
             off: terminal.show timeout; partial: worktree.ps 4/9"
        );
    }

    #[test]
    fn display_other_states() {
        let c = OrcaState::Connected {
            app_version: "1.4.259".into(),
            runtime_id: "rt-1".into(),
            protocol: None,
            unread_hosts: 0,
            last_read: 1,
        };
        assert_eq!(c.to_string(), "connected (orca 1.4.259)");
        let u = OrcaState::Unsupported {
            app_version: None,
            reasons: Box::new([(Method::StatusGet, Reason::Shape)]),
        };
        assert_eq!(u.to_string(), "unsupported; methods: status.get shape");
        let n = OrcaState::Unavailable {
            reason: Reason::DiscoveryMissing,
            since: 0,
            last_good_read: None,
        };
        assert_eq!(n.to_string(), "unavailable: discovery missing");
    }
}
