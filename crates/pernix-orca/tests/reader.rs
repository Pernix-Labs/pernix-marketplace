//! `Reader` against `FakeRuntime` and the fake CLI, with inline JSON fixtures (no live data).

mod support;

use std::fs;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pernix_orca::fake::{FakeRuntime, Script};
use pernix_orca::{
    BlockedSource, CliEnv, Config, Method, OrcaState, Path, Reader, Reason, Sections, Timeouts,
    WaitKind, wait_kind,
};

const H1: &str = "term_00000000-0000-4000-8000-000000000001";
const H2: &str = "term_00000000-0000-4000-8000-000000000002";
const S: u64 = 1_000;

const STATUS: &str = r#"{"runtimeId":"x","appVersion":"1.4.259","runtimeProtocolVersion":3}"#;
const REPOS: &str = r#"{"repos":[{"id":"r1","displayName":"repo-1","path":"/h/u/a"},{"id":"r2","displayName":"repo-2","path":"/h/u/b"}]}"#;
const PS_WAIT: &str = r#"{"worktrees":[{"worktreeId":"r1::/h/u/a","repoId":"r1","path":"/h/u/a","agents":[{"paneKey":"tab-a:leaf-1","state":"idle","agentWait":null},{"paneKey":"tab-b:leaf-2","state":"idle","agentWait":null}]}]}"#;
const PS_NO_WAIT: &str = r#"{"worktrees":[{"worktreeId":"r1::/h/u/a","repoId":"r1","path":"/h/u/a","agents":[{"paneKey":"tab-a:leaf-1","state":"idle"},{"paneKey":"tab-b:leaf-2","state":"idle"}]}]}"#;
const PS_BAD: &str = r#"{"worktrees":{}}"#;

fn terminals(last_output: u64) -> String {
    format!(
        r#"{{"terminals":[{{"handle":"{H1}","tabId":"tab-a","leafId":"leaf-1","worktreeId":"r1::/h/u/a","connected":true,"writable":true,"orphaned":false,"title":"t","lastOutputAt":{last_output}}},{{"handle":"{H2}","tabId":"tab-b","leafId":"leaf-2","worktreeId":"r1::/h/u/a","connected":true,"writable":true,"orphaned":false}}]}}"#
    )
}

fn inbox(seq: u64) -> String {
    format!(
        r#"{{"messages":[{{"id":"msg_1","type":"status","sequence":{seq},"from_handle":"{H1}","to_handle":"{H2}","run_id":"run_1","subject":"s"}}]}}"#
    )
}

/// Socket results by method name (the fake's default fixture files).
fn socket_fixtures() -> Vec<(&'static str, String)> {
    vec![
        ("status.get", STATUS.into()),
        ("terminal.list", terminals(100)),
        ("orchestration.inbox", inbox(5)),
        ("worktree.ps", PS_WAIT.into()),
        (
            "terminal.show",
            format!(
                r#"{{"{H1}":{{"terminal":{{"handle":"{H1}","agentWait":{{"kind":"input"}}}}}},"{H2}":{{"terminal":{{"handle":"{H2}","agentWait":null}}}}}}"#
            ),
        ),
        (
            "orchestration.workerList",
            format!(
                r#"{{"workers":[{{"dispatchId":"ctx_1","agentTerminalHandle":"{H1}","terminalState":"active"}}],"page":{{"hasMore":false}}}}"#
            ),
        ),
        (
            "orchestration.runList",
            format!(r#"{{"runs":[{{"id":"run_1","coordinator_handle":"{H2}"}}]}}"#),
        ),
        ("repo.list", REPOS.into()),
        (
            "project.list",
            r#"{"projects":[{"id":"p1","displayName":"proj-1","sourceRepoIds":["r1","r2"]}]}"#
                .into(),
        ),
    ]
}

/// CLI argv (table + `--json` [+ `--full`]) per socket fixture name.
const ARGV: [(&str, &str); 7] = [
    ("terminal.list", "terminal list --json"),
    (
        "orchestration.inbox",
        "orchestration inbox --limit 10 --json --full",
    ),
    ("worktree.ps", "worktree ps --json"),
    (
        "orchestration.workerList",
        "orchestration worker-list --terminal-state active --json --full",
    ),
    (
        "orchestration.runList",
        "orchestration run-list --limit 100 --json --full",
    ),
    ("repo.list", "repo list --json"),
    ("project.list", "project list --json"),
];

struct Env {
    scratch: support::Scratch,
    fake: FakeRuntime,
    cli: PathBuf,
}

impl Env {
    /// Fake runtime on the default fixtures; `cli` = fake CLI serving the same rows, else a missing path.
    fn new(tag: &str, cli: bool) -> Env {
        let scratch = support::Scratch::new(tag);
        let dir = scratch.path().join("f");
        fs::create_dir_all(&dir).unwrap();
        for (name, json) in socket_fixtures() {
            fs::write(dir.join(format!("{name}.json")), json).unwrap();
        }
        let fake = FakeRuntime::start(&dir);
        let cli = if cli {
            fake_cli(scratch.path(), &[])
        } else {
            scratch.path().join("no-orca")
        };
        Env { scratch, fake, cli }
    }

    fn set(&self, name: &str, json: &str) {
        fs::write(
            self.scratch.path().join("f").join(format!("{name}.json")),
            json,
        )
        .unwrap();
    }

    fn reader(&self) -> Reader {
        Reader::new(config(self.fake.user_data_dir(), &self.cli))
    }

    fn calls(&self, name: &str) -> usize {
        self.fake
            .calls()
            .iter()
            .filter(|(m, _)| &**m == name)
            .count()
    }
}

fn config(user_data: &FsPath, cli: &FsPath) -> Config {
    Config {
        user_data_dir: Some(user_data.to_owned()),
        orca_cli: Some(cli.to_owned()),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: Duration::from_secs(2),
            worker_list: Duration::from_secs(2),
            cli: Duration::from_secs(5),
        },
    }
}

/// Fake CLI answering every table argv with the socket fixtures, `overrides` (name, result) first.
fn fake_cli(dir: &FsPath, overrides: &[(&str, &str)]) -> PathBuf {
    let mut cfg = vec!["status --json\tstatus.json\t0".to_owned()];
    let mut files = vec![(
        "status.json".to_owned(),
        r#"{"ok":true,"result":{"runtime":{"reachable":true,"runtimeId":"rt-cli","appVersion":"1.4.259"}}}"#
            .to_owned(),
    )];
    let fixtures = socket_fixtures();
    for (name, argv) in ARGV {
        let result = overrides
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, r)| (*r).to_owned())
            .or_else(|| {
                fixtures
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, r)| r.clone())
            })
            .unwrap();
        cfg.push(format!("{argv}\t{name}.cli.json\t0"));
        files.push((
            format!("{name}.cli.json"),
            format!(r#"{{"ok":true,"result":{result}}}"#),
        ));
    }
    let cfg: Vec<&str> = cfg.iter().map(String::as_str).collect();
    let exe = support::fake_cli(dir, &cfg);
    for (name, body) in files {
        fs::write(exe.with_file_name(name), body).unwrap();
    }
    exe
}

/// Fake CLI argv log lines starting with `prefix`.
fn spawned(exe: &FsPath, prefix: &str) -> usize {
    fs::read_to_string(exe.with_file_name("fake-orca.log"))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with(prefix))
        .count()
}

fn spawned_total(exe: &FsPath) -> usize {
    spawned(exe, "")
}

#[test]
fn first_tick_fills_every_section() {
    let env = Env::new("rd-first", true);
    let mut r = env.reader();
    let t = r.tick(0);
    assert_eq!(t.changed, Sections::ALL);
    assert!(t.state_changed);
    assert!(
        matches!(r.state(), OrcaState::Connected { app_version, .. } if &**app_version == "1.4.259"),
        "{}",
        r.state()
    );
    let s = r.snapshot();
    assert_eq!(s.status.rows.protocol, Some(3));
    assert_eq!(s.terminals.rows.len(), 2);
    assert_eq!(&*s.terminals.rows[0].pane_key, "tab-a:leaf-1");
    assert_eq!(s.inbox.rows.newest, Some(5));
    assert_eq!(s.worktrees.rows.len(), 1);
    assert_eq!(s.agents.rows.len(), 2);
    assert_eq!(&*s.workers.rows[0].dispatch_id, "ctx_1");
    assert_eq!(s.runs.rows[0].coordinator_handle.as_deref(), Some(H2));
    assert_eq!(s.repos.rows.len(), 2);
    assert_eq!(&*s.projects.rows[0].repo_ids[1], "r2");
    for (bit, path, age) in r.ages(0) {
        assert_eq!((path, age), (Path::Socket, Some(0)), "{bit:?}");
    }
    // Healthy: zero processes (R5.8); `ps` carries `agentWait`, so no `terminal.show`.
    assert_eq!(spawned_total(&env.cli), 0);
    assert_eq!(r.stats().cli_spawns, 0);
    assert_eq!(env.calls("terminal.show"), 0);
}

#[test]
fn unchanged_tick_is_unchanged() {
    let env = Env::new("rd-same", false);
    let mut r = env.reader();
    r.tick(0);
    let before = Arc::clone(r.snapshot());
    r.read_now(5 * S);
    let t = r.tick(5 * S);
    assert_eq!(t.changed, Sections::EMPTY);
    assert!(!t.state_changed);
    assert_eq!(env.calls("repo.list"), 2, "read_now read every tier");
    assert!(Arc::ptr_eq(&before, r.snapshot()), "no new snapshot");
}

#[test]
fn one_changed_row_changes_only_its_section() {
    let env = Env::new("rd-row", false);
    let mut r = env.reader();
    r.tick(0);
    let before = Arc::clone(r.snapshot());
    env.set("repo.list", &REPOS.replace("/h/u/b", "/h/u/c"));
    r.read_now(5 * S);
    let t = r.tick(5 * S);
    assert_eq!(t.changed, Sections::REPOS);
    let after = r.snapshot();
    assert!(!Arc::ptr_eq(&before, after));
    assert_eq!(&*after.repos.rows[1].path, "/h/u/c");
    assert!(Arc::ptr_eq(&before.terminals.rows, &after.terminals.rows));
    assert!(Arc::ptr_eq(&before.projects.rows, &after.projects.rows));
    assert!(Arc::ptr_eq(&before.status.rows, &after.status.rows));
    assert_eq!(
        &*before.repos.rows[1].path, "/h/u/b",
        "old snapshot untouched"
    );
    // A project list cut short is a change with the same rows, and so is the next whole one.
    let list = |ids: &str, more: &str| {
        format!(
            r#"{{"projects":[{{"id":"p1","displayName":"proj-1","sourceRepoIds":[{ids}]}}]{more}}}"#
        )
    };
    let two = r#""r1","r2""#;
    for (i, (json, cut)) in [
        (list(r#""r1","r2",null"#, ""), true),
        (list(two, ""), false),
        (list(two, r#","truncated":true"#), true),
    ]
    .into_iter()
    .enumerate()
    {
        env.set("project.list", &json);
        let now = (i as u64 + 2) * 5 * S;
        r.read_now(now);
        let changed = r.tick(now).changed;
        let got = (changed, r.snapshot().projects.partial.is_some());
        assert_eq!(got, (Sections::PROJECTS, cut), "{json}");
    }
}

#[test]
fn row_order_shuffle_is_unchanged() {
    let env = Env::new("rd-order", false);
    let mut r = env.reader();
    r.tick(0);
    env.set(
        "repo.list",
        r#"{"repos":[{"path":"/h/u/b","id":"r2","displayName":"repo-2"},{"id":"r1","displayName":"repo-1","path":"/h/u/a"}]}"#,
    );
    r.read_now(5 * S);
    assert_eq!(r.tick(5 * S).changed, Sections::EMPTY);
}

#[test]
fn set_watched_bands() {
    let env = Env::new("rd-band", false);
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(r.next_due(0), 10 * S, "unwatched");
    r.set_watched(true);
    assert_eq!(r.next_due(0), 5 * S, "watched, idle");
    env.set("worktree.ps", &PS_WAIT.replacen("idle", "working", 1));
    r.read_now(S);
    assert!(r.tick(S).changed.contains(Sections::AGENTS));
    assert_eq!(r.next_due(S), 3 * S, "watched, working agent: 2 s");
    r.set_watched(false);
    assert_eq!(r.next_due(S), 11 * S, "unwatched again");
}

#[test]
fn expert_rows_parse_and_set_consults_open_keeps_t1_at_10s() {
    let env = Env::new("rd-expert", false);
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/worktree-ps-expert.json"
    );
    env.set("worktree.ps", &fs::read_to_string(fixture).unwrap());
    let mut r = env.reader();
    r.tick(0);
    let a = &r.snapshot().agents.rows;
    assert_eq!(a[0].address.as_deref(), Some(H1));
    assert_eq!(a[0].state_started_at, Some(1_766_660_003_394));
    assert_eq!(
        a[0].last_assistant_message.as_deref(),
        Some("QUILL: The package name is `pernix-cli` (line 2).\nNothing was changed.")
    );
    assert_eq!(
        (
            a[0].program_kind.as_deref(),
            a[0].program_message.as_deref()
        ),
        (None, None)
    );
    assert_eq!(
        (a[1].address.as_deref(), &*a[1].state),
        (Some(H2), "waiting")
    );
    assert_eq!(a[1].program_kind.as_deref(), Some("permission"));
    assert_eq!(
        a[1].program_message.as_deref(),
        Some("approve Bash: touch /tmp/pernix-expert-probe.txt")
    );

    // Unwatched: T1 every 60 s; an open expert turn moves it to 10 s, T0 stays unwatched.
    r.tick(10 * S);
    assert_eq!(env.calls("worktree.ps"), 1);
    r.set_consults_open(true);
    assert_eq!(r.next_due(10 * S), 10 * S, "T1 due at 0 + 10 s");
    r.tick(10 * S);
    assert_eq!(env.calls("worktree.ps"), 2);
    assert_eq!(r.next_due(10 * S), 20 * S, "T0 band stays 10 s");
    r.set_consults_open(false);
    r.tick(20 * S);
    assert_eq!(env.calls("worktree.ps"), 2, "back to 60 s");
}

#[test]
fn t1_runs_on_t0_change_else_on_cadence() {
    let env = Env::new("rd-gate", false);
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(env.calls("worktree.ps"), 1);
    assert_eq!(r.tick(10 * S).changed, Sections::EMPTY);
    assert_eq!(env.calls("terminal.list"), 2);
    assert_eq!(env.calls("worktree.ps"), 1, "no T0 change, T1 not due");
    env.set("terminal.list", &terminals(200));
    assert!(r.tick(20 * S).changed.contains(Sections::TERMINALS));
    assert_eq!(env.calls("worktree.ps"), 2, "lastOutputAt moved");
    env.set("orchestration.inbox", &inbox(6));
    assert!(r.tick(30 * S).changed.contains(Sections::INBOX));
    assert_eq!(env.calls("worktree.ps"), 3, "inbox sequence moved");
    r.tick(40 * S);
    r.tick(50 * S);
    assert_eq!(env.calls("worktree.ps"), 3);
    r.tick(90 * S);
    assert_eq!(env.calls("worktree.ps"), 4, "60 s unwatched cadence");
}

#[test]
fn terminal_show_only_when_ps_lacks_agent_wait() {
    let env = Env::new("rd-show", false);
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(env.calls("terminal.show"), 0, "ps carries agentWait");

    env.set("worktree.ps", PS_NO_WAIT);
    r.read_now(5 * S);
    let t = r.tick(5 * S);
    assert!(t.changed.contains(Sections::AGENTS));
    assert_eq!(env.calls("terminal.show"), 2, "one per agent terminal");
    let shown: Vec<_> = env
        .fake
        .calls()
        .into_iter()
        .filter(|(m, _)| &**m == "terminal.show")
        .map(|(_, p)| String::from_utf8(p.into()).unwrap())
        .collect();
    assert!(shown[0].contains(H1) && shown[1].contains(H2), "{shown:?}");
    let a = &r.snapshot().agents.rows;
    assert_eq!(
        (a[0].blocked, a[0].blocked_source),
        (Some(true), Some(BlockedSource::Show))
    );
    assert_eq!(
        (a[1].blocked, a[1].blocked_source),
        (Some(false), Some(BlockedSource::Show))
    );

    // Nothing moved and under 60 s: no show, unchanged.
    r.read_now(10 * S);
    assert_eq!(r.tick(10 * S).changed, Sections::EMPTY);
    assert_eq!(env.calls("terminal.show"), 2);
    // `lastOutputAt` moved on H1 only.
    env.set("terminal.list", &terminals(300));
    r.read_now(15 * S);
    r.tick(15 * S);
    assert_eq!(env.calls("terminal.show"), 3);
}

#[test]
fn terminal_show_skips_permission_rows() {
    let env = Env::new("rd-show-perm", false);
    env.set(
        "worktree.ps",
        &PS_NO_WAIT.replacen(
            r#""state":"idle"}"#,
            r#""state":"idle","programStatus":{"kind":"permission"}}"#,
            1,
        ),
    );
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(
        r.snapshot().agents.rows[0].blocked_source,
        Some(BlockedSource::Permission)
    );
    let shown: Vec<_> = env
        .fake
        .calls()
        .into_iter()
        .filter(|(m, _)| &**m == "terminal.show")
        .map(|(_, p)| String::from_utf8(p.into()).unwrap())
        .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains(H2));
    // Past the 60 s show age: still only the undecided row.
    r.tick(70 * S);
    assert_eq!(env.calls("terminal.show"), 2);
}

#[test]
fn orca_closed_is_unavailable_with_zero_spawns() {
    let scratch = support::Scratch::new("rd-closed");
    let cli = fake_cli(scratch.path(), &[]);
    let empty = scratch.path().join("user-data");
    fs::create_dir_all(&empty).unwrap();
    let mut r = Reader::new(config(&empty, &cli));
    let t = r.tick(0);
    assert!(t.state_changed);
    assert!(
        matches!(
            r.state(),
            OrcaState::Unavailable {
                reason: Reason::DiscoveryMissing,
                since: 0,
                last_good_read: None
            }
        ),
        "{:?}",
        r.state()
    );
    assert_eq!(r.next_due(0), 2 * S, "backoff 2 s");
    assert!(!r.tick(2 * S).state_changed);
    assert_eq!(r.next_due(2 * S), 7 * S, "then 5 s");
    assert_eq!(spawned_total(&cli), 0);
    assert_eq!(r.stats().cli_spawns, 0);
}

#[test]
fn socket_down_cli_reachable_is_degraded_all_cli_with_floors() {
    let env = Env::new("rd-down", true);
    env.fake.stop();
    let mut r = env.reader();
    r.tick(0);
    let OrcaState::Degraded { cli, off, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    let cli_methods: Vec<_> = cli.iter().map(|(m, _, _)| *m).collect();
    let want: Vec<_> = Method::ALL
        .into_iter()
        .filter(|m| m.cli_args().is_some())
        .collect();
    assert_eq!(cli_methods, want);
    for (m, why, floor) in cli.iter() {
        assert_eq!(
            (*why, Some(*floor)),
            (Reason::Unreachable, m.cli_floor_s()),
            "{m}"
        );
    }
    assert_eq!(
        off.iter().map(|(m, _)| *m).collect::<Vec<_>>(),
        [Method::TerminalShow, Method::ModelCatalog]
    );
    let s = r.snapshot();
    assert_eq!(s.terminals.path, Path::Cli);
    assert_eq!(s.terminals.rows.len(), 2, "same typed rows over the CLI");
    assert_eq!(s.runs.path, Path::Cli);
    assert_eq!(&*s.status.rows.runtime_id, "rt-cli");
    assert_eq!(spawned(&env.cli, "status"), 1, "one CLI probe");
    assert_eq!(spawned(&env.cli, "terminal list"), 1);

    // Ticks driven by `next_due` up to the 300 s floor: one more `terminal list`, none in between.
    let mut now = 0;
    while now < 300 * S {
        now = r.next_due(now).max(now + 1);
        r.tick(now);
        if now < 300 * S {
            assert_eq!(spawned(&env.cli, "terminal list"), 1, "at {now}");
        }
    }
    assert_eq!(spawned(&env.cli, "terminal list"), 2);
    assert_eq!(spawned(&env.cli, "repo list"), 1, "1800 s floor");
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    assert_eq!(r.stats().cli_spawns, spawned_total(&env.cli) as u64);
}

#[test]
fn shape_drift_routes_to_cli_degraded() {
    let env = Env::new("rd-shape", true);
    env.set("worktree.ps", PS_BAD);
    let mut r = env.reader();
    r.tick(0);
    let OrcaState::Degraded { cli, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert_eq!(&cli[..], [(Method::WorktreePs, Reason::Shape, 300)]);
    assert!(r.last_error(Method::WorktreePs).is_some());
    assert_eq!(r.snapshot().worktrees.read_at, None, "no good read yet");

    r.read_now(5 * S);
    let t = r.tick(5 * S);
    assert!(t.changed.contains(Sections::WORKTREES | Sections::AGENTS));
    assert_eq!(r.snapshot().worktrees.path, Path::Cli);
    assert_eq!(spawned(&env.cli, "worktree ps"), 1);
    assert_eq!(spawned_total(&env.cli), 1, "only the routed method spawns");
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
}

#[test]
fn cli_also_drifted_is_unsupported() {
    let env = Env::new("rd-unsup", false);
    let cli = fake_cli(env.scratch.path(), &[("worktree.ps", PS_BAD)]);
    env.set("worktree.ps", PS_BAD);
    let mut r = Reader::new(config(env.fake.user_data_dir(), &cli));
    r.tick(0);
    r.read_now(5 * S);
    let t = r.tick(5 * S);
    assert!(t.state_changed);
    let OrcaState::Unsupported {
        app_version,
        reasons,
    } = r.state()
    else {
        panic!("{:?}", r.state());
    };
    assert_eq!(app_version.as_deref(), Some("1.4.259"));
    assert_eq!(&reasons[..], [(Method::WorktreePs, Reason::Shape)]);
    assert!(spawned_total(&cli) > 0);
    assert_eq!(
        r.stats().cli_spawns,
        spawned_total(&cli) as u64,
        "each spawn once"
    );
}

#[test]
fn status_shape_with_cli_missing_stays_unsupported() {
    let env = Env::new("rd-status-shape", false);
    env.set(
        "status.get",
        r#"{"runtimeId":"x","runtimeProtocolVersion":3}"#,
    );
    let mut r = env.reader();
    let mut now = 0;
    r.tick(now);
    // Degraded until the CLI status slot fails, then Unsupported for good.
    while !matches!(r.state(), OrcaState::Unsupported { .. }) {
        assert!(now < 60 * S, "{:?}", r.state());
        now = r.next_due(now).max(now + 1);
        r.tick(now);
    }
    while now < 4000 * S {
        now = r.next_due(now).max(now + 1);
        r.tick(now);
        let OrcaState::Unsupported { reasons, .. } = r.state() else {
            panic!("at {now}: {:?}", r.state());
        };
        assert!(
            reasons.contains(&(Method::StatusGet, Reason::CliNotFound)),
            "{reasons:?}"
        );
    }
}

#[test]
fn version_change_reprobes() {
    let env = Env::new("rd-reprobe", false);
    env.set("worktree.ps", PS_BAD);
    let mut r = env.reader();
    r.tick(0);
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    for t in [10, 20, 30, 40] {
        r.tick(t * S);
    }
    assert_eq!(env.calls("status.get"), 1);
    env.set("worktree.ps", PS_WAIT);
    env.fake.set_app_version("1.4.300");
    let t = r.tick(50 * S);
    assert!(t.changed.contains(Sections::STATUS));
    assert_eq!(env.calls("status.get"), 2, "every 5th T0");
    assert!(
        matches!(r.state(), OrcaState::Connected { app_version, .. } if &**app_version == "1.4.300"),
        "shape route cleared: {:?}",
        r.state()
    );
    assert_eq!(r.next_due(50 * S), 50 * S, "every tier due at once");
    r.tick(50 * S);
    assert_eq!(env.calls("repo.list"), 2);
    // Recent page plus the active page per pass (R6.3).
    assert_eq!(env.calls("orchestration.workerList"), 4);
    assert_eq!(r.snapshot().worktrees.path, Path::Socket);
}

#[test]
fn read_now_marks_all_due_at_most_every_2s() {
    let env = Env::new("rd-now", false);
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(r.next_due(S), 10 * S);
    r.read_now(S);
    assert_eq!(r.next_due(S), S);
    r.tick(S);
    assert_eq!(env.calls("repo.list"), 2);
    assert_eq!(env.calls("status.get"), 2);
    r.read_now(2 * S);
    assert_eq!(
        r.next_due(2 * S),
        3 * S,
        "rate-limited: deferred to the limit's end, not dropped (R6.8 as amended)"
    );
    r.read_now(3 * S);
    assert_eq!(r.next_due(3 * S), 3 * S);
}

#[test]
fn reader_ages_advance_while_snapshot_is_held() {
    let env = Env::new("rd-ages", false);
    let mut r = env.reader();
    r.tick(0);
    let ages = r.ages(4 * S);
    assert!(
        ages.iter()
            .all(|(_, p, a)| *p == Path::Socket && *a == Some(4 * S))
    );
    let mut all = Sections::EMPTY;
    for (bit, _, _) in ages {
        assert!(!all.contains(bit));
        all.insert(bit);
    }
    // The catalog's age is its `read_at` (C13: `ages` stays the 9 sections of the TS tuple).
    assert_eq!(all | Sections::CATALOG, Sections::ALL);
    // P5 holds the published snapshot: an unchanged T0 still refreshes its sections' age.
    let held = Arc::clone(r.snapshot());
    assert_eq!(r.tick(10 * S).changed, Sections::EMPTY);
    let ages = r.ages(10 * S);
    let age = |bit: Sections| ages.iter().find(|(b, _, _)| *b == bit).unwrap().2;
    assert_eq!(age(Sections::TERMINALS), Some(0));
    assert_eq!(age(Sections::INBOX), Some(0));
    assert_eq!(age(Sections::REPOS), Some(10 * S));
    // The snapshot's `read_at` is when its data was read.
    assert_eq!(held.terminals.read_at, Some(0));
    assert_eq!(r.snapshot().terminals.read_at, Some(0));
}

#[test]
fn orca_closed_while_all_cli_is_unavailable() {
    let env = Env::new("rd-close-cli", true);
    env.fake.stop();
    let mut r = env.reader();
    r.tick(0);
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    fs::remove_file(env.fake.user_data_dir().join("orca-runtime.json")).unwrap();
    let before = spawned_total(&env.cli);
    let mut now = 0;
    while now < 600 * S {
        now = r.next_due(now).max(now + 1);
        r.tick(now);
    }
    assert!(
        matches!(
            r.state(),
            OrcaState::Unavailable {
                reason: Reason::DiscoveryMissing,
                ..
            }
        ),
        "{:?}",
        r.state()
    );
    // At most the CLI slots due before the 60 s status socket retry.
    let at_close = spawned_total(&env.cli);
    assert!(at_close - before <= 1, "{before} -> {at_close}");
    let mut now2 = now;
    while now2 < now + 600 * S {
        now2 = r.next_due(now2).max(now2 + 1);
        r.tick(now2);
    }
    assert_eq!(
        spawned_total(&env.cli),
        at_close,
        "no spawns while Unavailable"
    );
}

#[test]
fn show_failures_while_all_cli_spawn_no_status() {
    let env = Env::new("rd-show-cli", false);
    let cli = fake_cli(env.scratch.path(), &[("worktree.ps", PS_NO_WAIT)]);
    env.fake.stop();
    let mut r = Reader::new(config(env.fake.user_data_dir(), &cli));
    r.tick(0);
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    assert!(
        r.snapshot()
            .agents
            .rows
            .iter()
            .all(|a| a.blocked_source.is_none())
    );
    let mut now = 0;
    while now < 300 * S {
        now = r.next_due(now).max(now + 1);
        r.tick(now);
    }
    assert_eq!(spawned(&cli, "status"), 1);
    assert!(
        r.last_error(Method::TerminalShow).is_some(),
        "show was retried"
    );
}

#[test]
fn worker_list_reads_every_page() {
    let env = Env::new("rd-pages", false);
    env.set(
        "w1",
        &format!(
            r#"{{"workers":[{{"dispatchId":"ctx_1","agentTerminalHandle":"{H1}"}}],"page":{{"hasMore":true,"nextCursor":"c-1"}}}}"#
        ),
    );
    env.set(
        "orchestration.workerList",
        r#"{"workers":[{"dispatchId":"ctx_2"}],"page":{"hasMore":false,"nextCursor":null}}"#,
    );
    // Recent page first (R6.3): ctx_1 again, settled, and ctx_9 failed outside the active list.
    env.set(
        "recent",
        &format!(
            r#"{{"workers":[{{"dispatchId":"ctx_1","agentTerminalHandle":"{H2}","dispatchStatus":"failed"}},{{"dispatchId":"ctx_9","dispatchStatus":"failed"}}],"page":{{"hasMore":true,"nextCursor":"r-1"}}}}"#
        ),
    );
    env.fake
        .script(Method::WorkerList, Script::Fixture("recent.json".into()));
    env.fake
        .script(Method::WorkerList, Script::Fixture("w1.json".into()));
    let mut r = env.reader();
    r.tick(0);
    let rows = &r.snapshot().workers.rows;
    let ids: Vec<_> = rows.iter().map(|w| w.dispatch_id.to_string()).collect();
    assert_eq!(ids, ["ctx_1", "ctx_2", "ctx_9"]);
    // Active rows win on a shared dispatch id.
    assert_eq!(rows[0].terminal_handle.as_deref(), Some(H1));
    assert_eq!(rows[0].dispatch_status, None);
    assert_eq!(rows[2].dispatch_status.as_deref(), Some("failed"));
    assert!(r.snapshot().workers.partial.is_none());
    let params: Vec<_> = env
        .fake
        .calls()
        .into_iter()
        .filter(|(m, _)| &**m == "orchestration.workerList")
        .map(|(_, p)| String::from_utf8(p.into()).unwrap())
        .collect();
    // One recent page only (its cursor is not followed), then every active page.
    assert_eq!(params.len(), 3);
    assert_eq!(params[0], r#"{"limit":100}"#);
    assert_eq!(params[1], r#"{"terminalState":"active"}"#);
    assert!(params[2].contains(r#""cursor":"c-1""#), "{params:?}");
}

#[test]
fn failed_recent_read_keeps_the_active_list() {
    let env = Env::new("rd-recent-err", false);
    env.set(
        "orchestration.workerList",
        r#"{"workers":[{"dispatchId":"ctx_2"}],"page":{"hasMore":false,"nextCursor":null}}"#,
    );
    env.fake.script(
        Method::WorkerList,
        Script::Error {
            code: "invalid_argument".into(),
            message: "x".into(),
        },
    );
    let mut r = env.reader();
    r.tick(0);
    let ids: Vec<_> = r
        .snapshot()
        .workers
        .rows
        .iter()
        .map(|w| w.dispatch_id.to_string())
        .collect();
    assert_eq!(ids, ["ctx_2"]);
    assert!(r.last_error(Method::WorkerList).is_none());
    assert!(
        matches!(r.state(), OrcaState::Connected { .. }),
        "{:?}",
        r.state()
    );
    // Skipped but counted, with its reason while it fails; a good read clears the reason.
    assert_eq!(r.stats().recent_failed, 1);
    assert_eq!(r.stats().recent_failing, Some(Reason::Remote));
    r.tick(60_000);
    assert_eq!(r.stats().recent_failed, 1);
    assert_eq!(r.stats().recent_failing, None);
}

#[test]
fn cli_child_gets_the_resolved_user_data_dir() {
    let env = Env::new("rd-udp", true);
    env.fake.stop();
    let mut r = env.reader();
    r.tick(0);
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    let log = fs::read_to_string(env.cli.with_file_name("fake-orca.log")).unwrap();
    let want = env.fake.user_data_dir().to_string_lossy().into_owned();
    assert!(!log.is_empty());
    for line in log.lines() {
        assert_eq!(line.split('\t').nth(2), Some(&*want), "{line}");
    }
}

#[test]
fn cli_remote_error_is_token_scrubbed() {
    let env = Env::new("rd-scrub", true);
    let token = pernix_orca::discovery::read(env.fake.user_data_dir())
        .unwrap()
        .token
        .expose()
        .to_vec();
    let token = String::from_utf8(token).unwrap();
    fs::write(
        env.cli.with_file_name("worktree.ps.cli.json"),
        format!(r#"{{"ok":false,"error":{{"code":"internal","message":"bad token {token}"}}}}"#),
    )
    .unwrap();
    env.fake.stop();
    let mut r = env.reader();
    r.tick(0);
    let e = r.last_error(Method::WorktreePs).expect("ps CLI error");
    let (shown, debug) = (e.to_string(), format!("{e:?}"));
    assert!(debug.contains("<redacted>"), "{debug}");
    assert!(
        !shown.contains(&token) && !debug.contains(&token),
        "{debug}"
    );
}

#[test]
fn expired_show_off_is_not_listed() {
    let env = Env::new("rd-off-expiry", false);
    env.set("worktree.ps", PS_NO_WAIT);
    env.fake.script(
        Method::TerminalShow,
        Script::Error {
            code: "internal".into(),
            message: "boom".into(),
        },
    );
    let mut r = env.reader();
    r.tick(0);
    let OrcaState::Degraded { off, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert_eq!(&**off, [(Method::TerminalShow, Reason::Remote)]);
    // Every agent terminal goes away: no show is due again.
    env.set("terminal.list", r#"{"terminals":[]}"#);
    env.set("worktree.ps", r#"{"worktrees":[]}"#);
    r.read_now(61 * S);
    let t = r.tick(61 * S);
    assert!(t.state_changed);
    assert!(
        matches!(r.state(), OrcaState::Connected { .. }),
        "{:?}",
        r.state()
    );
}

#[test]
fn invalid_handle_skips_show_without_switching_it_off() {
    let env = Env::new("rd-bad-handle", false);
    env.set(
        "terminal.list",
        &terminals(100).replace(H1, "term_remote-1"),
    );
    env.set("worktree.ps", PS_NO_WAIT);
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(env.calls("terminal.show"), 1, "the valid handle only");
    assert!(r.last_error(Method::TerminalShow).is_none());
    assert!(
        matches!(r.state(), OrcaState::Connected { .. }),
        "{:?}",
        r.state()
    );
    let a = &r.snapshot().agents.rows;
    assert_eq!((a[0].blocked, a[0].blocked_source), (None, None));
    assert_eq!(a[1].blocked_source, Some(BlockedSource::Show));
}

#[test]
fn full_run_list_reread_drops_deleted_runs() {
    let env = Env::new("rd-runs-full", false);
    env.set(
        "orchestration.runList",
        &format!(
            r#"{{"runs":[{{"id":"run_2","coordinator_handle":"{H1}"}},{{"id":"run_1","coordinator_handle":"{H2}"}}]}}"#
        ),
    );
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(r.snapshot().runs.rows.len(), 2);
    // run_2 deleted in Orca; a version change re-probes, which re-reads every run.
    env.set(
        "orchestration.runList",
        &format!(r#"{{"runs":[{{"id":"run_1","coordinator_handle":"{H2}"}}]}}"#),
    );
    env.fake.set_app_version("1.4.300");
    for t in [10, 20, 30, 40, 50] {
        r.tick(t * S);
    }
    r.tick(50 * S);
    let ids: Vec<_> = r
        .snapshot()
        .runs
        .rows
        .iter()
        .map(|r| r.id.to_string())
        .collect();
    assert_eq!(ids, ["run_1"]);
}

#[test]
fn worker_list_page_cap_marks_workers_partial() {
    let env = Env::new("rd-wcap", false);
    env.set(
        "orchestration.workerList",
        r#"{"workers":[{"dispatchId":"ctx_1"}],"page":{"hasMore":true,"nextCursor":"c-1"}}"#,
    );
    let mut r = env.reader();
    r.tick(0);
    // The recent page does not count toward the 20-page cap.
    assert_eq!(env.calls("orchestration.workerList"), 21);
    assert_eq!(r.snapshot().workers.partial.map(|p| p.shown), Some(20));
    // R8.4: the state lists the partial section.
    let OrcaState::Degraded { partial, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert_eq!(partial.len(), 1);
    assert_eq!(partial[0].0, Method::WorkerList);
    // The cap stops cutting: the partial clears and the state moves back.
    env.set(
        "orchestration.workerList",
        r#"{"workers":[{"dispatchId":"ctx_1"}],"page":{"hasMore":false}}"#,
    );
    r.read_now(2 * S);
    let t = r.tick(2 * S);
    assert!(t.state_changed);
    assert!(
        matches!(r.state(), OrcaState::Connected { .. }),
        "{:?}",
        r.state()
    );
}

fn run_ids(r: &Reader) -> Vec<String> {
    r.snapshot()
        .runs
        .rows
        .iter()
        .map(|r| r.id.to_string())
        .collect()
}

#[test]
fn capped_full_run_list_reread_merges() {
    let env = Env::new("rd-runs-cap", false);
    env.set(
        "orchestration.runList",
        &format!(
            r#"{{"runs":[{{"id":"run_2","coordinator_handle":"{H1}"}},{{"id":"run_1","coordinator_handle":"{H2}"}}]}}"#
        ),
    );
    let mut r = env.reader();
    r.tick(0);
    // More than 20 pages: every page has a next cursor.
    env.set(
        "orchestration.runList",
        &format!(r#"{{"runs":[{{"id":"run_3","coordinator_handle":"{H1}"}}],"nextCursor":"c-1"}}"#),
    );
    env.fake.set_app_version("1.4.300");
    for t in [10, 20, 30, 40, 50] {
        r.tick(t * S);
    }
    let before = env.calls("orchestration.runList");
    r.tick(50 * S);
    assert_eq!(
        env.calls("orchestration.runList") - before,
        20,
        "full re-read hit the cap"
    );
    assert_eq!(run_ids(&r), ["run_3", "run_2", "run_1"]);
}

#[test]
fn runtime_change_mid_incremental_run_list_finishes_a_full_read() {
    let env = Env::new("rd-runs-rt", false);
    env.set(
        "orchestration.runList",
        &format!(
            r#"{{"runs":[{{"id":"run_2","coordinator_handle":"{H1}"}},{{"id":"run_1","coordinator_handle":"{H2}"}}]}}"#
        ),
    );
    let mut r = env.reader();
    r.tick(0);
    // Orca restarted between the T0 reads and runList: page 1 reports the new runtime.
    env.set(
        "runs-p1",
        &format!(r#"{{"runs":[{{"id":"run_3","coordinator_handle":"{H1}"}}],"nextCursor":"c-1"}}"#),
    );
    env.set(
        "runs-p2",
        &format!(r#"{{"runs":[{{"id":"run_1","coordinator_handle":"{H2}"}}]}}"#),
    );
    for s in [
        Script::Runtime("rt-new".into()),
        Script::Fixture("runs-p1.json".into()),
        Script::Fixture("runs-p2.json".into()),
    ] {
        env.fake.script(Method::RunList, s);
    }
    r.read_now(2 * S);
    r.tick(2 * S);
    // Read to the end (run_2 deleted in Orca), not replaced by page 1 alone.
    assert_eq!(run_ids(&r), ["run_3", "run_1"]);
}

#[test]
fn wait_kind_maps_each_d4_row_and_unknown_codes() {
    let k = wait_kind;
    assert_eq!(
        k(None, Some("agent-trust-workspace"), false),
        WaitKind::Trust
    );
    assert_eq!(
        k(None, Some("codex-trust-workspace"), false),
        WaitKind::Trust
    );
    assert_eq!(
        k(None, Some("agent-approval-prompt"), false),
        WaitKind::Permission
    );
    assert_eq!(
        k(None, Some("agent-interactive-prompt"), false),
        WaitKind::Permission
    );
    assert_eq!(
        k(None, Some("codex-interactive-prompt"), false),
        WaitKind::Permission
    );
    assert_eq!(k(Some("hook"), None, false), WaitKind::Permission);
    assert_eq!(k(Some("title"), None, false), WaitKind::Permission);
    assert_eq!(k(Some("prompt-text"), None, true), WaitKind::Permission);
    assert_eq!(
        k(None, Some("agent-sign-in-prompt"), false),
        WaitKind::SignIn
    );
    assert_eq!(k(None, Some("agent-future-prompt"), false), WaitKind::Other);
    assert_eq!(k(None, None, false), WaitKind::Other);
}
