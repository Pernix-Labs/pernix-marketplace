//! System status (R15) from `Core`, the published Orca state and daemon info.

use std::borrow::Cow;

use pernix_model::wire::{
    CiRecState, CiStatusView, CliRouted, DaemonInfo, Footprint, MatrixStatusView, MethodReason,
    OrcaStateView, OrcaView, PartialList, ProjectRow, ReadPath, RepoRow,
    RepoState as RepoStateView, SectionAge, SyncView, SystemStatus,
};
use pernix_orca::{Method, OrcaState, Path, Reason, Sections};

use crate::core::{Core, RepoState};
use crate::orca::Published;

/// `buf` holds the machine names the view borrows.
pub fn build<'a>(
    core: &'a Core,
    orca: &'a Published,
    daemon: DaemonInfo<'a>,
    footprint: Option<Footprint>,
    buf: &'a mut String,
) -> SystemStatus<'a> {
    let slots = core.slots();
    // `Index::source` numbers open repos in slot order (`Core::rescan`).
    let mut pos = vec![None; slots.len()];
    let mut open = 0usize;
    for (p, s) in pos.iter_mut().zip(slots) {
        if s.repo.is_some() {
            *p = Some(open);
            open += 1;
        }
    }
    let mut items = vec![0u32; open];
    let index = core.index();
    for ix in 0..index.len() {
        if let Some(n) = items.get_mut(usize::from(index.source(ix))) {
            *n += 1;
        }
    }
    // Machine names are owned values in `Repo`; rows borrow them from `buf`.
    buf.clear();
    let ends: Vec<Option<(usize, usize)>> = slots
        .iter()
        .map(|s| {
            let m = s.machine()?;
            let start = buf.len();
            buf.push_str(m.as_str());
            Some((start, buf.len()))
        })
        .collect();
    let buf: &'a str = buf;
    let snap = &orca.snap;
    // Orca read times are monotonic ms; the wire carries epoch ms like `lastPush`.
    let (now, mono) = (core.cfg().clock.now().0, core.cfg().clock.mono_ms());
    let epoch = move |m: u64| {
        let ago = i64::try_from(mono.saturating_sub(m)).unwrap_or(i64::MAX);
        u64::try_from(now.saturating_sub(ago)).unwrap_or(0)
    };
    let repos = slots
        .iter()
        .zip(&pos)
        .zip(&ends)
        .enumerate()
        .map(|(ix, ((s, p), &m))| RepoRow {
            repo: &s.orca_id,
            name: snap
                .repos
                .rows
                .iter()
                .find(|r| r.id == s.orca_id)
                .map_or(&*s.orca_id, |r| &*r.name),
            // Slot paths come from Orca's JSON strings, so they are UTF-8.
            path: s.path.to_str().unwrap_or_default(),
            project: crate::project::project_of(snap, &s.orca_id),
            login: s.login(),
            last_push: s.last.push,
            last_fetch: s.last.fetch,
            items: p.and_then(|p| items.get(p)).copied().unwrap_or(0),
            state: repo_state(&s.state),
            machine: m.and_then(|(a, b)| buf.get(a..b)),
            ci: u16::try_from(ix)
                .ok()
                .and_then(|ix| core.ci_status(ix))
                .map(|c| CiStatusView {
                    state: c.state,
                    items: c.items,
                    head_mismatch: c.head_mismatch,
                    last_ok: c.last_ok,
                    next: c.next,
                    until: c.until,
                    command: match c.state {
                        CiRecState::AuthFailed if c.sign_in => {
                            Some("gh auth login --hostname github.com")
                        }
                        CiRecState::GhMissing => Some("install gh 2.40 or later"),
                        _ => None,
                    },
                }),
        })
        .collect();
    let sync = SyncView {
        repos_scanned: u32::try_from(open).unwrap_or(u32::MAX),
        last_push: slots.iter().filter_map(|s| s.last.push).max(),
        last_fetch: slots.iter().filter_map(|s| s.last.fetch).max(),
        commits_waiting: slots
            .iter()
            .filter_map(|s| s.repo.as_ref())
            .fold(0u32, |n, r| n.saturating_add(r.ahead())),
        own_logins: Cow::Borrowed(core.own_logins()),
    };
    // The state's read time moves only when the state is re-derived; section stamps move on every
    // good read, so the newest one is the real last good read.
    let newest = orca
        .ages(mono)
        .into_iter()
        .filter_map(|(_, _, age)| Some(mono.saturating_sub(age?)))
        .max();
    let read = move |t: u64| epoch(newest.map_or(t, |n| n.max(t)));
    SystemStatus {
        daemon,
        orca: OrcaView {
            state: state_view(&orca.state, epoch, read),
            last_good_read: match &orca.state {
                OrcaState::Connected { last_read, .. } | OrcaState::Degraded { last_read, .. } => {
                    Some(*last_read)
                }
                OrcaState::Unavailable { last_good_read, .. } => *last_good_read,
                OrcaState::Unsupported { .. } => None,
            }
            .map(read),
            terminals: len(snap.terminals.rows.len()),
            projects: len(snap.projects.rows.len()),
            sections: orca
                .ages(core.cfg().clock.mono_ms())
                .map(|(s, path, age)| SectionAge {
                    section: section_name(s),
                    path: match path {
                        Path::Socket => ReadPath::Socket,
                        Path::Cli => ReadPath::Cli,
                    },
                    age_ms: age,
                }),
            socket: orca.endpoint.as_deref().map(Cow::Borrowed),
            terminals_with_items: crate::orca::up(&orca.state).then(|| {
                let mut hs: Vec<&str> = core
                    .open_assignments()
                    .iter()
                    .map(|o| o.handle.as_str())
                    .filter(|h| orca.terms.row(h).is_some())
                    .collect();
                hs.sort_unstable();
                hs.dedup();
                len(hs.len())
            }),
        },
        sync,
        repos,
        // Orca order; keys Orca does not list get no row (R1.2).
        projects: Some(
            snap.projects
                .rows
                .iter()
                .map(|p| ProjectRow {
                    key: &p.id,
                    name: &p.name,
                })
                .collect(),
        ),
        agents: Some(MatrixStatusView {
            source: crate::catalog::source(core.matrix().source),
            read_at: core.matrix().read_at,
            reason: core.matrix().reason.as_deref().map(Cow::Borrowed),
        }),
        in_progress: Some(core.in_progress_view()),
        footprint,
    }
}

fn len(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn repo_state(s: &RepoState) -> RepoStateView<'_> {
    match s {
        RepoState::InSync => RepoStateView::InSync,
        RepoState::LocalCommitsOnly => RepoStateView::LocalCommitsOnly,
        RepoState::PushFailing { reason } => RepoStateView::PushFailing { reason },
        RepoState::PushNeedsCredentials { command } => {
            RepoStateView::PushNeedsCredentials { command }
        }
        RepoState::FetchFailing { reason } => RepoStateView::FetchFailing { reason },
        RepoState::FetchNeedsCredentials { command } => {
            RepoStateView::FetchNeedsCredentials { command }
        }
        RepoState::NeedsLogin => RepoStateView::NeedsLogin,
        RepoState::SkippedNotGit => RepoStateView::SkippedNotGit,
        RepoState::Unreadable { reason } => RepoStateView::Unreadable { reason },
    }
}

/// `read` converts read times, `epoch` the rest.
fn state_view(
    s: &OrcaState,
    epoch: impl Fn(u64) -> u64,
    read: impl Fn(u64) -> u64,
) -> OrcaStateView<'_> {
    let mr = |&(m, r): &(Method, Reason)| MethodReason {
        method: method_word(m),
        reason: reason_word(r),
    };
    match s {
        OrcaState::Connected {
            app_version,
            runtime_id,
            protocol,
            unread_hosts,
            last_read,
        } => OrcaStateView::Connected {
            app_version,
            runtime_id,
            protocol: *protocol,
            unread_hosts: (*unread_hosts > 0).then_some(*unread_hosts),
            last_read: read(*last_read),
        },
        OrcaState::Degraded {
            app_version,
            protocol,
            cli,
            off,
            partial,
            unread_hosts,
            last_read,
        } => OrcaStateView::Degraded {
            app_version,
            protocol: *protocol,
            cli: cli
                .iter()
                .map(|&(m, r, floor_s)| CliRouted {
                    method: method_word(m),
                    reason: reason_word(r),
                    floor_s,
                })
                .collect(),
            off: off.iter().map(mr).collect(),
            partial: partial
                .iter()
                .map(|&(m, p)| PartialList {
                    method: method_word(m),
                    reason: "partial",
                    shown: p.shown,
                    total: p.total,
                })
                .collect(),
            unread_hosts: (*unread_hosts > 0).then_some(*unread_hosts),
            last_read: read(*last_read),
        },
        OrcaState::Unsupported {
            app_version,
            reasons,
        } => OrcaStateView::Unsupported {
            app_version: app_version.as_deref(),
            reasons: reasons.iter().map(mr).collect(),
        },
        OrcaState::Unavailable { reason, since, .. } => OrcaStateView::Unavailable {
            reason: reason_word(*reason),
            since: epoch(*since),
        },
    }
}

fn section_name(s: Sections) -> &'static str {
    [
        (Sections::STATUS, "status"),
        (Sections::TERMINALS, "terminals"),
        (Sections::INBOX, "inbox"),
        (Sections::WORKTREES, "worktrees"),
        (Sections::AGENTS, "agents"),
        (Sections::WORKERS, "workers"),
        (Sections::RUNS, "runs"),
        (Sections::REPOS, "repos"),
        (Sections::PROJECTS, "projects"),
    ]
    .into_iter()
    .find(|&(b, _)| b == s)
    .map_or("unknown", |(_, n)| n)
}

/// Kebab name of an orca `Method` (wire contract: the enum's kebab name).
fn method_word(m: Method) -> &'static str {
    match m {
        Method::StatusGet => "status-get",
        Method::TerminalList => "terminal-list",
        Method::Inbox => "inbox",
        Method::WorktreePs => "worktree-ps",
        Method::TerminalShow => "terminal-show",
        Method::WorkerList => "worker-list",
        Method::RunList => "run-list",
        Method::RepoList => "repo-list",
        Method::ProjectList => "project-list",
        Method::AgentsInstalled => "agents-installed",
        Method::ModelCatalog => "model-catalog",
        Method::CliStatus => "cli-status",
        Method::AgentLaunch => "agent-launch",
    }
}

/// Kebab name of an orca `Reason` (wire contract: the enum's kebab name).
fn reason_word(r: Reason) -> &'static str {
    match r {
        Reason::DiscoveryMissing => "discovery-missing",
        Reason::DiscoveryInvalid => "discovery-invalid",
        Reason::NoLocalTransport => "no-local-transport",
        Reason::UntrustedSocketDir => "untrusted-socket-dir",
        Reason::Unreachable => "unreachable",
        Reason::Timeout => "timeout",
        Reason::Protocol => "protocol",
        Reason::Remote => "remote",
        Reason::Shape => "shape",
        Reason::TooLarge => "too-large",
        Reason::CliNotFound => "cli-not-found",
        Reason::CliFailed => "cli-failed",
        Reason::CliTimeout => "cli-timeout",
        Reason::NotRunning => "not-running",
    }
}
