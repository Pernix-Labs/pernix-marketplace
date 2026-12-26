//! Heap allocations of the design Performance table rows (K18, R16, R14.3).
//! Bounds count fresh allocations; `Vec` growth reallocs are printed (P4 `alloc.rs` pattern), and
//! rows with bound 0 assert both.
// Test-only counting global allocator needs `unsafe impl GlobalAlloc`.
#![allow(unsafe_code)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use http_body_util::BodyExt as _;
use pernix_engine::core::RepoState;
use pernix_engine::events::EventLog;
use pernix_engine::liveness;
use pernix_engine::meter::{MIN_GAP_MS, Meter};
use pernix_engine::model::text::{parse_idem_key, parse_project_key, parse_repo_key};
use pernix_engine::model::wire::{BoardQuery, UiState};
use pernix_engine::model::{
    Actor, Channel, Command, CommandKind, CreateItem, Item, ItemId, ItemType, Millis, Status,
};
use pernix_engine::orca::{Published, Shared, step};
use pernix_engine::pernix_orca::{CliEnv, Reader, Sections, Timeouts};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_orca::fake::FakeRuntime;
use pernix_store::{DefaultPolicy, Repo, RepoOpts};
use serde_json::Value;
use support::world::{actor, mv};
use support::{Scratch, SeqEntropy, TestClock};

struct CountingAlloc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static REALLOCS: Cell<usize> = const { Cell::new(0) };
    /// Bytes requested by `alloc`, `alloc_zeroed` and `realloc` (R9.3).
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

fn bump(c: &'static std::thread::LocalKey<Cell<usize>>) {
    add(c, 1);
}

fn add(c: &'static std::thread::LocalKey<Cell<usize>>, n: usize) {
    // `try_with`: the allocator also runs during thread-local teardown.
    let _ = c.try_with(|c| c.set(c.get() + n));
}

// SAFETY: forwards every call unchanged to `System`, only counting on this thread.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump(&ALLOCS);
        add(&BYTES, layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump(&ALLOCS);
        add(&BYTES, layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump(&REALLOCS);
        add(&BYTES, new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

/// `(allocs, reallocs)` so far on this thread.
fn now() -> (usize, usize) {
    (ALLOCS.with(Cell::get), REALLOCS.with(Cell::get))
}

/// `(allocs, reallocs)` made on this thread while running `f`.
fn counted<R>(f: impl FnOnce() -> R) -> ((usize, usize), R) {
    let a = now();
    let r = f();
    let b = now();
    ((b.0 - a.0, b.1 - a.1), r)
}

const REPO: &str = "r1";
const ITEMS: usize = 300;
const EDITS: usize = 200;
/// World for zero-bound tests: the count does not grow with the world (R5).
const SMALL: (usize, usize) = (10, 10);
/// Events per measured batch.
const K: usize = 64;

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    // Warm markdown cache: every text is a hit (an `Arc` clone).
    let html: Arc<str> = Arc::from("<p>x</p>");
    move |_, _| Arc::clone(&html)
}

/// Core over a scratch clone bound to `alice` with a GitHub Orca remote: `items` items, the
/// first with `edits` more events and then, if `pr`, taken to PR #7 (locks + `prUrl` on read,
/// CI-eligible); returns it and the second item.
fn world(
    s: &Scratch,
    pr: bool,
    (items, edits): (usize, usize),
) -> (Core, PathBuf, Arc<TestClock>, ItemId, ItemId) {
    let bare = s.bare("remote.git");
    let main = s.clone(&bare, "main");
    s.ok(&main, &["config", "--local", "pernix.user", "alice"]);
    let clock = Arc::new(TestClock::new());
    let data = s.root.join("data");
    fs::create_dir_all(&data).expect("data dir");
    let cfg = Config {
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
        clock: Arc::clone(&clock) as Arc<dyn Clock>,
        entropy: Arc::new(SeqEntropy::new(0x5eed)) as Arc<dyn Entropy>,
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
    };
    let root = Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: main.clone(),
        folder: false,
        remote: Some("github.com/o/r".into()),
    };
    let mut core = Core::open(cfg, &[root], 7);
    if core.slots()[0].state == RepoState::NeedsLogin {
        core.bind_login(REPO, "alice", None).expect("bind login");
    }
    // First fetch inline, as `pernix-net` would (fetch-off-core-lock).
    let now = core.cfg().clock.now();
    for (job, key) in core.first_jobs() {
        core.fold_first(&key, job.run(), now);
    }
    let mut out = Vec::new();
    let mut ids = Vec::with_capacity(items);
    for i in 0..items {
        let c = CreateItem {
            priority: None,
            size: None,
            category: None,
            ty: ItemType::Task,
            status: Status::Draft,
            title: format!("Item {i}: board fixture").into(),
            description: "lorem ipsum dolor sit amet ".repeat(5 + i % 40).into(),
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
    let id = ids[0];
    for k in 0..edits {
        edit(&mut core, id, k, &mut out);
        clock.advance(1);
    }
    if pr {
        to_pr(&mut core, id);
    }
    (core, main, clock, id, ids[1])
}

/// Takes `id` to PR #7 (the `pr_data.rs` command chain).
fn to_pr(core: &mut Core, id: ItemId) {
    let agent = Actor::Agent(serde_json::from_value(actor("a1")).expect("agent actor"));
    let mut pr = mv("pr");
    pr["pr"] = 7.into();
    let start = serde_json::json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": actor("a1")}}});
    let steps = [
        (
            false,
            serde_json::json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (
            false,
            serde_json::json!({"kind": "declare-qa", "needs": false}),
        ),
        (
            false,
            serde_json::json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        ),
        (false, mv("planned")),
        (false, start),
        (
            true,
            serde_json::json!({"kind": "record-branch", "branch": "feat/perf"}),
        ),
        (
            true,
            serde_json::json!({"kind": "record-push", "sha": "04".repeat(20)}),
        ),
        (true, pr),
    ];
    for (n, (by_agent, kind)) in steps.into_iter().enumerate() {
        let (who, ch) = if by_agent {
            (&agent, Channel::CliTerminal)
        } else {
            (&Actor::Human, Channel::Ui)
        };
        let cmd = Command {
            key: parse_idem_key(&format!("p{n}")).expect("key"),
            kind: serde_json::from_value(kind).expect("command kind"),
        };
        core.command(id, cmd, who, ch, &mut render(), &mut Vec::new())
            .unwrap_or_else(|e| panic!("to_pr step {n}: {e:?}"));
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

/// The store's own `Repo` over `main` (after the `Core` holding it is dropped).
fn repo(s: &Scratch, main: &Path) -> Repo {
    let o = RepoOpts {
        path: main,
        login: None,
        own_logins: &[],
        policy: &DefaultPolicy,
        git: s.git_env(),
        crash_at: None,
    };
    Repo::open(&o, Millis(0)).expect("open repo").0
}

#[test]
fn engine_rows_meet_their_bounds() {
    assert_eq!(counted(|| drop(Box::new(1u8))).0.0, 1, "counter is live");
    let s = Scratch::new("alloc");
    let (mut core, main, clock, long, other) = world(&s, true, (ITEMS, EDITS));

    // Board read, 300 items: body reserved at the last length, entries presized; bound 2 allocs
    // (entries `Vec` + `codes` `Vec`) and 1 realloc (body growth). Holds with no errored entries:
    // each errored entry adds one code `String`.
    let q = BoardQuery::default();
    let mut body = Vec::new();
    core.board(&q, &Actor::Human, &mut body).expect("board");
    let ((a, r), ()) = counted(|| core.board(&q, &Actor::Human, &mut body).expect("board"));
    let len = serde_json::from_slice::<Value>(&body).expect("board json")["entries"]
        .as_array()
        .expect("entries")
        .len();
    eprintln!(
        "board read ({len} items, {} B): {a} allocs, {r} reallocs (bound 2 allocs, 1 realloc)",
        body.len()
    );
    assert_eq!(len, ITEMS);
    assert!(a <= 2, "board read allocs {a}");
    assert!(r <= 1, "board read reallocs {r}");

    // Search, 300 items: bound 3 allocs (lowercase needle, ids `Vec`, body); ids growth printed.
    core.search(&q, "Fixture", &mut body).expect("search");
    let ((a, r), ()) = counted(|| core.search(&q, "Fixture", &mut body).expect("search"));
    let hits = serde_json::from_slice::<Value>(&body).expect("search json")["ids"]
        .as_array()
        .map_or(0, Vec::len);
    eprintln!("search ({hits} hits of {ITEMS}): {a} allocs, {r} reallocs (bound 3 allocs)");
    assert_eq!(hits, ITEMS - 1, "every item but the retitled one");
    assert!(a <= 3, "search allocs {a}");

    // Item read with locks + prUrl, warm cache: today = store load + 1 history order `Vec` + 1
    // `Vec<HistoryView>` + 1 per non-empty view collection (assignments, actors); bound today
    // + 1 locks `Vec` + 1 prUrl `String` (+0 cache misses).
    let viewer = Actor::Human;
    core.item(long, &viewer, Channel::CliHuman, &mut render(), &mut body)
        .expect("item");
    let v = serde_json::from_slice::<Value>(&body).expect("item json");
    assert_eq!(v["prUrl"], "https://github.com/o/r/pull/7", "{v}");
    assert!(v["locks"].is_array(), "{v}");
    let mut hit = render();
    let ((item_a, item_r), ()) = counted(|| {
        core.item(long, &viewer, Channel::CliHuman, &mut hit, &mut body)
            .expect("item")
    });

    // Command (apply + save, no commit): composed of P2/P3 bounds plus a git spawn; printed.
    let mut out = Vec::with_capacity(64 << 10);
    edit(&mut core, other, EDITS, &mut out);
    clock.advance(1);
    let ((cmd_a, cmd_r), ()) = counted(|| edit(&mut core, other, EDITS + 1, &mut out));
    eprintln!("command (edit title, apply + save): {cmd_a} allocs, {cmd_r} reallocs (printed)");

    core.commit_due(clock.now(), true);
    drop(core);
    let mut repo = repo(&s, &main);
    let item = repo.load(long).expect("load");
    let ((load_a, load_r), item2) = counted(|| repo.load(long).expect("load"));
    drop(item2);
    // +1: the `roleAgents` Vec of the view (it_59e90fcbf6).
    let today = load_a
        + 3
        + usize::from(!item.assignments.is_empty())
        + usize::from(!item.actors.is_empty());
    let bound = today + 2;
    eprintln!(
        "item read with locks + prUrl ({} events): {item_a} allocs, {item_r} reallocs (bound {bound} = today {today} + 2; load {load_a}, load reallocs {load_r})",
        item.history.len()
    );
    assert!(item.history.len() > EDITS);
    assert!(item_a <= bound, "item read allocs {item_a}");

    // Event append: frame `Vec` -> `Bytes` without copy; bound 2 per event.
    let mut log = EventLog::new(1);
    let last = item.history.len() - 1;
    log.append(&item, last);
    let ((a, r), ()) = counted(|| {
        for _ in 0..K {
            log.append(&item, last);
        }
    });
    eprintln!(
        "event append: {a} allocs, {r} reallocs over {K} events ({:.2}/event, bound 2)",
        a as f64 / K as f64
    );
    assert!(a <= 2 * K, "event append allocs {a}");

    // Ring full: the evicted frame is freed, the ring does not grow.
    for _ in 0..pernix_engine::events::RING_CAP {
        log.append(&item, last);
    }
    let ((a, r), ()) = counted(|| {
        for _ in 0..K {
            log.append(&item, last);
        }
    });
    eprintln!("event append, ring full: {a} allocs, {r} reallocs over {K} events");
    assert!(a <= 2 * K, "full ring append allocs {a}");

    // SSE fan-out: total allocations independent of the subscriber count.
    let counts: Vec<(usize, (usize, usize))> = [1, 8, 32]
        .into_iter()
        .map(|n| (n, fanout(&item, n)))
        .collect();
    for (n, (a, r)) in &counts {
        eprintln!("sse fan-out N = {n}: {a} allocs, {r} reallocs for {K} events");
    }
    assert!(
        counts.iter().all(|(_, c)| *c == counts[0].1),
        "fan-out counts differ by N: {counts:?}"
    );
}

/// `<data>/reads.json` with `n` synthetic marks (design Budgets "Mark read, 1 000 marks").
fn seed_marks(data: &Path, n: usize) {
    let marks: Vec<Value> = (0..n)
        .map(|k| {
            serde_json::json!([
                format!("it_ff{k:08x}"),
                format!("th_ff{k:08x}"),
                format!("po_ff{k:08x}")
            ])
        })
        .collect();
    fs::create_dir_all(data).expect("data dir");
    let text = serde_json::json!({"baseline": 0, "marks": marks}).to_string();
    fs::write(data.join("reads.json"), text + "\n").expect("seed reads.json");
}

/// Runs `kind` on `id` as `by`; `tag` keys the idempotency key.
fn cmd(core: &mut Core, id: ItemId, tag: &str, kind: Value, by: &Actor) {
    let ch = if matches!(by, Actor::Human) {
        Channel::Ui
    } else {
        Channel::CliTerminal
    };
    let cmd = Command {
        key: parse_idem_key(tag).expect("key"),
        kind: serde_json::from_value(kind).expect("command kind"),
    };
    core.command(id, cmd, by, ch, &mut render(), &mut Vec::new())
        .unwrap_or_else(|e| panic!("{tag}: {e:?}"));
}

fn post(body: &str) -> Value {
    serde_json::json!({"body": body, "needsReply": false, "images": [], "cites": []})
}

/// Design Budgets: item read with unread (human == agent viewer allocs on the 211-event item);
/// mark read (amended: load + <= 8, constant in the mark count: 1 000 == 10 000 marks).
#[test]
fn reads_rows_meet_their_bounds() {
    let (thousand, load_a) = mark_read_allocs("alloc-reads-1k", 1000);
    let (ten_thousand, _) = mark_read_allocs("alloc-reads-10k", 10_000);
    let bound = load_a + 8;
    eprintln!(
        "mark read: {thousand:?} (allocs, reallocs) at 1 000 marks, {ten_thousand:?} at 10 000 (bound {bound} = load {load_a} + 8)"
    );
    assert!(
        thousand.0 <= bound,
        "mark read allocs {} over {bound}",
        thousand.0
    );
    assert_eq!(
        thousand.0, ten_thousand.0,
        "mark read allocs grow with the mark count"
    );
}

/// Item read with unread row over a world with `marks - 1` seeded marks, then one counted mark
/// read that writes `marks` marks; `((allocs, reallocs), load allocs)`.
fn mark_read_allocs(tag: &str, marks: usize) -> ((usize, usize), usize) {
    let s = Scratch::new(tag);
    seed_marks(&s.root.join("data"), marks - 1);
    let (mut core, main, _clock, long, _) = world(&s, true, (ITEMS, EDITS));
    let agent = Actor::Agent(serde_json::from_value(actor("a1")).expect("agent actor"));
    let mut open = post("q");
    open["kind"] = "open-thread".into();
    cmd(&mut core, long, "th0", open, &agent);
    let mut body = Vec::new();
    core.item(
        long,
        &Actor::Human,
        Channel::CliHuman,
        &mut render(),
        &mut body,
    )
    .expect("item");
    let v = serde_json::from_slice::<Value>(&body).expect("item json");
    let th = v["threads"][0]["id"]
        .as_str()
        .expect("thread id")
        .to_owned();
    for n in 1..=2 {
        let kind = serde_json::json!({"kind": "reply", "thread": th, "post": post("a")});
        cmd(&mut core, long, &format!("rp{n}"), kind, &agent);
    }

    let mut hit = render();
    let mut read = |core: &mut Core, viewer: &Actor, body: &mut Vec<u8>| {
        core.item(long, viewer, Channel::CliHuman, &mut hit, body)
            .expect("item");
        counted(|| {
            core.item(long, viewer, Channel::CliHuman, &mut hit, body)
                .expect("item")
        })
        .0
    };
    let (human_a, human_r) = read(&mut core, &Actor::Human, &mut body);
    let v = serde_json::from_slice::<Value>(&body).expect("item json");
    assert_eq!(v["threads"][0]["unread"], true, "{v}");
    let events = v["history"].as_array().map_or(0, Vec::len);
    let (agent_a, agent_r) = read(&mut core, &agent, &mut body);
    eprintln!(
        "item read with unread ({events} events): human {human_a} allocs, {human_r} reallocs; agent {agent_a} allocs, {agent_r} reallocs (bound: human == agent)"
    );
    assert_eq!(human_a, agent_a, "human item read allocs over agent read");

    // Mark read that moves the mark: a fresh agent post before the counted read.
    let th = pernix_engine::model::ThreadId::parse(&th).expect("thread id");
    core.mark_read(long, th, None, &Actor::Human)
        .expect("mark read");
    let kind = serde_json::json!({"kind": "reply", "thread": th, "post": post("b")});
    cmd(&mut core, long, "rp3", kind, &agent);
    let (counts, m) = counted(|| core.mark_read(long, th, None, &Actor::Human));
    m.expect("mark read");
    let saved: Value =
        serde_json::from_slice(&fs::read(s.root.join("data/reads.json")).expect("reads.json"))
            .expect("reads json");
    assert_eq!(saved["marks"].as_array().map_or(0, Vec::len), marks);

    drop(core);
    let mut repo = repo(&s, &main);
    drop(repo.load(long).expect("load"));
    let ((load_a, _), item) = counted(|| repo.load(long).expect("load"));
    drop(item);
    (counts, load_a)
}

/// Allocations to append `K` events and deliver them to `n` UI SSE bodies, after a warm-up.
fn fanout(item: &Item, n: usize) -> (usize, usize) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime");
    rt.block_on(async {
        let mut log = EventLog::new(1);
        let last = item.history.len() - 1;
        let mut bodies: Vec<_> = (0..n)
            .map(|_| pernix_api::sse::body(Some(Vec::new()), log.subscribe(), (), || true))
            .collect();
        for _ in 0..4 {
            round(item, last, &mut log, &mut bodies).await;
        }
        let a = now();
        round(item, last, &mut log, &mut bodies).await;
        let b = now();
        (b.0 - a.0, b.1 - a.1)
    })
}

/// Appends `K` events in batches of 16 (under the forwarder's buffer) and reads them from every body.
async fn round<B>(item: &Item, last: usize, log: &mut EventLog, bodies: &mut [B])
where
    B: hyper::body::Body + Unpin,
    B::Error: std::fmt::Debug,
{
    for _ in 0..K / 16 {
        for _ in 0..16 {
            log.append(item, last);
        }
        for b in bodies.iter_mut() {
            for _ in 0..16 {
                let f = b.frame().await.expect("frame");
                f.expect("frame ok");
            }
        }
    }
}

/// R4.1: the daemon loop's CI due check allocates nothing, with and without an eligible item.
#[test]
fn ci_due_allocates_nothing() {
    let s = Scratch::new("alloc-ci");
    let (mut core, _main, _clock, id, _) = world(&s, false, SMALL);
    for pr in [false, true] {
        if pr {
            to_pr(&mut core, id);
        }
        assert_eq!(
            core.ci_due().is_some(),
            pr,
            "eligible iff the item has an open PR"
        );
        let ((a, r), ()) = counted(|| {
            for _ in 0..100 {
                std::hint::black_box(core.ci_due());
            }
        });
        eprintln!("ci_due x100 (eligible: {pr}): {a} allocs, {r} reallocs (bound 0)");
        assert_eq!((a, r), (0, 0), "ci_due (eligible: {pr})");
    }
}

/// Fixtures of `tests/fixtures/orca/1.4.259` made fully steady: `worktree.ps` from the
/// `ps-no-agentwait` drift file and a `terminal.show` answer for every listed terminal (P4 alloc.rs).
fn orca_fixtures(dir: &Path) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orca");
    for e in fs::read_dir(root.join("1.4.259")).expect("fixtures") {
        let p = e.expect("entry").path();
        if p.extension().is_some_and(|x| x == "json") {
            fs::copy(&p, dir.join(p.file_name().expect("name"))).expect("copy");
        }
    }
    fs::copy(
        root.join("drift/ps-no-agentwait.json"),
        dir.join("worktree.ps.json"),
    )
    .expect("copy ps");
    let read = |n: &str| -> Value {
        serde_json::from_slice(&fs::read(dir.join(n)).expect("read")).expect("json")
    };
    let mut show = read("terminal.show.json");
    let shows = show.as_object_mut().expect("show map");
    let template = shows.values().next().expect("one show").clone();
    for t in read("terminal.list.json")["terminals"]
        .as_array()
        .expect("terminals")
    {
        let h = t["handle"].as_str().expect("handle");
        shows.entry(h).or_insert_with(|| {
            let mut v = template.clone();
            v["terminal"]["handle"] = h.into();
            v
        });
    }
    fs::write(dir.join("terminal.show.json"), show.to_string()).expect("write show");
}

#[test]
fn unchanged_orca_steps_and_healthz_allocate_nothing() {
    let s = Scratch::new("alloc-orca");
    let dir = s.root.join("f");
    fs::create_dir_all(&dir).expect("fixtures dir");
    orca_fixtures(&dir);
    let fake = FakeRuntime::start(&dir);
    let secs = Duration::from_secs(5);
    let mut reader = Reader::new(pernix_orca::Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        // Missing CLI: the socket path only, nothing spawned.
        orca_cli: Some(s.root.join("no-orca")),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: secs,
            worker_list: secs,
            cli: secs,
        },
    });
    let shared = Shared {
        cur: RwLock::new(Arc::new(Published::of(&reader, Sections::EMPTY, None, 0))),
        watched: AtomicBool::new(false),
        read_now: AtomicBool::new(false),
        thread: std::thread::current(),
        orca_changed: tokio::sync::Notify::new(),
        meter: Mutex::new(Meter::new(MIN_GAP_MS).view()),
        scans: std::sync::OnceLock::new(),
        consults_open: std::sync::OnceLock::new(),
    };
    // R6.8: an open agent assignment for the liveness join.
    let (mut core, _main, _clock, _, id) = world(&s, false, SMALL);
    let start = serde_json::json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/a2",
        "actor": actor("a2")}}});
    let steps = [
        serde_json::json!({"kind": "declare-qa", "needs": true}),
        serde_json::json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        mv("planned"),
        start,
    ];
    for (n, kind) in steps.into_iter().enumerate() {
        cmd(&mut core, id, &format!("o{n}"), kind, &Actor::Human);
    }
    assert_eq!(core.open_assignments().len(), 1);
    // Unwatched T0 band: every 10 s step reads T0.
    const STEP: u64 = 10_000;
    let mut t = 0;
    for _ in 0..3 {
        step(&mut reader, &shared, t);
        t += STEP;
    }
    let before = Arc::clone(&*shared.cur.read().expect("cur"));
    core.observe_orca(&before);
    // The `orca_changes` loop: an unchanged step neither wakes it nor passes the join gate.
    let ((a, r), ()) = counted(|| {
        for _ in 0..100 {
            step(&mut reader, &shared, t);
            let cur = Arc::clone(&*shared.cur.read().expect("cur"));
            if liveness::joins(&before, &cur) {
                core.observe_orca(&cur);
            }
            t += STEP;
        }
    });
    eprintln!("unchanged orca step x100: {a} allocs, {r} reallocs (bound 0)");
    assert!(
        Arc::ptr_eq(&before, &shared.cur.read().expect("cur")),
        "an unchanged step published"
    );
    assert_eq!((a, r), (0, 0), "unchanged orca steps");

    // `/healthz` handler: a clone of the pre-encoded body under its lock.
    let health = Mutex::new(pernix_api::routes::health(1, UiState::Ok));
    drop(health.lock().expect("health").clone());
    let ((a, r), ()) = counted(|| {
        for _ in 0..100 {
            drop(health.lock().expect("health").clone());
        }
    });
    eprintln!("healthz body x100: {a} allocs, {r} reallocs (bound 0)");
    assert_eq!((a, r), (0, 0), "healthz body clone");
}

/// R1.2: OS sample + `Meter::push` + view copy allocate nothing; NFR: `footprint` adds no
/// allocation to the `/api/system` build and encode.
#[test]
fn meter_and_footprint_allocate_nothing() {
    let mut m = Meter::new(0);
    // First sample initializes the source's `OnceLock`s (timebase, page size).
    m.push(pernix_api::meter_os::sample(0, Millis(0)), 0);
    let shared = Mutex::new(m.view());
    // macOS `Mutex` boxes its pthread mutex on first lock.
    drop(shared.lock().expect("view"));
    let ((a, r), ()) = counted(|| {
        for i in 1..=100u64 {
            let at = i * 60_000;
            let s = pernix_api::meter_os::sample(at, Millis(i64::try_from(at).expect("ms")));
            std::hint::black_box(m.push(s, 0));
            *shared.lock().expect("view") = m.view();
            std::hint::black_box(*shared.lock().expect("view"));
        }
    });
    eprintln!("meter sample + push + view copy x100: {a} allocs, {r} reallocs (bound 0)");
    assert_eq!((a, r), (0, 0), "meter sample + push + view copy");
    let view = *shared.lock().expect("view");
    assert!(
        view.rss_bytes.is_some() && view.cpu_ppm15.is_some(),
        "{view:?}"
    );

    let s = Scratch::new("alloc-system");
    let (core, ..) = world(&s, false, SMALL);
    let reader = Reader::new(pernix_orca::Config {
        user_data_dir: Some(s.root.join("no-orca")),
        orca_cli: None,
        cli_env: CliEnv::default(),
        timeouts: Timeouts::default(),
    });
    let p = Published::of(&reader, Sections::EMPTY, None, 0);
    let mut buf = String::new();
    let mut system = |fp: Option<pernix_engine::model::wire::Footprint>| {
        let daemon = pernix_engine::model::wire::DaemonInfo {
            version: "0",
            build: "dev",
            uptime_ms: 1,
            ui_addr: "127.0.0.1:1",
            ui: UiState::Ok,
            cli_socket: "s",
            starts_at_login: None,
            orca_install_dir: None,
            watch_journal: None,
            read_marks: None,
            web: None,
            host: None,
            listen: Vec::new(),
        };
        let st = pernix_engine::status::build(&core, &p, daemon, fp, &mut buf);
        serde_json::to_vec(&st).expect("encode").len()
    };
    let fp = || Some(pernix_api::routes::footprint(&view, &core, 1));
    // Warm both shapes, then count each.
    system(None);
    system(fp());
    let ((none_a, none_r), _) = counted(|| system(None));
    let fp = fp();
    let ((fp_a, fp_r), len) = counted(|| system(fp));
    eprintln!(
        "/api/system build + encode: {none_a} allocs, {none_r} reallocs without footprint; {fp_a} allocs, {fp_r} reallocs with ({len} B) (bound: without + 0 allocs, + 0 reallocs)"
    );
    assert_eq!(fp_a, none_a, "footprint allocations on /api/system");
    // Both bodies end in the same encode-buffer doubling (to 2 KiB), so an extra realloc is footprint's.
    assert_eq!(fp_r, none_r, "footprint reallocs on /api/system ({len} B)");
}

/// R9.3: serving the 64 KiB fixture asset hands out the static bytes, no heap copy.
#[test]
fn serve_embedded_asset() {
    use support::web::{FIXTURE, JS, JS_URL};
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let h = hyper::http::HeaderMap::new();
    let serve = || {
        let r = pernix_api::web::serve(&FIXTURE, JS_URL, &h, false);
        rt.block_on(r.into_body().collect())
            .expect("body")
            .to_bytes()
    };
    drop(serve());
    let b0 = BYTES.with(Cell::get);
    let ((a, r), body) = counted(serve);
    let bytes = BYTES.with(Cell::get) - b0;
    eprintln!(
        "serve_embedded_asset (64 KiB): {a} allocs, {r} reallocs, {bytes} B (bound < 4096 B)"
    );
    assert_eq!(body.len(), JS.len());
    assert_eq!(
        body.as_ptr(),
        JS.as_ptr(),
        "served bytes are the static table"
    );
    assert!(bytes < 4096, "serve_embedded_asset allocated {bytes} B");
}
