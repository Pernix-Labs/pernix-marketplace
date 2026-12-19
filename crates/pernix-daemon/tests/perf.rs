//! Latency budgets of the design Performance table (K18, R16) over a 300-item store.
//! Release ceilings when built without debug assertions, 10x in debug. Release figures:
//! `cargo test --release -p pernix-daemon --test perf -- --nocapture`.

mod support;

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pernix_api::markdown::{self, Mode};
use pernix_engine::core::RepoState;
use pernix_engine::events::EventLog;
use pernix_engine::model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_engine::model::wire::{BoardQuery, UiState};
use pernix_engine::model::{
    Actor, AgentActor, Channel, Command, CommandKind, CreateItem, ItemId, ItemType, Millis, Status,
    ThreadId,
};
use pernix_engine::pernix_orca::{CliEnv, Timeouts};
use pernix_engine::reads::Reads;
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_store::testing::{ms, report, reporting};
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
    report(row, ms(took), ms(max), "ms");
    assert!(took <= max || reporting(), "{row}: {took:?} over {max:?}");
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
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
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
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (false, json!({"kind": "declare-qa", "needs": false})),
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

/// Takes `id` to Done as a Spike, which seals it (the `seal.rs` command chain).
fn to_done(core: &mut Core, id: ItemId) {
    let md = pernix_engine::model::MediaType::Markdown;
    let s = core.stage(id, b"found\n", &md).expect("stage");
    let report = json!({"name": "spike.md", "media": md, "size": s.size, "hash": s.hash,
        "lines": s.lines});
    let steps = vec![
        (false, json!({"kind": "edit-type", "type": "spike"})),
        (
            false,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (false, mv("planned")),
        (false, start('b')),
        (
            true,
            json!({"kind": "record-spike-report", "report": report}),
        ),
        (false, json!({"kind": "accept-spike", "noFollowUp": "r"})),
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
#[ignore = "perf: timing budget, run in release by .github/workflows/perf.yml and cargo xtask perf"]
fn budgets_over_300_items() {
    let s = Scratch::new("perf");
    let bare = s.bare("remote.git");
    let main = s.clone(&bare, "main");
    s.ok(&main, &["config", "--local", "pernix.user", "alice"]);
    let clock = Arc::new(TestClock::new());
    let roots = [Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: main,
        folder: false,
        remote: Some("github.com/o/r".into()),
    }];
    let cfg = config(&s, &clock);
    seed_marks(&cfg.data, 999);
    let mut core = Core::open(cfg, &roots, 7);
    if core.slots()[0].state == RepoState::NeedsLogin {
        core.bind_login(REPO, "alice", None).expect("bind login");
    }
    // First fetch inline, as `pernix-net` would (fetch-off-core-lock).
    let now = core.cfg().clock.now();
    for (job, key) in core.first_jobs() {
        core.fold_first(&key, job.run(), now);
    }

    // 300 items, 1-1.2 KB descriptions; the first gets 200 more history events.
    let mut out = Vec::new();
    let mut ids = Vec::with_capacity(ITEMS);
    for i in 0..ITEMS {
        let c = CreateItem {
            priority: None,
            size: None,
            category: None,
            ty: ItemType::Task,
            status: Status::Draft,
            title: format!("Item {i}: board fixture").into(),
            description: "lorem ipsum dolor sit amet ".repeat(40 + i % 5).into(),
            project: parse_project_key("proj").expect("project"),
            repo: parse_repo_key(REPO).expect("repo"),
            agent: None,
            model: None,
            effort: None,
            auto_approve: None,
            auto_merge: None,
            relates_to: Box::new([]),
            quote: None,
            deps: None,
            skips: None,
            skips_reason: None,
            needs_qa: None,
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
        model: Some(parse_model_name("opus-5").expect("model")),
        foreman: false,
    });
    let t = Instant::now();
    let held = Instant::now();
    let mut read = core.board_begin(&q, &viewer);
    let mut max = held.elapsed();
    check("agent board_begin hold", max, Duration::from_millis(5));
    let mut slices = 0;
    let mut slice_max = Duration::ZERO;
    loop {
        let held = Instant::now();
        let more = core.board_load(&mut read, pernix_engine::watch::SLICE);
        let took = held.elapsed();
        max = max.max(took);
        slice_max = slice_max.max(took);
        slices += 1;
        read.compute();
        if !more {
            break;
        }
    }
    check(
        "agent board_load slice hold (max)",
        slice_max,
        Duration::from_millis(5),
    );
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
    core.item(long, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    assert_eq!(v["prUrl"], "https://github.com/o/r/pull/7", "{v}");
    assert!(v["locks"].as_array().is_some_and(|l| !l.is_empty()), "{v}");
    let took = mean(20, || {
        core.item(long, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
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

    reads_rows(&mut core, long);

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
    render_rows();

    // Daemon open: `reads.json` parse at 10 000 marks.
    let data = DataDir(s.root.join("data-10k"));
    seed_marks(&data, 10_000);
    let t = Instant::now();
    let reads = Reads::load(&data, clock.now());
    let took = t.elapsed();
    assert!(reads.damage().is_none(), "10 000 marks parsed");
    check(
        "daemon open, reads.json 10 000 marks",
        took,
        Duration::from_millis(20),
    );
}

/// `<data>/reads.json` with `n` synthetic marks.
fn seed_marks(data: &DataDir, n: usize) {
    let marks: Vec<Value> = (0..n)
        .map(|k| {
            json!([
                format!("it_ff{k:08x}"),
                format!("th_ff{k:08x}"),
                format!("po_ff{k:08x}")
            ])
        })
        .collect();
    fs::create_dir_all(&data.0).expect("data dir");
    let text = json!({"baseline": 0, "marks": marks}).to_string();
    fs::write(data.0.join("reads.json"), text + "\n").expect("seed reads.json");
}

fn post(body: &str) -> Value {
    json!({"body": body, "needsReply": false, "images": [], "cites": []})
}

/// Agent thread on `long` (unread for the human), then: item read with unread, mark read at
/// 1 000 marks, human post incl. marks write (design Budgets).
fn reads_rows(core: &mut Core, long: ItemId) {
    let mut open = post("q");
    open["kind"] = "open-thread".into();
    run(core, long, "th", vec![(true, open)]);
    let mut body = Vec::new();
    let mut hit = render();
    core.item(long, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    let th = v["threads"][0]["id"]
        .as_str()
        .expect("thread id")
        .to_owned();
    let reply = |b: &str| json!({"kind": "reply", "thread": th, "post": post(b)});
    run(
        core,
        long,
        "ra",
        vec![(true, reply("a")), (true, reply("b"))],
    );
    core.item(long, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    assert_eq!(v["threads"][0]["unread"], true, "{v}");
    let took = mean(20, || {
        core.item(long, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
            .expect("item");
    });
    check(
        &format!(
            "item read with unread, {} events",
            v["history"].as_array().map_or(0, Vec::len)
        ),
        took,
        Duration::from_millis(5),
    );

    // Each round: an agent post, then a mark read that moves (and writes) the mark.
    let th = ThreadId::parse(&th).expect("thread id");
    let n = 20;
    let mut mark = Duration::ZERO;
    for k in 0..n {
        run(core, long, &format!("mr{k}x"), vec![(true, reply("c"))]);
        let t = Instant::now();
        core.mark_read(long, th, None, &Actor::Human)
            .expect("mark read");
        mark += t.elapsed();
    }
    check(
        "mark read, 1 000 marks (mean of 20)",
        mark / n,
        Duration::from_millis(20),
    );

    // Human reply: command + own-post marks write (an agent post first so the mark moves).
    let mut post_t = Duration::ZERO;
    for k in 0..n {
        run(core, long, &format!("ha{k}x"), vec![(true, reply("d"))]);
        let t = Instant::now();
        run(core, long, &format!("hp{k}x"), vec![(false, reply("e"))]);
        post_t += t.elapsed();
    }
    check(
        "human post incl. marks write, 1 000 marks (mean of 20)",
        post_t / n,
        Duration::from_millis(50),
    );
}

/// Mixed doc per design Budgets prototype: heading, 3-line paragraph, nested and task list, 2-row
/// table, fenced code, blockquote with list and rule, ordered list; repeated to `size` bytes.
fn mixed(size: usize) -> String {
    const UNIT: &str = "## Heading\n\nA paragraph with *emphasis* and `code`\nthat runs over a second line\nand a [link](https://example.invalid/x) on the third.\n\n- item one\n  - nested item\n- [ ] task open\n- [x] task done\n\n| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n\n> quoted text\n> - quoted item\n>\n> ---\n\n1. first\n2. second\n3. third\n\n";
    let mut s = String::with_capacity(size + UNIT.len());
    while s.len() < size {
        s.push_str(UNIT);
    }
    s
}

/// Render with and without lines over 64 KiB (mean of 400) and 1 MiB (mean of 30) mixed docs;
/// prints the lines delta (time %, HTML %).
fn render_rows() {
    let item = ItemId::parse("it_0000000001").expect("item id");
    for (size, n, max, label) in [
        (64 << 10, 400, Duration::from_millis(3), "64 KiB"),
        (1 << 20, 30, Duration::from_millis(60), "1 MiB"),
    ] {
        let src = mixed(size);
        let go = |lines: bool| {
            let mode = || Mode { lines, item };
            let html = markdown::render(&src, mode());
            let took = mean(n, || drop(markdown::render(&src, mode())));
            (took, html.len())
        };
        let (plain, plain_len) = go(false);
        let (lines, lines_len) = go(true);
        let pct = |a: f64, b: f64| (a / b - 1.0) * 100.0;
        eprintln!(
            "render {label} ({} B source): without lines {plain:?} {plain_len} B, with lines {lines:?} {lines_len} B; delta time {:+.0} %, HTML {:+.0} %",
            src.len(),
            pct(lines.as_secs_f64(), plain.as_secs_f64()),
            pct(lines_len as f64, plain_len as f64),
        );
        check(
            &format!("render with lines, {label} mixed (mean of {n})"),
            lines,
            max,
        );
    }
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
    core.item(id, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    assert_eq!(v["seal"], "mismatch", "{v}");
    assert_eq!(v["tampered"].as_array().map_or(0, Vec::len), 10, "{v}");
    // Median of 21, not a mean: one slow git spawn on a shared runner skewed a mean of 5.
    let spawns = pernix_store::testing::git_spawns();
    let mut runs: Vec<Duration> = (0..21)
        .map(|_| {
            let t = Instant::now();
            core.item(id, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
                .expect("item");
            t.elapsed()
        })
        .collect();
    let spawns = pernix_store::testing::git_spawns() - spawns;
    eprintln!("item read, tampered (10 paths): {spawns} git spawns over 21 reads");
    assert_eq!(
        spawns,
        3 * 21,
        "design Budgets: 3 git spawns per tampered read"
    );
    runs.sort_unstable();
    let took = runs[runs.len() / 2];
    check(
        "item read, tampered (10 paths), median of 21",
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
    core.item(id, &Actor::Human, Channel::CliHuman, &mut hit, &mut body)
        .expect("item");
    let v: Value = serde_json::from_slice(&body).expect("item json");
    assert_eq!(v["seal"], "match", "{v}");
}
