//! The doorbell end to end (watch-doorbell Q1 S1, DA2, additions (a) and (b), R1.3, R1.6, R2.4,
//! R2.9, R5.4, R6.2, R6.3, R10.2): an in-process daemon rings through its bell lane and the
//! cargo-built fake `orca` (hard-linked per test); `fake-orca.log` is the record of every send.
//! The injected clock moves only when a test says so; an Orca change (a new fake terminal plus
//! `read-now`) wakes a lane that sleeps on a far due time.

mod support;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[cfg(unix)]
use bytes::Bytes;
#[cfg(unix)]
use http_body_util::{BodyExt as _, Empty};
#[cfg(unix)]
use hyper_util::rt::TokioIo;
#[cfg(unix)]
use pernix_api::peer::ExecEnv;
use pernix_engine::journal::Out;
use pernix_engine::watch::{KNOWN_LIVE, SETTLED};
use pernix_orca::bell::{self, Mailbox, Ring};
use serde_json::{Value, json};
#[cfg(unix)]
use std::sync::Arc;
use support::Daemon;
use support::world::*;
#[cfg(unix)]
use support::{Hop, chain};

/// Past the 2 s settle.
const SETTLE: u64 = 2_500;
const MIN: u64 = 60_000;
/// The watcher.
const W: &str = "a2";

/// Started daemon over repo `r1` (alice) with fake terminals `terms`; returns a UI session.
fn started(tag: &str, terms: &[&str], prep: impl FnOnce(&mut Daemon)) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", terms);
    prep(&mut d);
    let s = seed_session(&d);
    d.start();
    (d, s)
}

fn orca_log(d: &Daemon) -> PathBuf {
    d.orca_cli.with_file_name("fake-orca.log")
}

/// argv of every doorbell send so far, oldest first.
fn sends(d: &Daemon) -> Vec<String> {
    std::fs::read_to_string(orca_log(d))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("orchestration send "))
        .map(|l| l.split('\t').next().unwrap_or_default().to_owned())
        .collect()
}

/// The `--to` value of a send argv.
fn to(argv: &str) -> &str {
    argv.split(" --to ")
        .nth(1)
        .and_then(|r| r.split(' ').next())
        .unwrap_or_default()
}

/// The pinned argv for `to` and some event count (R2.1, R2.2, DB3).
fn pinned(argv: &str) -> bool {
    let mb = Mailbox::term(to(argv)).or_else(|| Mailbox::run(to(argv).strip_prefix("run:")?));
    let Some(mb) = mb else { return false };
    (1..=256).any(|events| {
        let mut buf = String::new();
        let r = Ring {
            to: mb.clone(),
            events,
        };
        bell::argv(&r, &mut buf).join(" ") == argv
    })
}

/// No ring taken and not yet folded: the lane's `rang` (or recovery) is in, so a clock move
/// after this cannot shift the cycle's send times.
fn folded(d: &Daemon) -> bool {
    let core = d.running.as_ref().expect("up").core().expect("core");
    let c = core
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    c.watch().state().keys.values().all(|k| !k.bell.inflight)
}

/// Polls up to 10 s for at least `n` sends, folded.
async fn until_sends(d: &Daemon, n: usize) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let s = sends(d);
        if s.len() >= n && folded(d) {
            return s;
        }
        assert!(
            Instant::now() < end,
            "timed out waiting for {n} sends: {s:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Polls up to 10 s until `n`'s key folded a failed ring (`fold_bell` records `Out::Unknown`).
async fn until_failed_ring(d: &Daemon, n: &str) {
    let h = handle(n);
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let bell = {
            let core = d.running.as_ref().expect("up").core().expect("core");
            let c = core
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            c.watch()
                .state()
                .keys
                .values()
                .find(|k| k.handles.iter().any(|x| x.as_str() == h))
                .map(|k| k.bell.clone())
        };
        if bell
            .as_ref()
            .is_some_and(|b| !b.inflight && b.out == Some(Out::Unknown))
        {
            return;
        }
        assert!(
            Instant::now() < end,
            "timed out waiting for {n}'s failed ring: {bell:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Moves the clock past the settle until `n` sends show, folded (the lane may have computed its
/// sleep before or after the owe).
async fn settle(d: &Daemon, n: usize) -> Vec<String> {
    settle_by(d, n, |_| true).await
}

/// [`settle`] counting only the sends `f` keeps.
async fn settle_by(d: &Daemon, n: usize, f: impl Fn(&str) -> bool) -> Vec<String> {
    let s = ring(d, n, f).await;
    let end = Instant::now() + Duration::from_secs(10);
    while !folded(d) {
        assert!(Instant::now() < end, "ring never folded: {s:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    s
}

/// [`settle_by`] without the fold: returns as soon as the `n`th child has logged its send.
async fn ring(d: &Daemon, n: usize, f: impl Fn(&str) -> bool) -> Vec<String> {
    for _ in 0..4 {
        d.clock.advance(SETTLE);
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            let s: Vec<String> = sends(d).into_iter().filter(|a| f(a)).collect();
            if s.len() >= n {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    panic!("no send {n}: {:?}", sends(d));
}

/// Moves the clock by `ms` and wakes the lane with an Orca change (one more fake terminal).
async fn poke(d: &Daemon, session: &str, ms: u64) {
    d.clock.advance(ms);
    let path = d.fixtures.join("terminal.list.json");
    let mut list: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("terms")).expect("json");
    let rows = list["terminals"].as_array_mut().expect("rows");
    let mut t = rows[0].clone();
    let n = format!("e{}", rows.len());
    t["handle"] = json!(handle(&n));
    t["tabId"] = json!(format!("tab-{n}"));
    t["leafId"] = json!(format!("leaf-{n}"));
    t["worktreeId"] = json!(format!("wt-{n}"));
    t["ptyId"] = json!(format!("wt-{n}@@0"));
    t["incarnationId"] = json!(format!("inc-{n}"));
    rows.push(t);
    std::fs::write(&path, list.to_string()).expect("terms");
    let r = human(d, session)
        .post_json("/api/orca/read-now", &json!({}))
        .await;
    assert!(r.status < 300, "{}", text(&r));
    tokio::time::sleep(Duration::from_millis(1_500)).await;
}

/// Orca gives the row of pane `n` the handle `h` and keeps its incarnation; one unlisted claim
/// after the clock moves forces the read, so the new row is current on return.
#[cfg(unix)]
async fn new_handle(d: &Daemon, n: &str, h: &str) {
    let path = d.fixtures.join("terminal.list.json");
    let mut list: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("terms")).expect("json");
    for row in list["terminals"].as_array_mut().expect("rows") {
        if row["tabId"] == json!(format!("tab-{n}")) {
            row["handle"] = json!(handle(h));
        }
    }
    std::fs::write(&path, list.to_string()).expect("terms");
    d.clock.advance(3_000);
    agent(d, "99").get("/api/board").await;
}

/// `GET /api/events?<query>drain=1` as terminal `n`: the event frames' data. With `ack`, acks
/// them all with `caughtUp` (a completed drain, R5.4).
async fn drain_as(d: &Daemon, n: &str, query: &str, ack: bool) -> Vec<Value> {
    let r = agent(d, n)
        .get(&format!("/api/events?{query}drain=1"))
        .await;
    assert_eq!(r.status, 200, "{}", text(&r));
    let body = String::from_utf8(r.body.to_vec()).expect("utf-8");
    let frames: Vec<(String, Value)> = body
        .split("\n\n")
        .filter(|f| !f.trim().is_empty() && !f.starts_with(':'))
        .map(parse_frame)
        .collect();
    assert_eq!(
        frames.last().map(|f| (f.0.as_str(), &f.1)),
        Some(("state", &json!("caught-up"))),
        "{body}"
    );
    let watch = frames
        .iter()
        .find(|f| f.0 == "hello")
        .map(|f| f.1["watch"].clone())
        .expect("hello");
    let events: Vec<Value> = frames
        .into_iter()
        .filter(|f| f.1.get("id").is_some_and(|i| i.get("item").is_some()))
        .map(|f| f.1)
        .collect();
    if ack {
        let ids: Vec<&Value> = events.iter().map(|e| &e["id"]).collect();
        let r = agent(d, n)
            .post_json(
                "/api/watch/acks",
                &json!({"watch": watch, "events": ids, "caughtUp": true}),
            )
            .await;
        assert_eq!(r.status, 204, "{}", text(&r));
    }
    events
}

async fn drain(d: &Daemon, n: &str) -> Vec<Value> {
    drain_as(d, n, "", true).await
}

/// First drain of terminal `n` with a whole-board watch: the key exists, has no stream, and
/// sees every board event from now on. The clock moves on so later events are after its start.
async fn register(d: &Daemon, n: &str) {
    drain_as(d, n, "board=set&", true).await;
    d.clock.advance(1_000);
}

fn mentions(events: &[Value], id: &str) -> bool {
    events.iter().any(|e| e["id"]["item"] == id)
}

/// R1.6: UI-, CI-, System- and merge-origin events each ring a key with no stream.
#[tokio::test(flavor = "current_thread")]
async fn ui_merge_ci_system_events_ring() {
    let (d, s) = started("bell-origins", &["a1", W], |d| {
        let path = d.fixtures.join("repo.list.json");
        let mut rl: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("repos")).expect("json");
        rl["repos"][0]["gitRemoteIdentity"]["canonicalKey"] = "github.com/o/r".into();
        std::fs::write(&path, rl.to_string()).expect("repos");
        d.gh(&support::gh_ok("green.json", 0));
    });
    let (h, a) = (human(&d, &s), agent(&d, "a1"));
    register(&d, W).await;

    // UI.
    let ui = create(&h, "u1", "task", "From the UI").await;
    let s1 = settle(&d, 1).await;
    assert_eq!(to(&s1[0]), handle(W), "{s1:?}");
    let got = drain(&d, W).await;
    assert!(
        mentions(&got, &ui) && got.iter().any(|e| e["channel"] == "ui"),
        "{got:?}"
    );

    // CI recorder round: a System-actor event on the `system` channel. Drained before the clock
    // moves, so the round cannot record first; `a1` (the assignee) rings too, so count `W`'s.
    let ci = support::ci_item(&h, &a).await;
    drain(&d, W).await;
    d.ci_advance(&h, support::CI_FIRST + MIN).await;
    let end = Instant::now() + Duration::from_secs(10);
    while item(&h, &ci).await["pr"]["ci"] != "green" {
        assert!(Instant::now() < end, "ci not recorded");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    settle_by(&d, 2, |a| to(a) == handle(W)).await;
    let got = drain(&d, W).await;
    assert!(
        got.iter()
            .any(|e| e["channel"] == "system" && e["id"]["item"] == ci.as_str()),
        "{got:?}"
    );

    // Merge: a second daemon over the same remote fetches this one's new item.
    let ok_ = |r: support::Reply| assert!(r.status < 300, "{}", text(&r));
    ok_(h
        .post_json("/api/repos/push-policy", &json!({"repo": REPO, "on": true}))
        .await);
    let mut db = Daemon::new("bell-merge");
    db.procs = Some(support::outside_peer());
    let bare = d.scratch.root.join("remote.git");
    let mb = db.scratch.root.join("main");
    db.scratch.ok(
        &db.scratch.root,
        &[
            "clone",
            "-q",
            bare.to_str().expect("utf-8"),
            mb.to_str().expect("utf-8"),
        ],
    );
    for kv in [
        ["user.name", "Scratch"],
        ["user.email", "scratch@example.invalid"],
    ] {
        db.scratch.ok(&mb, &["config", "--local", kv[0], kv[1]]);
    }
    orca_world(
        &db,
        &[W],
        &[RepoRow {
            id: REPO,
            path: &mb,
            kind: "git",
        }],
    );
    let sb = seed_session(&db);
    db.start();
    let hb = human(&db, &sb);
    ok_(hb
        .post_json("/api/repos/login", &json!({"repo": REPO, "login": "bob"}))
        .await);
    support::world::until_opened(&hb, REPO).await;
    register(&db, W).await;
    d.clock.advance(MIN);
    let merged = create(&h, "m1", "task", "Merged in").await;
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        d.clock.advance(30 * MIN);
        ok_(h.post_json("/api/repos/sync", &json!({"repo": REPO})).await);
        db.clock.advance(30 * MIN);
        ok_(hb
            .post_json("/api/repos/sync", &json!({"repo": REPO}))
            .await);
        tokio::time::sleep(Duration::from_millis(300)).await;
        if hb.get(&format!("/api/items/{merged}")).await.status == 200 {
            break;
        }
        assert!(Instant::now() < end, "never merged");
    }
    let sb1 = settle(&db, 1).await;
    assert_eq!(to(&sb1[0]), handle(W), "{sb1:?}");
    assert!(mentions(&drain(&db, W).await, &merged));
    assert!(sends(&d).iter().chain(&sb1).all(|a| pinned(a)));
}

/// Terminals `05` (coordinator of `run_ef4146b6df13` in the recorded runs), `c0`..`c4` (live
/// workers: the DA1 row and the `KNOWN_LIVE` spellings four at a time), and one settled worker
/// per `SETTLED` value on each of `dispatchStatus`, `outcome`, `terminalState`, `liveness`
/// (`60`..`9f`, past every recorded coordinator handle). Every one
/// watches the board; one human event; returns the sends after the lane went quiet.
async fn mailbox_world(tag: &str) -> (Daemon, Vec<String>, Vec<String>, Vec<String>) {
    let live = ["c0", "c1", "c2", "c3", "c4"];
    let settled: Vec<(String, usize, &str)> = (0..4)
        .flat_map(|f| {
            SETTLED
                .iter()
                .enumerate()
                .map(move |(i, v)| (format!("{:02x}", 0x60 + f * 16 + i), f, *v))
        })
        .collect();
    let mut terms: Vec<&str> = vec!["05"];
    terms.extend(live);
    terms.extend(settled.iter().map(|s| s.0.as_str()));
    let (d, s) = started(tag, &terms, |d| {
        let path = d.fixtures.join("orchestration.workerList.json");
        let mut list: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("workers")).expect("json");
        let tpl = list["workers"][0].clone();
        let row = |n: &str, ix: usize, f: Option<(usize, &str)>, l: [&str; 4]| {
            let mut w = tpl.clone();
            let ctx = format!("ctx_{ix:012x}");
            w["agentTerminalHandle"] = json!(handle(n));
            w["dispatchId"] = json!(ctx);
            w["projection"]["dispatchId"] = json!(ctx);
            w["projection"]["id"] = json!(ctx);
            let mut v = l;
            if let Some((f, s)) = f {
                v[f] = s;
            }
            w["dispatchStatus"] = json!(v[0]);
            w["projection"]["outcome"] = json!(v[1]);
            w["terminalState"] = json!(v[2]);
            w["projection"]["liveness"]["verdict"] = json!(v[3]);
            w
        };
        let mut rows = vec![row(
            "c0",
            1,
            None,
            ["ready", "in_progress", "ready", "live"],
        )];
        for (i, c) in KNOWN_LIVE.chunks(4).enumerate() {
            let mut v = ["dispatched", "in_progress", "active", "live"];
            v[..c.len()].copy_from_slice(c);
            rows.push(row(live[1 + i], 2 + i, None, v));
        }
        for (i, (n, f, v)) in settled.iter().enumerate() {
            rows.push(row(
                n,
                16 + i,
                Some((*f, v)),
                ["dispatched", "in_progress", "ready", "live"],
            ));
        }
        list["workers"] = json!(rows);
        std::fs::write(&path, list.to_string()).expect("workers");
    });
    for n in &terms {
        drain_as(&d, n, "board=set&", true).await;
    }
    d.clock.advance(1_000);
    create(&human(&d, &s), "b1", "task", "Rings the live ones").await;
    let want = 1 + live.len();
    settle(&d, want).await;
    let live_to: Vec<String> = live.iter().map(|n| handle(n)).collect();
    let settled_to: Vec<String> = settled.iter().map(|s| handle(&s.0)).collect();
    let sent = sends(&d);
    (d, sent, live_to, settled_to)
}

/// Addition (a): only `run:<id>` and live workers' bare handles get mail, each with the pinned
/// argv; nothing can settle a task, open a gate or reach a dispatch mailbox.
#[tokio::test(flavor = "current_thread")]
async fn doorbell_cannot_settle_gate_or_reopen() {
    let (_d, sent, live, _) = mailbox_world("bell-addition-a").await;
    assert_eq!(sent.len(), 1 + live.len(), "{sent:?}");
    for a in &sent {
        assert!(pinned(a), "not the pinned argv: {a}");
        assert!(
            to(a) == "run:run_ef4146b6df13" || live.iter().any(|h| h == to(a)),
            "send to {}",
            to(a)
        );
        for bad in [
            "worker_done",
            "question",
            "escalation",
            "decision_gate",
            "dispatch",
            "merge_ready",
            "handoff",
            "heartbeat",
            "--task-id",
            "--dispatch-id",
            "--run",
        ] {
            assert!(!a.contains(bad), "{bad} in {a}");
        }
    }
    assert!(
        sent.iter().any(|a| to(a) == "run:run_ef4146b6df13"),
        "{sent:?}"
    );
}

/// R2.4 (DA1): a worker settled on any of its four state fields is never rung; live ones are.
#[tokio::test(flavor = "current_thread")]
async fn inactive_worker_never_rung() {
    let (_d, sent, live, settled) = mailbox_world("bell-inactive").await;
    assert_eq!(settled.len(), 4 * SETTLED.len());
    for h in &settled {
        assert!(
            !sent.iter().any(|a| to(a) == h),
            "settled {h} rung: {sent:?}"
        );
    }
    for h in &live {
        assert_eq!(
            sent.iter().filter(|a| to(a) == h).count(),
            1,
            "live {h}: {sent:?}"
        );
    }
}

/// C4, R2.9: a command that owes returns at once; the send runs later, off the request path,
/// and a hung `orca` delays no command.
#[tokio::test(flavor = "current_thread")]
async fn command_returns_before_send() {
    let (d, s) = started("bell-c4", &[W], |d| {
        std::fs::write(
            d.orca_cli.with_file_name("fake-orca.cfg"),
            "sleep-ms 3000\n",
        )
        .expect("cfg");
    });
    let h = human(&d, &s);
    register(&d, W).await;
    // The bound is the 3 s send: a command that waited for it would take longer.
    let t = Instant::now();
    create(&h, "c1", "task", "Owes").await;
    assert!(
        t.elapsed() < Duration::from_millis(2500),
        "{:?}",
        t.elapsed()
    );
    assert!(sends(&d).is_empty(), "sent on the request path");
    ring(&d, 1, |_| true).await;
    // The child sleeps 3 s now; commands still answer at once.
    let t = Instant::now();
    create(&h, "c2", "task", "During the send").await;
    assert!(
        t.elapsed() < Duration::from_millis(2500),
        "{:?}",
        t.elapsed()
    );
}

/// R2.9: two keys due together are rung one after the other, never two children at once.
#[tokio::test(flavor = "current_thread")]
async fn one_child_at_a_time() {
    let (d, s) = started("bell-serial", &["a1", W], |d| {
        std::fs::write(d.orca_cli.with_file_name("fake-orca.cfg"), "sleep-ms 800\n").expect("cfg");
    });
    register(&d, "a1").await;
    register(&d, W).await;
    create(&human(&d, &s), "o1", "task", "Both owe").await;
    ring(&d, 1, |_| true).await;
    let first = Instant::now();
    until_sends(&d, 2).await;
    assert!(
        first.elapsed() >= Duration::from_millis(600),
        "second send started {:?} after the first",
        first.elapsed()
    );
}

/// R5.4: a completed drain ends the cycle; no re-ring follows. A later event opens a new cycle.
#[tokio::test(flavor = "current_thread")]
async fn drain_completes_cycle() {
    let (d, s) = started("bell-drain", &[W], |_| {});
    let h = human(&d, &s);
    register(&d, W).await;
    create(&h, "d1", "task", "Drained").await;
    settle(&d, 1).await;
    drain(&d, W).await;
    poke(&d, &s, 31 * MIN).await;
    poke(&d, &s, 31 * MIN).await;
    assert_eq!(sends(&d).len(), 1, "rang after the drain");
    create(&h, "d2", "task", "New cycle").await;
    settle(&d, 2).await;
}

/// R1-F4: a ring whose fold panics counts as a failed send: not repeated after the lane's
/// backoff, tried again after the 60 s spacing, then once more at the re-ring time.
#[tokio::test(flavor = "current_thread")]
async fn fold_panic_is_tried_again() {
    let (d, s) = started("bell-fold-panic", &[W], |d| ok_rules(d));
    register(&d, W).await;
    let core = d.running.as_ref().expect("up").core().expect("core");
    core.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .seam_panic_next_fold_bell();
    create(&human(&d, &s), "f1", "task", "Fold panics").await;
    settle(&d, 1).await;
    // Past the 1 s backoff: still the one send.
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert_eq!(sends(&d).len(), 1, "re-sent after the backoff");
    poke(&d, &s, MIN).await;
    until_sends(&d, 2).await;
    poke(&d, &s, 10 * MIN).await;
    assert_eq!(sends(&d).len(), 2, "re-sent before the re-ring time");
    poke(&d, &s, 20 * MIN).await;
    until_sends(&d, 3).await;
    poke(&d, &s, 31 * MIN).await;
    assert_eq!(sends(&d).len(), 3, "rang after the re-ring");
}

/// R6.2: a send (accepted) marks nothing delivered: the next drain prints every event.
#[tokio::test(flavor = "current_thread")]
async fn doorbell_marks_nothing_delivered() {
    let (d, s) = started("bell-nothing-delivered", &[W], |d| ok_rules(d));
    let h = human(&d, &s);
    register(&d, W).await;
    let id = create(&h, "n1", "task", "Still owed").await;
    settle(&d, 1).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let got = drain(&d, W).await;
    assert!(mentions(&got, &id), "{got:?}");
}

/// fake-orca answers every doorbell to `W` with the `ok` receipt (event counts 1..=64).
fn ok_rules(d: &Daemon) {
    let ok = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../pernix-orca/tests/fixtures/bell/ok.json");
    let mut cfg = String::new();
    for events in 1..=64 {
        let mut buf = String::new();
        let r = Ring {
            to: Mailbox::term(&handle(W)).expect("mailbox"),
            events,
        };
        let argv = bell::argv(&r, &mut buf).join(" ");
        writeln!(cfg, "{argv}\t{}\t0", ok.display()).expect("write");
    }
    std::fs::write(d.orca_cli.with_file_name("fake-orca.cfg"), cfg).expect("cfg");
}

/// Addition (b), R6.3: both sends of a cycle accepted and ignored, then silence; every event
/// replays on the next drain. (A failed send re-arms on the next event, R3-2.)
#[tokio::test(flavor = "current_thread")]
async fn ignored_cycle_replays_on_next_drain() {
    let (d, s) = started("bell-ignored", &[W], |d| ok_rules(d));
    let h = human(&d, &s);
    register(&d, W).await;
    let a = create(&h, "i1", "task", "Ignored one").await;
    settle(&d, 1).await;
    let b = create(&h, "i2", "task", "Ignored two").await;
    poke(&d, &s, 31 * MIN).await;
    until_sends(&d, 2).await;
    for _ in 0..2 {
        poke(&d, &s, 61 * MIN).await;
    }
    assert_eq!(sends(&d).len(), 2, "{:?}", sends(&d));
    let got = drain(&d, W).await;
    assert!(mentions(&got, &a) && mentions(&got, &b), "{got:?}");
}

/// Addition (b): item, board and spec-status bodies (`pernix spec status` reads `GET
/// /api/items/{id}`) are the same whether `orca` answers ok, fails, or is absent.
#[tokio::test(flavor = "current_thread")]
async fn views_independent_of_doorbell() {
    let mut bodies = Vec::new();
    for mode in ["ok", "failing", "absent"] {
        let (d, s) = started(&format!("bell-views-{mode}"), &[W], |d| match mode {
            "ok" => ok_rules(d),
            "absent" => std::fs::remove_file(&d.orca_cli).expect("rm fake orca"),
            _ => {}
        });
        let h = human(&d, &s);
        register(&d, W).await;
        let id = create(&h, "v1", "task", "Viewed").await;
        if mode == "absent" {
            d.clock.advance(SETTLE);
            until_failed_ring(&d, W).await;
            assert!(sends(&d).is_empty());
        } else {
            settle(&d, 1).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let item = h.get(&format!("/api/items/{id}")).await;
        let board = h.get("/api/board").await;
        assert_eq!((item.status, board.status), (200, 200));
        bodies.push((mode, item.body, board.body));
    }
    for (mode, item, board) in &bodies[1..] {
        assert_eq!(item, &bodies[0].1, "item body differs with orca {mode}");
        assert_eq!(board, &bodies[0].2, "board body differs with orca {mode}");
    }
}

/// R10.2: the harness's Orca child env finds no `orca` and its Opts name the scratch fake; a
/// configured path that is missing fails `not-found-exe` without a spawn or a fallback, on
/// every host (R2-F2).
#[test]
fn daemon_harness_resolves_no_orca() {
    let d = Daemon::new("bell-harness");
    support::assert_harness_resolves_no_orca(&d);
    let mut cfg = d.opts().engine.orca;
    let missing = d.scratch.root.join("no-orca");
    assert!(!missing.exists());
    cfg.orca_cli = Some(missing);
    let mut cli = bell::cli(&cfg);
    let r = Ring {
        to: Mailbox::term(&handle(W)).expect("mailbox"),
        events: 1,
    };
    assert_eq!(
        bell::ring(&mut cli, &r, &[]),
        bell::Outcome::Failed(bell::Code::NotFoundExe)
    );
    assert_eq!(cli.spawns, 0);
    assert!(sends(&d).is_empty());
}

/// R1.3 (verifier finding): a stream that ends with an unacked event rings with no other
/// event, arm or Orca change after it.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn stream_close_with_unacked_rings_without_other_events() {
    let (d, s) = started("bell-stream-close", &[W], |_| {});
    register(&d, W).await;
    let path = d.running.as_ref().expect("up").cli.clone();
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("cli.token");
    let io = tokio::net::UnixStream::connect(&path)
        .await
        .expect("connect cli");
    let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io))
        .await
        .expect("handshake");
    let conn = tokio::spawn(conn);
    let req = hyper::Request::get("/api/events")
        .header("host", "localhost")
        .header("x-pernix-token", token.trim())
        .header(
            "x-pernix-terminal",
            format!("{} tab-{W}:leaf-{W} wt-{W}", handle(W)),
        )
        .header("x-pernix-agent", "claude opus-5")
        .body(Empty::<Bytes>::new())
        .expect("request");
    let mut body = send.send_request(req).await.expect("send").into_body();
    let id = create(&human(&d, &s), "s1", "task", "Sent, never acked").await;
    let mut seen = String::new();
    let end = Instant::now() + Duration::from_secs(10);
    while !seen.contains(&id) {
        assert!(Instant::now() < end, "event not streamed: {seen}");
        let f = tokio::time::timeout(Duration::from_secs(2), body.frame()).await;
        if let Ok(Some(Ok(f))) = f {
            seen.push_str(&String::from_utf8_lossy(&f.into_data().unwrap_or_default()));
        }
    }
    assert!(sends(&d).is_empty(), "rang while streaming");
    drop(body);
    drop(send);
    conn.abort();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let s1 = settle(&d, 1).await;
    assert_eq!(to(&s1[0]), handle(W));
    assert!(mentions(&drain(&d, W).await, &id));
}

/// B1: a ring owed behind an empty job goes out within 2 s with no wake: the lane never sleeps
/// unbounded while a due time is past.
#[tokio::test(flavor = "current_thread")]
async fn owed_ring_behind_empty_job_needs_no_wake() {
    let (d, s) = started("bell-no-wake", &[W], |_| {});
    register(&d, W).await;
    create(&human(&d, &s), "n1", "task", "Owed, no wake").await;
    let core = d.running.as_ref().expect("up").core().expect("core");
    let lock = || {
        core.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    {
        let mut c = lock();
        c.watch_mut().mute_wake = true;
        c.watch_mut().skip_job = true;
    }
    d.clock.advance(SETTLE);
    let end = Instant::now() + Duration::from_secs(10);
    while lock().watch().skip_job {
        assert!(Instant::now() < end, "the lane never took the due ring");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let skipped = Instant::now();
    while sends(&d).is_empty() {
        assert!(
            skipped.elapsed() < Duration::from_secs(2),
            "owed ring not sent within 2 s of the empty job"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(to(&sends(&d)[0]), handle(W));
}

const CHILD_ENV: &str = "PNX_TEST_BELL_CHILD";

/// DA2 scenario, run by [`lane_survives_job_panic`] in a child process so the daemon log is its
/// stderr: the lane's next `bell_job` panics; the ring still goes out after the backoff.
#[tokio::test(flavor = "current_thread")]
async fn bell_panic_child() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    let (d, s) = started("bell-panic-child", &[W], |_| {});
    register(&d, W).await;
    let core = d.running.as_ref().expect("up").core().expect("core");
    core.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .seam_panic_next_bell_job();
    create(&human(&d, &s), "p1", "task", "After a panic").await;
    let s1 = settle(&d, 1).await;
    assert_eq!(to(&s1[0]), handle(W));
}

/// DA2: a panicking lane step logs one line, backs off, and rings anyway.
#[cfg(unix)]
#[test]
fn lane_survives_job_panic() {
    let mut child = std::process::Command::new(std::env::current_exe().expect("test exe"));
    child
        .args([
            "bell_panic_child",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, "1")
        .env_remove("CLAUDE_CONFIG_DIR");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("ORCA_") {
            child.env_remove(k);
        }
    }
    let o = child.output().expect("child test");
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.status.success(), "bell_panic_child: {out}");
    assert!(
        out.contains("1 passed"),
        "bell_panic_child did not run: {out}"
    );
    let lines: Vec<&str> = out
        .lines()
        .filter(|l| l.contains("pernixd: doorbell lane panicked"))
        .collect();
    assert_eq!(
        lines,
        ["pernixd: doorbell lane panicked; retry in 1 s"],
        "{out}"
    );
}

/// A scripted agent chain: `pernix` and `claude` hold `n`'s handle under hidden shells, and the
/// `claude` process starts at `start`.
#[cfg(unix)]
fn agent_chain(n: &str, start: u64) -> Vec<Hop> {
    let env = || {
        Some(ExecEnv {
            handle: Some(handle(n).into()),
            pane: None,
            launch: false,
        })
    };
    let shell = || Hop {
        image: "zsh",
        env: None,
        path: None,
        start: 1,
    };
    vec![
        Hop {
            image: "pernix",
            env: env(),
            path: None,
            start: 1,
        },
        shell(),
        Hop {
            image: "claude",
            env: env(),
            path: None,
            start,
        },
        shell(),
    ]
}

/// R4.2, R4.6: a watcher whose handle changed is rung at its new handle with no command from it.
/// Once its process is gone from the chain, the next agent in the pane is rung and it is not.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn changed_agent_is_rung_at_its_new_handle() {
    let c = chain(agent_chain(W, 1));
    let (d, s) = started("bell-changed", &[W, "b2"], |d| {
        d.procs = Some(Arc::clone(&c) as _);
    });
    d.clock.advance(2_000);
    register(&d, W).await;
    new_handle(&d, W, "d4").await;
    create(&human(&d, &s), "b1", "task", "Rings the watcher").await;
    let sent = settle_by(&d, 1, |a| to(a) == handle("d4")).await;
    assert_eq!(to(&sent[0]), handle("d4"));
    // W's watcher is answered and past the 60 s spacing, so only its process decides. The
    // agent of W is gone from the chain; b2 is an agent in its own pane.
    drain_as(&d, W, "", true).await;
    d.clock.advance(61_000);
    c.set(agent_chain("b2", 5));
    d.clock.advance(2_000);
    register(&d, "b2").await;
    let rung_d4 = |s: &[String]| s.iter().filter(|a| to(a) == handle("d4")).count();
    let before = rung_d4(&sends(&d));
    create(&human(&d, &s), "b2", "task", "Rings the later agent").await;
    let sent = settle_by(&d, 1, |a| to(a) == handle("b2")).await;
    assert_eq!(to(&sent[0]), handle("b2"));
    assert_eq!(rung_d4(&sends(&d)), before, "replaced watcher rung");
}
