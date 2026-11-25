//! Latency budgets of the design Performance table (K18, R16) over a 300-item store.
//! Release ceilings when built without debug assertions, 10x in debug. Release figures:
//! `cargo test --release -p pernix-daemon --test perf -- --nocapture`.

mod support;

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pernix_engine::core::RepoState;
use pernix_engine::events::EventLog;
use pernix_engine::model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_engine::model::wire::{BoardQuery, UiState};
use pernix_engine::model::{
    Actor, AgentActor, Channel, Command, CommandKind, CreateItem, ItemId, ItemType, Millis, Status,
};
use pernix_engine::pernix_orca::{CliEnv, Timeouts};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_store::{DefaultPolicy, Repo, RepoOpts};
use serde_json::{Value, json};
use support::world::{actor, mv};
use support::{Scratch, SeqEntropy, TestClock};

const REPO: &str = "r1";
const ITEMS: usize = 300;
const EDITS: usize = 200;

fn ceiling(release: Duration) -> Duration {
    if cfg!(debug_assertions) {
        release * 10
    } else {
        release
    }
}

fn check(row: &str, took: Duration, release: Duration) {
    let max = ceiling(release);
    eprintln!("{row}: {took:?} (ceiling {max:?})");
    assert!(took <= max, "{row}: {took:?} over {max:?}");
}

/// Mean of `n` runs of `f`.
fn mean(n: u32, mut f: impl FnMut()) -> Duration {
    let t = Instant::now();
    for _ in 0..n {
        f();
    }
    t.elapsed() / n
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    // Warm markdown cache: every text is a hit (an `Arc` clone).
    let html: Arc<str> = Arc::from("<p>x</p>");
    move |_, _| Arc::clone(&html)
}

fn config(s: &Scratch, clock: &Arc<TestClock>) -> Config {
    let data = s.root.join("data");
    fs::create_dir_all(&data).expect("data dir");
    Config {
        data: DataDir(data),
        cap: 2,
        git: s.git_env(),
        orca: pernix_orca::Config {
            user_data_dir: Some(s.root.join("no-orca")),
            orca_cli: None,
            cli_env: CliEnv(Box::new([])),
            timeouts: Timeouts::default(),
        },
        orca_install_dir: None,
        clock: Arc::clone(clock) as Arc<dyn Clock>,
        entropy: Arc::new(SeqEntropy::new(0x5eed)) as Arc<dyn Entropy>,
    }
}

fn edit(core: &mut Core, id: ItemId, k: usize, out: &mut Vec<u8>) {
    let cmd = Command {
        key: parse_idem_key(&format!("t{k}")).expect("key"),
        kind: CommandKind::EditTitle {
            title: format!("Title {k}").into(),
        },
    };
    core.command(id, cmd, &Actor::Human, Channel::Ui, &mut render(), out)
        .expect("edit title");
}

/// Runs `steps` on `id` in order; `true` = by agent `a1`, else Human. Keys `{tag}{n}`.
fn run(core: &mut Core, id: ItemId, tag: &str, steps: Vec<(bool, Value)>) {
    let agent = Actor::Agent(serde_json::from_value(actor("a1")).expect("agent actor"));
    for (n, (by_agent, kind)) in steps.into_iter().enumerate() {
        let (who, ch) = if by_agent {
            (&agent, Channel::CliTerminal)
        } else {
            (&Actor::Human, Channel::Ui)
        };
        let cmd = Command {
            key: parse_idem_key(&format!("{tag}{n}")).expect("key"),
            kind: serde_json::from_value(kind).expect("command kind"),
        };
        core.command(id, cmd, who, ch, &mut render(), &mut Vec::new())
            .unwrap_or_else(|e| panic!("{tag} step {n}: {e:?}"));
    }
}

fn start(n: char) -> Value {
    json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": format!("ctx_00000000000{n}"), "task": format!("task_00000000000{n}"),
        "worktree": format!("/wt/{n}"), "actor": actor("a1")}}})
}

/// Takes `id` to PR #7 (the `pr_data.rs` command chain).
fn to_pr(core: &mut Core, id: ItemId) {
    let mut pr = mv("pr");
    pr["pr"] = 7.into();
    let steps = vec![
        (
            false,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5"}),
        ),
        (
            false,
            json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        ),
        (false, mv("planned")),
        (false, start('a')),
        (
            true,
            json!({"kind": "record-branch", "branch": "feat/perf"}),
        ),
        (true, json!({"kind": "record-push", "sha": "04".repeat(20)})),
        (true, pr),
    ];
    run(core, id, "p", steps);
}

/// Takes `id` to Done, which seals it (the `seal.rs` command chain).
fn to_done(core: &mut Core, id: ItemId) {
    let steps = vec![
        (
            false,
            json!({"kind": "set-skips", "skips": ["code-review", "qa", "pr"], "reason": "r"}),
        ),
        (
            false,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5"}),
        ),
        (false, mv("planned")),
        (false, start('b')),
        (
            false,
            json!({"kind": "end-assignment", "reason": "done", "cause": null}),
        ),
        (
            false,
            json!({"kind": "record-cleanup", "fates": ["removed"]}),
        ),
        (false, mv("done")),
    ];
    run(core, id, "s", steps);
}

#[test]
fn budgets_over_300_items() {
    let s = Scratch::new("perf");
    let bare = s.bare("remote.git");
    let main = s.clone(&bare, "main");
    s.ok(&main, &["config", "--local", "pernix.user", "alice"]);
    let clock = Arc::new(TestClock::new());
    let roots = [Root {
        orca_id: REPO.into(),
        path: main,
        folder: false,
        remote: Some("github.com/o/r".into()),
    }];
    let mut core = Core::open(config(&s, &clock), &roots, 7);
    if core.slots()[0].state == RepoState::NeedsLogin {
        core.bind_login(REPO, "alice", None).expect("bind login");
    }

    // 300 items, 1-1.2 KB descriptions; the first gets 200 more history events.
    let mut out = Vec::new();
    let mut ids = Vec::with_capacity(ITEMS);
    for i in 0..ITEMS {
        let c = CreateItem {
            ty: ItemType::OneOff,
            status: Status::Draft,
            title: format!("Item {i}: board fixture").into(),
            description: "lorem ipsum dolor sit amet ".repeat(40 + i % 5).into(),
            project: parse_project_key("proj").expect("project"),
            repo: parse_repo_key(REPO).expect("repo"),
            agent: None,
            model: None,
            effort: None,
            auto_approve: None,
            auto_merge: false,
            relates_to: Box::new([]),
            quote: None,
            deps: None,
            skips: None,
            skips_reason: None,
        };
        let key = parse_idem_key(&format!("c{i}")).expect("key");
        let id = core
            .create(c, key, &Actor::Human, Channel::Ui, &mut render(), &mut out)
            .expect("create");
        ids.push(id);
        clock.advance(1);
    }
    let long = ids[0];
    let t = Instant::now();
    for k in 0..EDITS {
        edit(&mut core, long, k, &mut out);
        clock.advance(1);
    }
    check(
        "command (edit title, apply + save, mean of 200)",
        t.elapsed() / u32::try_from(EDITS).expect("edits"),
        Duration::from_millis(50),
    );
    to_pr(&mut core, long);

    let q = BoardQuery::default();
    let mut body = Vec::new();
    core.board(&q, &Actor::Human, &mut body).expect("board");
    let took = mean(20, || {
        core.board(&q, &Actor::Human, &mut body).expect("board")
    });
    eprintln!("board body: {} B", body.len());
    assert!(body.len() <= 400_000, "board body {} B", body.len());
    check(
        "board read, 300 items, Human viewer with moves",
        took,
        Duration::from_millis(4),
    );

    core.search(&q, "Fixture", &mut body).expect("search");
    let took = mean(20, || {
        core.search(&q, "Fixture", &mut body).expect("search")
    });
    check("search, 300 items", took, Duration::from_millis(1));

    // Agent viewer: sliced read; each step is one core-lock hold in the route (K18, RK2).
    let viewer = Actor::Agent(AgentActor {
        handle: parse_handle("term_00000000-0000-4000-8000-0000000000a1").expect("handle"),
        agent: parse_agent_name("claude").expect("agent"),
        model: parse_model_name("opus-5").expect("model"),
        foreman: false,
    });
    let t = Instant::now();
    let held = Instant::now();
    let mut read = core.board_begin(&q, &viewer);
    let mut max = held.elapsed();
    check("agent board_begin hold", max, Duration::from_millis(5));
    let mut slices = 0;
    loop {
        let held = Instant::now();
        let more = core.board_load(&mut read, pernix_engine::watch::SLICE);
        let took = held.elapsed();
        max = max.max(took);
        assert!(
            took <= ceiling(Duration::from_millis(5)),
            "board_load slice {slices}: {took:?}"
        );
        slices += 1;
        read.compute();
        if !more {
            break;
        }
    }
    let agent_body = read.finish();
    check(
        &format!("agent board read, 300 items ({slices} slices, max hold {max:?})"),
        t.elapsed(),
        Duration::from_millis(400),
    );
    let v: serde_json::Value = serde_json::from_slice(&agent_body).expect("agent board json");
    let entries = v["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), ITEMS);
    assert!(entries.iter().all(|e| e["moves"].is_array()));

    let mut hit = render();
    core.item(long, &Actor::Human, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    assert_eq!(v["prUrl"], "https://github.com/o/r/pull/7", "{v}");
    assert!(v["locks"].as_array().is_some_and(|l| !l.is_empty()), "{v}");
    let took = mean(20, || {
        core.item(long, &Actor::Human, &mut hit, &mut body)
            .expect("item");
    });
    check(
        &format!(
            "item read with locks + prUrl, {} events",
            v["history"].as_array().map_or(0, Vec::len)
        ),
        took,
        Duration::from_millis(5),
    );

    // Warm pass: a restart over the same data (repo open, index scan, DE3 pass).
    core.commit_due(clock.now(), true);
    drop(core);
    let t = Instant::now();
    let mut core = Core::open(config(&s, &clock), &roots, 8);
    let took = t.elapsed();
    let mut board = Vec::new();
    core.board(&q, &Actor::Human, &mut board).expect("board");
    let entries =
        serde_json::from_slice::<serde_json::Value>(&board).expect("board json")["entries"]
            .as_array()
            .map_or(0, Vec::len);
    assert_eq!(entries, ITEMS, "every item warmed");
    check(
        "warm pass, 300 items (Core::open incl. repo open and scan)",
        took,
        Duration::from_millis(300),
    );

    // Event append over the 200-event item, loaded by the store's own `Repo` once `Core` is gone.
    core.commit_due(clock.now(), true);
    drop(core);
    let o = RepoOpts {
        path: &roots[0].path,
        login: None,
        own_logins: &[],
        policy: &DefaultPolicy,
        git: s.git_env(),
        crash_at: None,
    };
    let item = Repo::open(&o, Millis(0))
        .expect("open repo")
        .0
        .load(long)
        .expect("load");
    let mut log = EventLog::new(1);
    let last = item.history.len() - 1;
    log.append(&item, last);
    let took = mean(1000, || {
        log.append(&item, last);
    });
    check(
        &format!(
            "event append ({} events item, mean of 1000)",
            item.history.len()
        ),
        took,
        Duration::from_micros(20),
    );

    // `/healthz` handler: lock + clone of the pre-encoded body.
    let health = Mutex::new(pernix_api::routes::health(1, UiState::Ok));
    let took = mean(1000, || drop(health.lock().expect("health").clone()));
    check("/healthz (mean of 1000)", took, Duration::from_micros(50));

    tampered_rows(&s, &clock, &roots, ids[1]);
}

/// Seals `id`, commits 10 changed paths in its dir by hand (item.md changed + 9 added files of
/// 40 KiB), then: tampered item read, show changes, restore (design Budgets).
fn tampered_rows(s: &Scratch, clock: &Arc<TestClock>, roots: &[Root], id: ItemId) {
    let mut core = Core::open(config(s, clock), roots, 9);
    to_done(&mut core, id);
    clock.advance(1);
    core.commit_due(clock.now(), true);
    let dir = core.item_path(id).expect("item path");
    drop(core);

    let mut md = fs::read(dir.join("item.md")).expect("item.md");
    md.extend_from_slice(b"\nhand edit\n");
    fs::write(dir.join("item.md"), md).expect("write item.md");
    let line = format!("{}\n", "x".repeat(63));
    for n in 0..9 {
        fs::write(dir.join(format!("extra-{n}.txt")), line.repeat(640)).expect("write extra");
    }
    s.ok(&dir, &["add", "-A", "."]);
    let who = [
        "-c",
        "user.name=Scratch",
        "-c",
        "user.email=scratch@example.invalid",
    ];
    s.ok(
        &dir,
        &[&who[..], &["commit", "-q", "-m", "hand edit"]].concat(),
    );

    let mut core = Core::open(config(s, clock), roots, 10);
    core.verify_seals();
    let mut body = Vec::new();
    let mut hit = render();
    core.item(id, &Actor::Human, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    assert_eq!(v["seal"], "mismatch", "{v}");
    assert_eq!(v["tampered"].as_array().map_or(0, Vec::len), 10, "{v}");
    let took = mean(5, || {
        core.item(id, &Actor::Human, &mut hit, &mut body)
            .expect("item");
    });
    check(
        "item read, tampered (10 paths)",
        took,
        Duration::from_millis(40),
    );

    let t = Instant::now();
    let changes = core.seal_changes(id).expect("seal changes");
    body.clear();
    serde_json::to_writer(&mut body, &changes).expect("changes json");
    let took = t.elapsed();
    assert_eq!(changes.paths.len(), 10);
    eprintln!("show changes body: {} B", body.len());
    assert!(
        body.len() <= 512 << 10,
        "show changes body {} B",
        body.len()
    );
    check("show changes, 10 paths", took, Duration::from_millis(100));

    let t = Instant::now();
    let restored = core.restore(id).expect("restore");
    let took = t.elapsed();
    check("restore, 10 paths", took, Duration::from_millis(500));
    drop(restored);
    core.item(id, &Actor::Human, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    assert_eq!(v["seal"], "match", "{v}");
}
