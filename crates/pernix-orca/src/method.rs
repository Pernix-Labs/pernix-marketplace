//! The frozen read-only method table (R3.1, DD9). A closed enum: nothing outside it is sendable.

use std::fmt;

/// Every Orca read Pernix makes. The 9 socket methods of R3.1, the 2 catalog rows (R12, C13),
/// the CLI `status` probe (DD8) and the on-demand agent-launch settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Method {
    StatusGet,
    TerminalList,
    Inbox,
    WorktreePs,
    TerminalShow,
    WorkerList,
    RunList,
    RepoList,
    ProjectList,
    /// `preflight.installedAgents`; CLI `orca agent installed --json` (FD2).
    AgentsInstalled,
    /// `agentSession.modelCatalog`, one saved-only call per installed agent (FD3, probe F6).
    ModelCatalog,
    /// `orca status --json`: CLI liveness probe while the socket is down. No socket name.
    CliStatus,
    /// `settings.getAgentLaunch`: read on demand by `agent_permission`, never by the reader.
    AgentLaunch,
}

/// `workerList` recent read (R3.1 row "recent", R6.3): newest dispatches in any terminal state,
/// first page only, so failed and lost dispatches the `active` filter drops stay visible.
/// shortcut: a failed dispatch older than the newest 100 stays unseen; page further if that bites.
/// Socket only: no CLI argv (R5.6 budget).
pub const WORKER_RECENT_PARAMS: &[u8] = b"{\"limit\":100}";

/// `workerList` retained read: Orca (1.4.321) gives a running coordinator's dispatch the terminal
/// state `retained`, never `active`, so the active pages miss it. Socket only, paged to the end.
pub const WORKER_RETAINED_PARAMS: &[u8] = b"{\"terminalState\":\"retained\"}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// `terminal.list`, `inbox`; `status.get` every 5th T0.
    T0,
    /// `worktree.ps`, gated `terminal.show`.
    T1,
    T2,
    T2r,
    T2b,
    /// CLI `status` probe on the backoff cadence (DD8).
    Probe,
    /// Never due: read only when a caller asks.
    OnDemand,
}

/// Returned by `Method::from_name` for any name outside the table. Nothing is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAllowed;

struct Row {
    socket: Option<&'static str>,
    /// Static params object. Dynamic parts (terminal handle, cursor, agent) are added by the client.
    params: &'static [u8],
    tier: Tier,
    timeout_ms: u32,
    /// CLI argv without `--json` and `--full`; `None` = no CLI path.
    cli: Option<&'static [&'static str]>,
    cli_full: bool,
    miss: &'static [&'static str],
    /// CLI-mode floor in seconds (design "CLI fallback cost").
    floor_s: Option<u32>,
}

const fn row(
    socket: Option<&'static str>,
    params: &'static [u8],
    tier: Tier,
    cli: Option<&'static [&'static str]>,
    floor_s: Option<u32>,
) -> Row {
    Row {
        socket,
        params,
        tier,
        timeout_ms: 5_000,
        cli,
        cli_full: false,
        miss: &[],
        floor_s,
    }
}

/// Indexed by `Method as usize`.
const TABLE: [Row; Method::COUNT] = [
    row(
        Some("status.get"),
        b"{}",
        Tier::T0,
        Some(&["status"]),
        Some(1800),
    ),
    row(
        Some("terminal.list"),
        b"{\"includeVisualLayouts\":false}",
        Tier::T0,
        Some(&["terminal", "list"]),
        Some(300),
    ),
    Row {
        cli_full: true,
        ..row(
            Some("orchestration.inbox"),
            b"{\"limit\":10}",
            Tier::T0,
            Some(&["orchestration", "inbox", "--limit", "10"]),
            Some(600),
        )
    },
    row(
        Some("worktree.ps"),
        b"{}",
        Tier::T1,
        Some(&["worktree", "ps"]),
        Some(300),
    ),
    Row {
        miss: &["terminal_handle_stale", "terminal_not_found"],
        ..row(Some("terminal.show"), b"{}", Tier::T1, None, None)
    },
    Row {
        timeout_ms: 10_000,
        cli_full: true,
        ..row(
            Some("orchestration.workerList"),
            b"{\"terminalState\":\"active\"}",
            Tier::T2,
            Some(&["orchestration", "worker-list", "--terminal-state", "active"]),
            Some(300),
        )
    },
    Row {
        cli_full: true,
        ..row(
            Some("orchestration.runList"),
            b"{\"limit\":100}",
            Tier::T2r,
            Some(&["orchestration", "run-list", "--limit", "100"]),
            Some(600),
        )
    },
    row(
        Some("repo.list"),
        b"{}",
        Tier::T2b,
        Some(&["repo", "list"]),
        Some(1800),
    ),
    row(
        Some("project.list"),
        b"{}",
        Tier::T2b,
        Some(&["project", "list"]),
        Some(1800),
    ),
    row(
        Some("preflight.installedAgents"),
        b"{}",
        Tier::T2b,
        Some(&["agent", "installed"]),
        Some(1800),
    ),
    // `savedOnly`: a read without it starts a catalog listing in Orca on every poll (probe F6).
    row(
        Some("agentSession.modelCatalog"),
        b"{\"savedOnly\":true}",
        Tier::T2b,
        None,
        None,
    ),
    row(None, b"{}", Tier::Probe, Some(&["status"]), Some(1800)),
    row(
        Some("settings.getAgentLaunch"),
        b"null",
        Tier::OnDemand,
        None,
        None,
    ),
];

impl Method {
    pub const COUNT: usize = 13;

    /// The 11 socket methods the reader polls (R3.1 + C13), in table order.
    pub const ALL: [Method; 11] = [
        Method::StatusGet,
        Method::TerminalList,
        Method::Inbox,
        Method::WorktreePs,
        Method::TerminalShow,
        Method::WorkerList,
        Method::RunList,
        Method::RepoList,
        Method::ProjectList,
        Method::AgentsInstalled,
        Method::ModelCatalog,
    ];

    fn row(self) -> &'static Row {
        &TABLE[self as usize]
    }

    /// Stable index into per-method arrays (`0..COUNT`).
    pub fn index(self) -> usize {
        self as usize
    }

    /// Socket method name; `None` for the CLI-only `status` probe.
    pub fn socket_name(self) -> Option<&'static str> {
        self.row().socket
    }

    /// Socket name, or `status` for the CLI probe. Used in `Display` and logs.
    pub fn name(self) -> &'static str {
        self.row().socket.unwrap_or("status")
    }

    pub fn params(self) -> &'static [u8] {
        self.row().params
    }

    pub fn tier(self) -> Tier {
        self.row().tier
    }

    /// Default socket call timeout (R2.5). `Config.timeouts` may shorten it in tests.
    pub fn timeout_ms(self) -> u32 {
        self.row().timeout_ms
    }

    pub fn cli_args(self) -> Option<&'static [&'static str]> {
        self.row().cli
    }

    /// Whether the CLI path passes `--full` (until a `rejectsFull`, R5.5).
    pub fn cli_full(self) -> bool {
        self.row().cli_full
    }

    /// Remote codes meaning "item gone", not drift (R4.6).
    pub fn miss_codes(self) -> &'static [&'static str] {
        self.row().miss
    }

    /// Minimum seconds between CLI reads of this method (R5.6 as amended).
    pub fn cli_floor_s(self) -> Option<u32> {
        self.row().floor_s
    }

    /// For the recorder, which takes names from argv (DD9). `status` names the CLI probe.
    pub fn from_name(name: &str) -> Result<Method, NotAllowed> {
        Method::ALL
            .into_iter()
            .chain([Method::CliStatus, Method::AgentLaunch])
            .find(|m| m.name() == name)
            .ok_or(NotAllowed)
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_is_exactly_the_r3_1_table() {
        let names: Vec<_> = Method::ALL.iter().map(|m| m.socket_name()).collect();
        assert_eq!(
            names,
            [
                "status.get",
                "terminal.list",
                "orchestration.inbox",
                "worktree.ps",
                "terminal.show",
                "orchestration.workerList",
                "orchestration.runList",
                "repo.list",
                "project.list",
                "preflight.installedAgents",
                "agentSession.modelCatalog",
            ]
            .map(Some)
        );
        assert_eq!(Method::CliStatus.socket_name(), None);
        assert_eq!(
            Method::AgentLaunch.socket_name(),
            Some("settings.getAgentLaunch")
        );
        for (i, m) in Method::ALL
            .into_iter()
            .chain([Method::CliStatus, Method::AgentLaunch])
            .enumerate()
        {
            assert_eq!(m.index(), i);
        }
    }

    // watch-doorbell C2: the CLI table holds reads only; the doorbell send lives in `bell.rs`.
    #[test]
    fn cli_args_are_reads_only() {
        const READS: [&[&str]; 9] = [
            &["status"],
            &["terminal", "list"],
            &["orchestration", "inbox"],
            &["worktree", "ps"],
            &["orchestration", "worker-list"],
            &["orchestration", "run-list"],
            &["repo", "list"],
            &["project", "list"],
            &["agent", "installed"],
        ];
        for m in Method::ALL.into_iter().chain([Method::CliStatus]) {
            let Some(args) = m.cli_args() else { continue };
            let verb: Vec<&str> = args
                .iter()
                .copied()
                .take_while(|a| !a.starts_with("--"))
                .collect();
            assert!(READS.contains(&verb.as_slice()), "{m}: {verb:?}");
        }
    }

    // R3.5: no socket method or CLI argv takes or acknowledges mail.
    #[test]
    fn no_consuming_or_ack_call() {
        for m in Method::ALL.into_iter().chain([Method::CliStatus]) {
            if let Some(name) = m.socket_name() {
                for bad in ["check", "ack", "markRead", "take"] {
                    assert!(!name.contains(bad), "{name} contains {bad}");
                }
            }
            for arg in m.cli_args().unwrap_or(&[]) {
                assert_ne!(*arg, "check", "{m}");
                assert!(!arg.starts_with("--ack"), "{m}: {arg}");
            }
        }
    }

    // R2.7 / R3.2: names outside the table are unrepresentable.
    #[test]
    fn from_name_allows_table_only() {
        assert_eq!(Method::from_name("orchestration.check"), Err(NotAllowed));
        assert_eq!(Method::from_name("worktree.list"), Err(NotAllowed));
        assert_eq!(Method::from_name(""), Err(NotAllowed));
        assert_eq!(Method::from_name("agentSession.list"), Err(NotAllowed));
        assert_eq!(Method::from_name("preflight.check"), Err(NotAllowed));
        // The whole settings, and the write beside the one settings read.
        assert_eq!(Method::from_name("settings.get"), Err(NotAllowed));
        assert_eq!(
            Method::from_name("settings.mutateAgentLaunch"),
            Err(NotAllowed)
        );
        for m in Method::ALL {
            assert_eq!(Method::from_name(m.name()), Ok(m));
        }
        assert_eq!(Method::from_name("status"), Ok(Method::CliStatus));
    }

    #[test]
    fn table_rows() {
        assert_eq!(Method::WorkerList.timeout_ms(), 10_000);
        assert_eq!(Method::TerminalList.timeout_ms(), 5_000);
        assert_eq!(Method::TerminalShow.cli_args(), None);
        assert_eq!(Method::TerminalShow.cli_floor_s(), None);
        assert_eq!(
            Method::TerminalShow.miss_codes(),
            ["terminal_handle_stale", "terminal_not_found"]
        );
        let full: Vec<_> = Method::ALL.into_iter().filter(|m| m.cli_full()).collect();
        assert_eq!(full, [Method::Inbox, Method::WorkerList, Method::RunList]);
        let floors = [1800, 300, 600, 300, 0, 300, 600, 1800, 1800, 1800, 0, 1800];
        for (m, f) in Method::ALL
            .into_iter()
            .chain([Method::CliStatus])
            .zip(floors)
        {
            assert_eq!(m.cli_floor_s().unwrap_or(0), f, "{m}");
        }
        assert_eq!(
            Method::TerminalList.params(),
            b"{\"includeVisualLayouts\":false}"
        );
        assert_eq!(
            Method::AgentsInstalled.cli_args(),
            Some(&["agent", "installed"][..])
        );
        assert_eq!(Method::ModelCatalog.cli_args(), None);
        assert_eq!(Method::AgentLaunch.cli_args(), None);
        assert_eq!(Method::AgentLaunch.tier(), Tier::OnDemand);
        // F6 / FD3: saved-only, never `relist` or `waitForListing`.
        assert_eq!(Method::ModelCatalog.params(), b"{\"savedOnly\":true}");
    }
}
