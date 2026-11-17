//! Per-method read path and the typed Orca state for System status (R8, design "State").

use std::fmt;

use crate::method::Method;
use crate::snapshot::{Partial, Path};

/// Orca connection state, 1:1 with the screen 12 card (R8.1).
/// `Display` prints method names, reason words and versions only (R8.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrcaState {
    Connected {
        app_version: Box<str>,
        runtime_id: Box<str>,
        protocol: Option<u32>,
        last_read: u64,
    },
    /// Also `Connected` with a partial section (empty `cli` and `off`).
    Degraded {
        app_version: Box<str>,
        protocol: Option<u32>,
        /// CLI-routed methods with reason and CLI-mode floor in seconds.
        cli: Box<[(Method, Reason, u32)]>,
        /// Switched-off methods (`terminal.show`, R8.2).
        off: Box<[(Method, Reason)]>,
        partial: Box<[(Method, Partial)]>,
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
#[allow(dead_code)] // stub: task 3 implements transitions
#[derive(Clone, Debug)]
pub(crate) struct Route {
    path: Path,
    why: Option<Reason>,
    transport_fails: u8,
    no_full: bool,
    socket_retry_at: Option<u64>,
    off_until: Option<u64>,
    cli_shape_failed: bool,
    last_cli_at: Option<u64>,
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
                    omitted_hosts: 1,
                },
            )]),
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
