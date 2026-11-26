//! CLI fallback on the recorded 1.4.259 socket and CLI fixtures (design "Integration Testing"
//! `cli.rs` row, "CLI fallback cost (R5.10)" floors; R5.3-R5.8, DD8).

mod support;

use std::fs;
use std::path::{Path as FsPath, PathBuf};
use std::time::Duration;

use pernix_orca::fake::FakeRuntime;
use pernix_orca::{CliEnv, Config, Method, OrcaState, Path, Reader, Reason, Sections, Timeouts};
use serde_json::Value;

const S: u64 = 1_000;

fn recorded(name: &str) -> PathBuf {
    support::fixtures_dir().join("1.4.259").join(name)
}

/// Fake runtime on a scratch copy of the 1.4.259 socket fixtures, plus the fake CLI.
struct Env {
    scratch: support::Scratch,
    fake: FakeRuntime,
    cli: PathBuf,
}

/// Socket method names of the CLI-capable concise variants (`manifest.json` `cli` keys).
const CONCISE: [&str; 3] = [
    "orchestration.inbox",
    "orchestration.workerList",
    "orchestration.runList",
];

impl Env {
    /// `extra` cfg lines go last: the fake CLI takes the last matching rule.
    fn new(tag: &str, extra: &[String]) -> Env {
        let scratch = support::Scratch::new(tag);
        let dir = scratch.path().join("f");
        fs::create_dir_all(&dir).unwrap();
        for e in fs::read_dir(recorded("")).unwrap() {
            let p = e.unwrap().path();
            if p.is_file() {
                fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
            }
        }
        let fake = FakeRuntime::start(&dir);
        let mut cfg = cli_rules();
        // The recorded `run-list` first page names a next cursor: serve the rest as an end page.
        let mut end: Value = json(&recorded("cli/orchestration.runList.json"));
        end["result"]["nextCursor"] = Value::Null;
        let end_path = scratch.path().join("runs-end.json");
        fs::write(&end_path, end.to_string()).unwrap();
        cfg.push(format!(
            "orchestration run-list --limit 100 --json --full --cursor=cursor-1\t{}\t0",
            end_path.display()
        ));
        cfg.extend_from_slice(extra);
        let cfg: Vec<&str> = cfg.iter().map(String::as_str).collect();
        let cli = support::fake_cli(scratch.path(), &cfg);
        Env { scratch, fake, cli }
    }

    fn set(&self, name: &str, body: &str) {
        fs::write(
            self.scratch.path().join("f").join(format!("{name}.json")),
            body,
        )
        .unwrap();
    }

    fn reader(&self) -> Reader {
        reader(self.fake.user_data_dir(), &self.cli)
    }

    /// Fake CLI runs whose argv starts with `prefix`.
    fn spawned(&self, prefix: &str) -> usize {
        fs::read_to_string(self.cli.with_file_name("fake-orca.log"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with(prefix))
            .count()
    }

    fn log(&self) -> Vec<String> {
        fs::read_to_string(self.cli.with_file_name("fake-orca.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\t').next().unwrap().to_owned())
            .collect()
    }
}

fn reader(user_data: &FsPath, cli: &FsPath) -> Reader {
    Reader::new(Config {
        user_data_dir: Some(user_data.to_owned()),
        orca_cli: Some(cli.to_owned()),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: Duration::from_secs(1),
            worker_list: Duration::from_secs(1),
            cli: Duration::from_secs(5),
        },
    })
}

fn json(path: &FsPath) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// `argv<TAB>fixture<TAB>0` for every recorded CLI argv (`manifest.json` `cli`).
fn cli_rules() -> Vec<String> {
    let manifest = json(&recorded("manifest.json"));
    manifest["cli"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, argv)| {
            let argv = argv.as_str().unwrap().strip_prefix("orca ").unwrap();
            let file = recorded(&format!("cli/{name}.json"));
            format!("{argv}\t{}\t0", file.display())
        })
        .collect()
}

/// Ticks driven by `next_due` until `until` (inclusive).
fn run_until(r: &mut Reader, mut now: u64, until: u64) -> u64 {
    while now < until {
        now = r.next_due(now).max(now + 1).min(until);
        r.tick(now);
    }
    now
}

#[test]
fn shape_drift_routes_to_the_cli_and_is_degraded() {
    let env = Env::new("cr-shape", &[]);
    env.set("worktree.ps", r#"{"worktrees":{}}"#);
    let mut r = env.reader();
    r.tick(0);
    let OrcaState::Degraded { cli, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert_eq!(&cli[..], [(Method::WorktreePs, Reason::Shape, 300)]);
    r.read_now(5 * S);
    let t = r.tick(5 * S);
    assert!(t.changed.contains(Sections::WORKTREES | Sections::AGENTS));
    let s = r.snapshot();
    assert_eq!(s.worktrees.path, Path::Cli);
    // Same typed section over the CLI (R5.4).
    let v = json(&recorded("cli/worktree.ps.json"));
    assert_eq!(
        s.worktrees.rows.len(),
        v["result"]["worktrees"].as_array().unwrap().len()
    );
    assert_eq!(env.spawned("worktree ps"), 1);
    assert_eq!(env.log().len(), 1, "only the routed method spawns");
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
}

/// Every concise-capable method shape-drifted on the socket, then routed to the CLI.
fn concise_env(tag: &str, extra: &[String]) -> (Env, Reader) {
    let env = Env::new(tag, extra);
    for name in CONCISE {
        env.set(name, "[]");
    }
    let mut r = env.reader();
    r.tick(0);
    let OrcaState::Degraded { cli, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert_eq!(cli.len(), 3, "{cli:?}");
    (env, r)
}

#[test]
fn full_cli_output_is_degraded() {
    let (env, mut r) = concise_env("cr-full", &[]);
    // T0 (inbox) within seconds; T2 and T2r again at 60 s.
    run_until(&mut r, 0, 61 * S);
    assert!(
        matches!(r.state(), OrcaState::Degraded { .. }),
        "{:?}",
        r.state()
    );
    for name in [
        "orchestration inbox --limit 10 --json --full",
        "orchestration worker-list --terminal-state active --json --full",
        "orchestration run-list --limit 100 --json --full",
    ] {
        assert_eq!(env.spawned(name), 1, "{name}");
    }
    let s = r.snapshot();
    assert_eq!((s.inbox.path, s.workers.path), (Path::Cli, Path::Cli));
}

#[test]
fn concise_cli_output_is_unsupported() {
    // The CLI ignores `--full` and prints the concise view (scenario 4).
    let extra: Vec<String> = cli_rules()
        .into_iter()
        .filter(|l| l.contains(".concise.json"))
        .map(|l| {
            let (argv, rest) = l.split_once('\t').unwrap();
            format!("{argv} --full\t{rest}")
        })
        .collect();
    assert_eq!(extra.len(), 3);
    let (_env, mut r) = concise_env("cr-concise", &extra);
    run_until(&mut r, 0, 61 * S);
    let OrcaState::Unsupported { reasons, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    for m in [Method::Inbox, Method::WorkerList, Method::RunList] {
        assert!(reasons.contains(&(m, Reason::Shape)), "{m}: {reasons:?}");
    }
}

#[test]
fn rejected_full_reruns_without_it_until_reprobe() {
    // Pre-1.4.257 CLI: `--full` rejected, the concise argv answers the full shape.
    let full_as_concise: Vec<String> = CONCISE
        .iter()
        .map(|name| {
            let argv = json(&recorded("manifest.json"))["cli"][format!("{name}.concise")]
                .as_str()
                .unwrap()
                .strip_prefix("orca ")
                .unwrap()
                .to_owned();
            format!(
                "{argv}\t{}\t0",
                recorded(&format!("cli/{name}.json")).display()
            )
        })
        .collect();
    let inbox = "orchestration inbox --limit 10 --json";
    let mut extra = full_as_concise;
    extra.push(format!(
        "{inbox} --full\t{}\t1",
        support::fixtures_dir()
            .join("drift/cli-rejects-full.txt")
            .display()
    ));
    let env = Env::new("cr-reject", &extra);
    env.set("orchestration.inbox", "[]");
    let mut r = env.reader();
    r.tick(0);
    run_until(&mut r, 0, 10 * S);
    assert_eq!(env.log(), [format!("{inbox} --full"), inbox.to_owned()]);
    assert_eq!(r.snapshot().inbox.path, Path::Cli);
    assert!(
        matches!(r.state(), OrcaState::Degraded { .. }),
        "{:?}",
        r.state()
    );
    // Next floor slot (600 s after the first CLI read): `--full` omitted, one spawn.
    run_until(&mut r, 10 * S, 700 * S);
    assert_eq!(env.spawned(&format!("{inbox} --full")), 1);
    assert_eq!(env.spawned(inbox), 3);
}

#[test]
fn socket_down_cli_reachable_is_all_cli_at_the_floors() {
    let env = Env::new("cr-down", &[]);
    env.fake.stop();
    let mut r = env.reader();
    r.tick(0);
    let OrcaState::Degraded { cli, off, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    let routed: Vec<_> = cli.iter().map(|(m, _, _)| *m).collect();
    let capable: Vec<_> = Method::ALL
        .into_iter()
        .filter(|m| m.cli_args().is_some())
        .collect();
    assert_eq!(routed, capable);
    assert_eq!(
        off.iter().map(|(m, _)| *m).collect::<Vec<_>>(),
        [Method::TerminalShow, Method::ModelCatalog]
    );
    let hour = 3600 * S;
    let end = run_until(&mut r, 0, hour);
    assert_eq!(end, hour);
    // First read at 0, then one per floor (300 / 600 / 1800 s), never shortened.
    for (prefix, floor) in [
        ("terminal list", 300),
        ("worktree ps", 300),
        ("orchestration worker-list", 300),
        ("orchestration inbox", 600),
        ("orchestration run-list", 600),
        ("repo list", 1800),
        ("project list", 1800),
        ("agent installed", 1800),
    ] {
        assert_eq!(env.spawned(prefix), 3600 / floor + 1, "{prefix}");
    }
    // `status`: the socket-down probe at 0, then the 1800 s floor.
    assert_eq!(env.spawned("status"), 3);
    let total = env.log().len() as u64;
    assert_eq!(r.stats().cli_spawns, total);
    // Fully CLI-routed budget: <= 0.94 spawns/min sustained (first reads at 0 excluded).
    let sustained = total - 9;
    assert!(sustained * 100 <= 94 * 60, "{sustained} spawns in 60 min");
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    let s = r.snapshot();
    assert_eq!((s.terminals.path, s.runs.path), (Path::Cli, Path::Cli));
    assert!(!s.runs.rows.is_empty());
}

#[test]
fn socket_retry_mid_cli_cursor_keeps_the_cursor_until_the_socket_answers() {
    // CLI `worker-list` pages: base -> w-1 -> w-2 (more after each).
    let workers = "orchestration worker-list --terminal-state active --json --full";
    let scratch = support::Scratch::new("cr-retry-pages");
    let mut extra = Vec::new();
    for (argv, next) in [
        (workers.to_owned(), "w-1"),
        (format!("{workers} --cursor=w-1"), "w-2"),
    ] {
        let mut v = json(&recorded("cli/orchestration.workerList.json"));
        v["result"]["page"]["hasMore"] = Value::Bool(true);
        v["result"]["page"]["nextCursor"] = Value::from(next);
        let p = scratch.path().join(format!("{next}.json"));
        fs::write(&p, v.to_string()).unwrap();
        extra.push(format!("{argv}\t{}\t0", p.display()));
    }
    let env = Env::new("cr-retry", &extra);
    env.fake.stop();
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(env.spawned(workers), 1);
    // Socket retries at 60 s steps fail; the 300 s CLI slot continues from the saved cursor.
    run_until(&mut r, 0, 300 * S);
    assert_eq!(env.spawned(&format!("{workers} --cursor=w-1")), 1);
    // Socket back: the next retry reads from page 1 on the socket and drops the CLI cursor.
    env.fake.resume();
    run_until(&mut r, 300 * S, 361 * S);
    assert_eq!(r.snapshot().workers.path, Path::Socket);
    assert!(
        env.fake
            .calls()
            .iter()
            .any(|(m, _)| &**m == "orchestration.workerList")
    );
    assert_eq!(env.spawned(&format!("{workers} --cursor=w-2")), 0);
    assert!(
        !r.state().to_string().contains("workerList"),
        "{}",
        r.state()
    );
}

#[test]
fn discovery_missing_spawns_nothing() {
    let env = Env::new("cr-missing", &[]);
    let empty = env.scratch.path().join("no-user-data");
    fs::create_dir_all(&empty).unwrap();
    let mut r = reader(&empty, &env.cli);
    run_until(&mut r, 0, 600 * S);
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
    assert_eq!(env.log().len(), 0);
    assert_eq!(r.stats().cli_spawns, 0);
}

#[test]
fn stale_discovery_file_probes_the_cli_once_per_backoff_step() {
    // Orca crashed: the discovery file stays, the socket is gone, the CLI says not reachable.
    let mut down = json(&recorded("cli/status.json"));
    down["result"]["runtime"]["reachable"] = Value::Bool(false);
    let scratch = support::Scratch::new("cr-stale-status");
    let status = scratch.path().join("status-down.json");
    fs::write(&status, down.to_string()).unwrap();
    let env = Env::new(
        "cr-stale",
        &[format!("status --json\t{}\t0", status.display())],
    );
    env.fake.stop();
    let mut r = env.reader();
    let mut now = 0;
    let mut probes = vec![now];
    r.tick(now);
    // Backoff 2, 5, 10, 20, 60, 120, 120 s.
    for step in [2, 5, 10, 20, 60, 120, 120] {
        let due = r.next_due(now);
        assert_eq!(due - now, step * S, "after {now}");
        now = due;
        r.tick(now);
        probes.push(now);
    }
    assert!(
        matches!(r.state(), OrcaState::Unavailable { since: 0, .. }),
        "{:?}",
        r.state()
    );
    assert_eq!(env.log(), vec!["status --json"; probes.len()]);
}

#[test]
fn healthy_session_spawns_nothing() {
    let env = Env::new("cr-healthy", &[]);
    let mut r = env.reader();
    let mut now = 0;
    for i in 0..100 {
        if i % 10 == 0 {
            r.read_now(now);
        }
        r.tick(now);
        now = r.next_due(now).max(now + 1);
    }
    assert!(now > 300 * S, "covers T2/T2b cadences");
    // Recorded with an omitted SSH host: Degraded by the partial list only, never CLI-routed.
    let OrcaState::Degraded { cli, off, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert!(cli.is_empty() && off.is_empty());
    assert_eq!(env.log().len(), 0, "R5.8");
    assert_eq!(r.stats().cli_spawns, 0);
}
