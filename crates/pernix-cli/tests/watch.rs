//! `pernix watch` end to end (design "Testing Strategy" > Integration): the binary against an
//! in-process daemon, fake Orca runtime and `fake-tool` personas on a scratch `PATH`. The test
//! clock is frozen, so Orca reads happen only on `read-now` and every event shares one time.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::support::Daemon;
use common::support::world::{self as sw, fixture, handle};
use common::{Watcher, claim_env, env_ref, expect, pernix, world};
use pernix_api::watch::AckAt;
use pernix_model::wire::WatchLine;
use serde_json::{Value, json};

const A: &str = "a1";
const B: &str = "b2";
const C: &str = "c3";
const QUIET: Duration = Duration::from_millis(1500);

// ---- helpers ----

fn json_out(d: &Daemon, fakes: &Path, env: &[(&str, &str)], args: &[&str]) -> Value {
    let mut a = vec!["--json"];
    a.extend_from_slice(args);
    let out = expect(d, fakes, env, &a, 0);
    serde_json::from_str(&out).expect("json")
}

/// `--json <args>` as terminal `who` (`None` = human).
fn run(d: &Daemon, fakes: &Path, who: Option<&str>, args: &[&str]) -> Value {
    let env = who.map(claim_env).unwrap_or_default();
    json_out(d, fakes, &env_ref(&env), args)
}

fn create(d: &Daemon, fakes: &Path, who: Option<&str>, title: &str) -> String {
    let v = run(
        d,
        fakes,
        who,
        &[
            "item",
            "create",
            "--type",
            "task",
            "--title",
            title,
            "--project",
            "proj",
            "--repo",
            "r1",
        ],
    );
    v["item"].as_str().expect("item id").to_owned()
}

fn open_thread(d: &Daemon, fakes: &Path, who: Option<&str>, it: &str, body: &str) -> String {
    let v = run(d, fakes, who, &["thread", "open", it, "--body", body]);
    v["itemView"]["threads"]
        .as_array()
        .and_then(|a| a.last())
        .and_then(|t| t["id"].as_str())
        .expect("thread id")
        .to_owned()
}

fn reply(d: &Daemon, fakes: &Path, who: Option<&str>, it: &str, th: &str, body: &str) {
    run(d, fakes, who, &["thread", "reply", it, th, "--body", body]);
}

fn file(d: &Daemon, name: &str, body: &[u8]) -> String {
    let dir = d.scratch.root.join("files");
    std::fs::create_dir_all(&dir).expect("files dir");
    let p = dir.join(name);
    std::fs::write(&p, body).expect("write file");
    p.to_str().expect("utf-8 path").to_owned()
}

/// Claim env for an arbitrary terminal row.
fn term_env(h: &str, pane: &str, wt: &str) -> Vec<(&'static str, String)> {
    vec![
        ("ORCA_TERMINAL_HANDLE", h.to_owned()),
        ("ORCA_PANE_KEY", pane.to_owned()),
        ("ORCA_WORKTREE_ID", wt.to_owned()),
        ("PERNIX_AGENT", "claude".into()),
        ("PERNIX_MODEL", "opus-5".into()),
    ]
}

/// Terminal rows `(handle, tab, leaf, pty, worktree)` into the fake runtime's fixture.
fn set_terms(d: &Daemon, rows: &[(&str, &str, &str, &str, &str)]) {
    let mut list = fixture("terminal.list.json");
    let template = list["terminals"][0].clone();
    let rows: Vec<Value> = rows
        .iter()
        .map(|(h, tab, leaf, pty, wt)| {
            let mut t = template.clone();
            t["handle"] = json!(h);
            t["tabId"] = json!(tab);
            t["leafId"] = json!(leaf);
            t["ptyId"] = json!(pty);
            t["worktreeId"] = json!(wt);
            t
        })
        .collect();
    list["terminals"] = json!(rows);
    std::fs::write(d.fixtures.join("terminal.list.json"), list.to_string()).expect("terms");
}

/// Queues an Orca read and gives the reader and the watch task time to apply it. `read-now` is
/// accepted at most once per 2 s of the (frozen) monotonic clock, so the clock moves first.
fn read_now(d: &Daemon, fakes: &Path) {
    d.clock.advance(2_500);
    expect(d, fakes, &[], &["orca", "read-now"], 0);
    std::thread::sleep(Duration::from_millis(800));
}

/// Lets a watcher arm before a "nothing printed" check.
fn settle() {
    std::thread::sleep(Duration::from_millis(800));
}

/// `<item> <kind> <key>/<group>` of an event line.
fn ident(l: &str) -> String {
    l.split(' ').take(3).collect::<Vec<_>>().join(" ")
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

#[cfg(unix)]
const SIGKILL: i32 = 9;
#[cfg(unix)]
const SIGTERM: i32 = 15;

/// `fake-tool` `agy` persona that answers after 30 s: the watch has written its burst and waits
/// on the send, before the ack, so a SIGKILL from the test lands between write and ack.
#[cfg(unix)]
fn slow_agy(dir: &Path) {
    common::fakes(dir, &["agy"]);
    std::fs::write(
        dir.join("agy.script"),
        "agentapi send-message\t0\t\t30000\n",
    )
    .expect("script");
}

/// Reads the burst a `slow_agy` watch wrote, then SIGKILLs it before its ack.
#[cfg(unix)]
fn kill_after_write(w: &mut common::Watcher, fakes: &Path) -> Vec<String> {
    let first = w.quiet(QUIET);
    assert!(!common::calls(fakes).is_empty(), "agy send started");
    let st = w.signal(SIGKILL);
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&st),
        Some(SIGKILL)
    );
    first
}

// ---- usage, help, verification ----

#[test]
fn help_prints_synopsis_tables_and_drain() {
    let (d, fakes) = world("watch-help", &[]);
    let out = expect(&d, &fakes, &[], &["watch", "--help"], 0);
    assert!(out.starts_with("pernix watch [--item <id>]..."), "{out}");
    assert!(out.contains("[--drain] [--json] [--agy]"), "{out}");
    assert!(out.contains("pernix: caught up"), "{out}");
    assert!(!out.contains("mail"), "{out}");
}

#[test]
fn usage_errors_exit_2_before_connecting() {
    let (d, fakes) = world("watch-usage", &[]);
    for (args, env) in [
        (&["watch", "--mail"][..], vec![]),
        (&["watch", "--mail-types", "status"][..], vec![]),
        (&["watch", "--drain", "--drain"][..], vec![]),
        (
            &["watch", "--drain", "--agy"][..],
            vec![("ANTIGRAVITY_CONVERSATION_ID", "conv-1")],
        ),
        (&["watch", "--item", "it_x"][..], vec![]),
        (&["watch", "--project", "proj"][..], vec![]),
        (&["watch", "--agy"][..], vec![]),
        (
            &["watch", "--agy"][..],
            vec![("ANTIGRAVITY_CONVERSATION_ID", "bad id!")],
        ),
    ] {
        let o = pernix(&d, &fakes, args, &env);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert_eq!(o.stdout, b"", "{args:?}");
    }
}

#[test]
fn unverified_claim_prints_state_and_exits_13() {
    let (d, fakes) = world("watch-unverified", &[A]);
    let env = claim_env(C); // no such terminal
    let o = pernix(&d, &fakes, &["watch"], &env_ref(&env));
    assert_eq!(o.status.code(), Some(13));
    let out = String::from_utf8(o.stdout).expect("utf-8");
    assert!(out.starts_with("pernix: not verified: "), "{out}");
}

// ---- self-exclusion, auto-watch, subscriptions ----

#[test]
fn self_exclusion_own_command_subagent_and_ui_human() {
    let mut d = Daemon::new("watch-self");
    d.procs = Some(common::support::outside_peer());
    sw::one_repo(&d, "alice", &[A, B]);
    let session = sw::seed_session(&d);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes");

    let it = create(&d, &fakes, Some(A), "Self");
    let ea = claim_env(A);
    let wa = Watcher::spawn(&d, &fakes, &[], &env_ref(&ea));
    let wh = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    // Agent A's own post, then a subagent in the same terminal (same handle, other agent name).
    let th = open_thread(&d, &fakes, Some(A), &it, "own");
    let mut sub = claim_env(A);
    sub[3].1 = "opencode".into();
    json_out(
        &d,
        &fakes,
        &env_ref(&sub),
        &["thread", "reply", &it, &th, "--body", "sub"],
    );
    // Human through the UI: self for the human watch, delivered to A.
    let rt = rt();
    let body = json!({"kind": "open-thread", "body": "ui", "needsReply": false, "images": [], "cites": []});
    let r = rt.block_on(sw::cmd(&sw::human(&d, &session), &it, "ui-1", &body));
    assert_eq!(r.status, 200, "{}", sw::text(&r));

    let a_lines = wa.quiet(QUIET);
    assert_eq!(a_lines.len(), 1, "{a_lines:?}");
    assert!(a_lines[0].contains(" by=human "), "{a_lines:?}");
    let h_lines = wh.quiet(QUIET);
    // Created and A's two posts; the UI thread is the human's own.
    assert!(
        h_lines.iter().all(|l| !l.contains(" by=human ")),
        "{h_lines:?}"
    );
    assert_eq!(h_lines.len(), 3, "{h_lines:?}");
}

#[test]
fn auto_watch_create_command_attach_assignment_and_q1_post() {
    let (d, fakes) = world("watch-auto", &[A, B]);
    let ea = claim_env(A);
    // Create by A.
    let x = create(&d, &fakes, Some(A), "Mine");
    // One command by A on a human item.
    let y = create(&d, &fakes, None, "Commanded");
    open_thread(&d, &fakes, Some(A), &y, "a command");
    // Upload + attach by A.
    let z = create(&d, &fakes, None, "Attached");
    let f = file(&d, "plan.md", b"one\ntwo\n");
    run(&d, &fakes, Some(A), &["item", "attach", &z, &f]);
    // Assignment by the human to B; then a human post (Q1: current assignee).
    let s = create(&d, &fakes, None, "Assigned");
    let desc = file(&d, "desc.md", b"d");
    run(
        &d,
        &fakes,
        None,
        &["item", "edit", &s, "--description-file", &desc],
    );
    run(
        &d,
        &fakes,
        None,
        &[
            "item", "edit", &s, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    run(&d, &fakes, None, &["item", "qa", &s, "yes"]);
    run(&d, &fakes, None, &["item", "move", &s, "--to", "planned"]);
    let hb = handle(B);
    run(
        &d,
        &fakes,
        None,
        &[
            "item",
            "start",
            &s,
            "--dispatch",
            "ctx_00000000000b",
            "--task",
            "task_00000000000b",
            "--worktree",
            "/wt/b2",
            "--handle",
            &hb,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    let wa = Watcher::spawn(&d, &fakes, &[], &env_ref(&ea));
    let eb = claim_env(B);
    let wb = Watcher::spawn(&d, &fakes, &[], &env_ref(&eb));
    settle();
    for it in [&x, &y, &z] {
        open_thread(&d, &fakes, None, it, "ping");
    }
    open_thread(&d, &fakes, None, &s, "assignee?");
    let a = wa.quiet(QUIET);
    for it in [&x, &y, &z] {
        assert!(
            a.iter()
                .any(|l| l.starts_with(&format!("{it} thread-open "))),
            "{it}: {a:?}"
        );
    }
    assert!(!a.iter().any(|l| l.starts_with(&s)), "{a:?}");
    let b = wb.quiet(QUIET);
    assert!(
        b.iter()
            .any(|l| l.starts_with(&format!("{s} thread-open "))),
        "{b:?}"
    );
}

#[test]
fn thread_and_board_subscriptions_and_start_time() {
    let (d, fakes) = world("watch-subs", &[A]);
    let it = create(&d, &fakes, None, "Threads");
    let t1 = open_thread(&d, &fakes, None, &it, "one");
    let t2 = open_thread(&d, &fakes, None, &it, "two");
    let ea = claim_env(A);
    // Thread only: start after the openings, so they are not replayed.
    d.clock.advance(1_000);
    let wt = Watcher::spawn(
        &d,
        &fakes,
        &["--thread", &format!("{it}:{t1}")],
        &env_ref(&ea),
    );
    settle();
    d.clock.advance(1_000);
    reply(&d, &fakes, None, &it, &t2, "other thread");
    reply(&d, &fakes, None, &it, &t1, "this thread");
    let l = wt.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(
        l[0].contains(" thread-post ") && l[0].contains(&format!(" th={t1} ")),
        "{l:?}"
    );
    drop(wt);

    // Board query: a created item under it prints; another project does not.
    let eb = claim_env(A);
    d.clock.advance(1_000);
    let wb = Watcher::spawn(&d, &fakes, &["--board", "--project", "proj"], &env_ref(&eb));
    settle();
    d.clock.advance(1_000);
    let n = create(&d, &fakes, None, "New on board");
    let o = run(
        &d,
        &fakes,
        None,
        &[
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "Elsewhere",
            "--project",
            "other",
            "--repo",
            "r1",
        ],
    );
    let other = o["item"].as_str().expect("id").to_owned();
    let l = wb.quiet(QUIET);
    assert!(
        l.iter().any(|x| x.starts_with(&format!("{n} created "))),
        "{l:?}"
    );
    assert!(!l.iter().any(|x| x.starts_with(&other)), "{l:?}");
    // Earlier history of the watched items (before the board start) is not replayed.
    assert!(!l.iter().any(|x| x.starts_with(&it)), "{l:?}");
}

// ---- replay and acks ----

#[cfg(unix)]
#[test]
fn replay_after_sigkill_repeats_same_identity_sigterm_does_not() {
    let (d, fakes) = world("watch-replay", &[A]);
    let it = create(&d, &fakes, None, "Replay");
    open_thread(&d, &fakes, Some(A), &it, "first");
    // SIGKILL between write and ack (the agy hook kills the watch after its stdout write).
    let kfakes = d.scratch.root.join("kfakes");
    std::fs::create_dir_all(&kfakes).expect("kfakes");
    slow_agy(&kfakes);
    let mut w = Watcher::spawn(
        &d,
        &kfakes,
        &["--item", &it, "--agy"],
        &[("ANTIGRAVITY_CONVERSATION_ID", "conv-1")],
    );
    let first = kill_after_write(&mut w, &kfakes);
    assert!(!first.is_empty());
    // Re-arm: the same identities again.
    let mut w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    let again: Vec<String> = (0..first.len()).map(|_| w.expect("replay")).collect();
    assert_eq!(
        again.iter().map(|l| ident(l)).collect::<Vec<_>>(),
        first.iter().map(|l| ident(l)).collect::<Vec<_>>()
    );
    // SIGTERM sends the acks: no repeat after it, nor after a daemon restart.
    assert_eq!(w.signal(SIGTERM).code(), Some(143));
    let e = w.stderr();
    assert!(!e.contains("internal"), "{e}");
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
    drop(w);
    let mut d = d;
    d.stop();
    d.start();
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
}

/// R2-F2: SIGTERM mid `--agy` flush acks only the lines whose send finished (R5.3); the
/// written but unsent rest stays unacked and a re-arm replays it.
#[cfg(unix)]
#[test]
fn sigterm_mid_agy_flush_acks_only_sent_lines_and_replays_the_rest() {
    let (d, fakes) = world("watch-agy-stop", &[A]);
    let it = create(&d, &fakes, None, "AgyStop");
    let th = open_thread(&d, &fakes, Some(A), &it, "one");
    reply(&d, &fakes, Some(A), &it, &th, "two");
    reply(&d, &fakes, Some(A), &it, &th, "three");
    let kfakes = d.scratch.root.join("kfakes");
    common::fakes(&kfakes, &["agy"]);
    std::fs::write(
        kfakes.join("agy.script"),
        "agentapi send-message\t0\t\t2000\n",
    )
    .expect("script");
    let mut w = Watcher::spawn(
        &d,
        &kfakes,
        &["--item", &it, "--agy"],
        &[("ANTIGRAVITY_CONVERSATION_ID", "conv-1")],
    );
    let first = w.quiet(QUIET);
    assert!(first.len() >= 3, "{first:?}");
    assert_eq!(w.signal(SIGTERM).code(), Some(143));
    // Every started send ran to its end (spawn waits for the child).
    let sent = common::calls(&kfakes).len();
    assert!(sent >= 1 && sent < first.len(), "{sent} of {}", first.len());
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    let again: Vec<String> = w.quiet(QUIET).iter().map(|l| ident(l)).collect();
    let rest: Vec<String> = first[sent..].iter().map(|l| ident(l)).collect();
    assert_eq!(again, rest);
}

#[cfg(unix)]
#[test]
fn daemon_restart_replays_unacked_only() {
    let (mut d, fakes) = world("watch-restart", &[A]);
    let it = create(&d, &fakes, None, "Restart");
    open_thread(&d, &fakes, Some(A), &it, "acked");
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    let acked: Vec<String> = w.quiet(QUIET);
    drop(w);
    open_thread(&d, &fakes, Some(A), &it, "unacked");
    let kfakes = d.scratch.root.join("kfakes");
    std::fs::create_dir_all(&kfakes).expect("kfakes");
    slow_agy(&kfakes);
    let mut w = Watcher::spawn(
        &d,
        &kfakes,
        &["--item", &it, "--agy"],
        &[("ANTIGRAVITY_CONVERSATION_ID", "conv-1")],
    );
    let unacked = kill_after_write(&mut w, &kfakes);
    assert_eq!(unacked.len(), 1, "{unacked:?}");
    d.stop();
    d.start();
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    let l = w.quiet(QUIET);
    assert_eq!(l, unacked, "acked before: {acked:?}");
}

#[test]
fn stream_drop_reconnects_without_repeat_and_state_lines() {
    let (mut d, fakes) = world("watch-drop", &[A]);
    let it = create(&d, &fakes, None, "Drop");
    open_thread(&d, &fakes, Some(A), &it, "before");
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    let before = w.quiet(QUIET);
    assert_eq!(before.len(), 1, "{before:?}");
    d.stop();
    assert_eq!(
        w.expect("unavailable"),
        "pernix: daemon unavailable: stream closed"
    );
    d.start();
    assert_eq!(w.expect("ok"), "pernix: daemon ok");
    open_thread(&d, &fakes, Some(A), &it, "after");
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(
        l[0].contains(" thread-open ") && ident(&l[0]) != ident(&before[0]),
        "{l:?}"
    );
}

#[test]
fn ack_lost_after_journal_before_204_is_resent_and_never_doubles() {
    let mut d = Daemon::new("watch-acklost");
    d.procs = Some(common::support::outside_peer());
    let stall = Arc::new(AtomicBool::new(false));
    let s = Arc::clone(&stall);
    d.ack_hook = Some(Arc::new(move |at| {
        at == AckAt::Journaled && s.load(Ordering::SeqCst)
    }));
    sw::one_repo(&d, "alice", &[A]);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes");
    let it = create(&d, &fakes, None, "Ack");
    stall.store(true, Ordering::SeqCst);
    let w = Watcher::spawn(&d, &fakes, &["--item", &it, "--timeout", "60"], &[]);
    open_thread(&d, &fakes, Some(A), &it, "one");
    let one = w.expect("one");
    settle();
    // The ack is journaled, its 204 never comes: the daemon "dies" here.
    d.stop();
    stall.store(false, Ordering::SeqCst);
    d.start();
    let l = w.quiet(Duration::from_secs(6));
    assert!(!l.contains(&one), "{l:?}");
    open_thread(&d, &fakes, Some(A), &it, "two");
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    drop(w);
    // A new CLI process: nothing repeats, nothing is missing.
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
}

/// F25: the daemon dies before journaling the ack. The CLI resends it (404 on the new daemon),
/// the event replays on re-arm, the dedupe ring keeps it off stdout and acks it again.
#[test]
fn ack_lost_before_journal_replays_into_the_ring_and_never_doubles() {
    let mut d = Daemon::new("watch-acklost-pre");
    d.procs = Some(common::support::outside_peer());
    let stall = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (s, n) = (Arc::clone(&stall), Arc::clone(&seen));
    d.ack_hook = Some(Arc::new(move |at| {
        if at == AckAt::Received {
            n.fetch_add(1, Ordering::SeqCst);
        }
        at == AckAt::Received && s.load(Ordering::SeqCst)
    }));
    sw::one_repo(&d, "alice", &[A]);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes");
    let it = create(&d, &fakes, None, "AckPre");
    stall.store(true, Ordering::SeqCst);
    let w = Watcher::spawn(&d, &fakes, &["--item", &it, "--timeout", "60"], &[]);
    open_thread(&d, &fakes, Some(A), &it, "one");
    let one = w.expect("one");
    settle();
    assert_eq!(seen.load(Ordering::SeqCst), 1, "the ack reached the daemon");
    // Nothing journaled: the daemon dies holding the ack.
    d.stop();
    stall.store(false, Ordering::SeqCst);
    d.start();
    let l = w.quiet(Duration::from_secs(6));
    assert!(!l.contains(&one), "replay printed again: {l:?}");
    // Resend of the held batch, then the ack of the replayed (suppressed) identity.
    assert!(
        seen.load(Ordering::SeqCst) >= 3,
        "{}",
        seen.load(Ordering::SeqCst)
    );
    drop(w);
    // A new CLI process has no ring: an unacked replay would print here.
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
}

// ---- keys ----

#[test]
fn handle_churn_keeps_key_and_reuse_by_other_pane_is_new_key() {
    let (d, fakes) = world("watch-churn", &[A]);
    let (h1, h2) = (handle(A), handle("d4"));
    let it = create(&d, &fakes, Some(A), "Churn");
    open_thread(&d, &fakes, Some(A), &it, "by old handle");
    let th = open_thread(&d, &fakes, None, &it, "human one");
    let e1 = claim_env(A);
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e1));
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    drop(w);
    // Same pane key and pty, new handle.
    set_terms(&d, &[(&h2, "tab-a1", "leaf-a1", "wt-a1@@0", "wt-a1")]);
    read_now(&d, &fakes);
    let e2 = term_env(&h2, "tab-a1:leaf-a1", "wt-a1");
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e2));
    reply(&d, &fakes, None, &it, &th, "human two");
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(
        l[0].contains(" thread-post ") && l[0].contains(" by=human "),
        "{l:?}"
    );
    drop(w);
    // The old handle on another pane: a separate key with no subscriptions.
    set_terms(&d, &[(&h1, "tab-zz", "leaf-zz", "pty-zz", "wt-zz")]);
    read_now(&d, &fakes);
    let e3 = term_env(&h1, "tab-zz:leaf-zz", "wt-zz");
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e3));
    settle();
    reply(&d, &fakes, None, &it, &th, "human three");
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
}

/// F3: after handle churn on the same pane, the running watch still sends its old claim; its
/// acks are accepted (pane re-verification), so a re-arm from the new handle repeats nothing.
#[cfg(unix)]
#[test]
fn acks_after_handle_churn_on_the_same_pane_are_accepted() {
    let (d, fakes) = world("watch-churn-ack", &[A]);
    let h2 = handle("d4");
    let it = create(&d, &fakes, Some(A), "ChurnAck");
    let th = open_thread(&d, &fakes, None, &it, "human zero");
    let e1 = claim_env(A);
    let mut w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e1));
    assert_eq!(w.quiet(QUIET).len(), 1);
    set_terms(&d, &[(&h2, "tab-a1", "leaf-a1", "wt-a1@@0", "wt-a1")]);
    read_now(&d, &fakes);
    for i in 0..3 {
        reply(&d, &fakes, None, &it, &th, &format!("after churn {i}"));
    }
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 3, "{l:?}");
    assert_eq!(w.signal(SIGTERM).code(), Some(143));
    let e2 = term_env(&h2, "tab-a1:leaf-a1", "wt-a1");
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e2));
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
}

#[test]
fn second_watch_of_a_key_replaces_the_first_with_exit_6() {
    let (d, fakes) = world("watch-replaced", &[A]);
    let ea = claim_env(A);
    let mut w1 = Watcher::spawn(&d, &fakes, &[], &env_ref(&ea));
    settle();
    let _w2 = Watcher::spawn(&d, &fakes, &[], &env_ref(&ea));
    assert_eq!(w1.expect("replaced"), "pernix: replaced by another watch");
    assert_eq!(w1.wait().code(), Some(6));
}

#[test]
fn draft_notes_never_print_changes_requested_has_read_command() {
    let (d, fakes) = world("watch-notes", &[A]);
    let it = create(&d, &fakes, Some(A), "Notes");
    let plan = file(&d, "plan.md", b"one\ntwo\n");
    run(&d, &fakes, Some(A), &["item", "attach", &it, &plan]);
    let ea = claim_env(A);
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&ea));
    settle();
    let body = file(&d, "n.md", b"fix this");
    run(
        &d,
        &fakes,
        None,
        &[
            "item",
            "note",
            &it,
            "plan.md",
            "--lines",
            "1-2",
            "--body-file",
            &body,
        ],
    );
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
    run(
        &d,
        &fakes,
        None,
        &["item", "request-changes", &it, "plan.md"],
    );
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(
        l[0].starts_with(&format!("{it} changes-requested ")),
        "{l:?}"
    );
    assert!(
        l[0].ends_with(&format!(" | read: pernix item notes {it} plan.md")),
        "{l:?}"
    );
}

#[test]
fn orphaned_key_reports_resumed_once() {
    let (mut d, fakes) = world("watch-orphan", &[A]);
    let x = create(&d, &fakes, None, "Orphan X");
    let y = create(&d, &fakes, None, "Orphan Y");
    let e1 = claim_env(A);
    let w = Watcher::spawn(&d, &fakes, &["--item", &x, "--item", &y], &env_ref(&e1));
    w.quiet(QUIET);
    drop(w);
    // Host restart: T1 gone, T2 in the same worktree with new pane, pty and handle.
    let h2 = handle(C);
    set_terms(&d, &[(&h2, "tab-c3", "leaf-c3", "pty-c3", "wt-a1")]);
    read_now(&d, &fakes);
    open_thread(&d, &fakes, None, &x, "while away x");
    open_thread(&d, &fakes, None, &y, "while away y");
    let e2 = term_env(&h2, "tab-c3:leaf-c3", "wt-a1");
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e2));
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    let (a, b) = if x < y { (&x, &y) } else { (&y, &x) };
    assert!(
        l[0].starts_with("pernix: resumed under a new watcher key; the previous key for this worktree (last used ")
            && l[0].contains(") watched 2 items, 0 threads; changes after ")
            && l[0].ends_with(&format!(
                "were not replayed: check them with pernix item show <id> ({a} {b})"
            )),
        "{l:?}"
    );
    drop(w);
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e2));
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
    drop(w);
    d.stop();
    d.start();
    read_now(&d, &fakes);
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&e2));
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
}

// ---- gate C2: arm during writes ----

#[test]
fn board_arm_during_writes_prints_each_post_once() {
    let (d, fakes) = world("watch-arm300", &[A, B]);
    let rt = rt();
    let b = sw::agent(&d, B);
    let items: Vec<String> = rt.block_on(async {
        let mut v = Vec::new();
        for i in 0..300 {
            v.push(sw::create(&b, &format!("c{i}"), "task", &format!("Item {i}")).await);
        }
        v
    });
    let w = Watcher::spawn(&d, &fakes, &["--board"], &[]);
    let a = sw::agent(&d, A);
    let newest = rt.block_on(async {
        let post = |k: &str| json!({"kind": "open-thread", "body": k, "needsReply": false, "images": [], "cites": []});
        for (i, ix) in [0usize, 150, 299].iter().enumerate() {
            let r = sw::cmd(&a, &items[*ix], &format!("p{i}"), &post(&format!("post {ix}"))).await;
            assert_eq!(r.status, 200, "{}", sw::text(&r));
        }
        let n = sw::create(&a, "c-new", "task", "New").await;
        let r = sw::cmd(&a, &n, "p-new", &post("post new")).await;
        assert_eq!(r.status, 200, "{}", sw::text(&r));
        n
    });
    let mut lines = Vec::new();
    while let Some(l) = w.line(Duration::from_secs(5)) {
        lines.push(l);
    }
    for it in [&items[0], &items[150], &items[299], &newest] {
        let n = lines
            .iter()
            .filter(|l| l.starts_with(&format!("{it} thread-open ")))
            .count();
        assert_eq!(n, 1, "{it}: {n} thread-open lines");
    }
    let created = lines.iter().filter(|l| l.contains(" created ")).count();
    assert_eq!(created, 301, "created lines");
    let mut ids: Vec<String> = lines.iter().map(|l| ident(l)).collect();
    ids.sort();
    let all = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), all, "a line printed twice");
}

// ---- --drain (doorbell R5, R6.5) ----

/// `pernix watch --drain <args>`: exit code and stdout lines.
fn drain(d: &Daemon, fakes: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, Vec<String>) {
    let mut a = vec!["watch", "--drain"];
    a.extend_from_slice(args);
    let o = pernix(d, fakes, &a, env);
    let out = String::from_utf8(o.stdout).expect("utf-8");
    (
        o.status.code().unwrap_or(-1),
        out.lines().map(str::to_owned).collect(),
    )
}

const CAUGHT_UP: &str = "pernix: caught up";

/// R5.1: a drain delivers what a re-arm would (replay, then only what is new), acks it, and
/// shares the delivered set with the key's streams.
#[test]
fn drain_replays_like_rearm() {
    let (d, fakes) = world("watch-drain-rearm", &[A]);
    let ea = claim_env(A);
    let it = create(&d, &fakes, None, "Drain");
    let (code, l) = drain(&d, &fakes, &["--item", &it], &env_ref(&ea));
    assert_eq!(code, 0, "{l:?}");
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(l[0].starts_with(&format!("{it} created ")), "{l:?}");
    assert_eq!(l[1], CAUGHT_UP);
    open_thread(&d, &fakes, None, &it, "new");
    let (code, l) = drain(&d, &fakes, &[], &env_ref(&ea));
    assert_eq!(code, 0, "{l:?}");
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(l[0].starts_with(&format!("{it} thread-open ")), "{l:?}");
    assert_eq!(l[1], CAUGHT_UP);
    // A stream of the same key re-arms on the same delivered set: nothing repeats.
    let w = Watcher::spawn(&d, &fakes, &[], &env_ref(&ea));
    assert_eq!(w.quiet(QUIET), Vec::<String>::new());
    drop(w);
    assert_eq!(
        drain(&d, &fakes, &[], &env_ref(&ea)),
        (0, vec![CAUGHT_UP.to_owned()])
    );
}

/// R5.1: board flags on a drain set the stored query like on a stream.
#[test]
fn drain_with_board_flags_sets_query() {
    let (d, fakes) = world("watch-drain-board", &[A]);
    let ea = claim_env(A);
    let (code, l) = drain(&d, &fakes, &["--board", "--project", "proj"], &env_ref(&ea));
    assert_eq!((code, l), (0, vec![CAUGHT_UP.to_owned()]));
    d.clock.advance(1_000);
    let n = create(&d, &fakes, None, "On board");
    let (code, l) = drain(&d, &fakes, &[], &env_ref(&ea));
    assert_eq!(code, 0, "{l:?}");
    assert!(l[0].starts_with(&format!("{n} created ")), "{l:?}");
    assert_eq!(l.last().map(String::as_str), Some(CAUGHT_UP));
    let (code, l) = drain(&d, &fakes, &["--no-board"], &env_ref(&ea));
    assert_eq!((code, l), (0, vec![CAUGHT_UP.to_owned()]));
    create(&d, &fakes, None, "After clear");
    assert_eq!(
        drain(&d, &fakes, &[], &env_ref(&ea)),
        (0, vec![CAUGHT_UP.to_owned()])
    );
}

/// R5.1: `--json` drain lines decode to `WatchLine`; the last is the caught-up state.
#[test]
fn drain_json_lines() {
    let (d, fakes) = world("watch-drain-json", &[A]);
    let it = create(&d, &fakes, None, "Json drain");
    open_thread(&d, &fakes, Some(A), &it, "esc \"q\"");
    let (code, l) = drain(&d, &fakes, &["--item", &it, "--json"], &[]);
    assert_eq!(code, 0, "{l:?}");
    assert_eq!(l.len(), 2, "{l:?}");
    for x in &l {
        serde_json::from_str::<WatchLine<'_>>(x).unwrap_or_else(|e| panic!("{x}: {e}"));
    }
    assert_eq!(l[1], r#"{"type":"state","state":"caught-up"}"#);
}

/// R5.2: nothing undelivered prints only `pernix: caught up`.
#[test]
fn drain_nothing_prints_caught_up() {
    let (d, fakes) = world("watch-drain-empty", &[A]);
    let ea = claim_env(A);
    assert_eq!(
        drain(&d, &fakes, &[], &env_ref(&ea)),
        (0, vec![CAUGHT_UP.to_owned()])
    );
    assert_eq!(drain(&d, &fakes, &[], &[]), (0, vec![CAUGHT_UP.to_owned()]));
}

/// R5.6 (Q2): a drain killed between write and ack prints the same identity on the next drain.
#[cfg(unix)]
#[test]
fn drain_sigkill_repeats_same_identity() {
    let mut d = Daemon::new("watch-drain-kill");
    d.procs = Some(common::support::outside_peer());
    let stall = Arc::new(AtomicBool::new(false));
    let s = Arc::clone(&stall);
    d.ack_hook = Some(Arc::new(move |at| {
        at == AckAt::Received && s.load(Ordering::SeqCst)
    }));
    sw::one_repo(&d, "alice", &[A]);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes");
    let it = create(&d, &fakes, None, "Kill drain");
    open_thread(&d, &fakes, Some(A), &it, "one");
    stall.store(true, Ordering::SeqCst);
    let mut w = Watcher::spawn(
        &d,
        &fakes,
        &["--drain", "--item", &it, "--timeout", "60"],
        &[],
    );
    let first = w.expect("drain line");
    settle();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&w.signal(SIGKILL)),
        Some(SIGKILL)
    );
    stall.store(false, Ordering::SeqCst);
    let (code, l) = drain(&d, &fakes, &[], &[]);
    assert_eq!(code, 0, "{l:?}");
    assert_eq!(l.len(), 2, "{l:?}");
    assert_eq!(ident(&l[0]), ident(&first));
    assert_eq!(l[1], CAUGHT_UP);
    assert_eq!(drain(&d, &fakes, &[], &[]), (0, vec![CAUGHT_UP.to_owned()]));
}

/// R5.7: the human key drains (replay, then exit).
#[test]
fn drain_human_key() {
    let (d, fakes) = world("watch-drain-human", &[A]);
    let it = create(&d, &fakes, None, "Human drain");
    open_thread(&d, &fakes, Some(A), &it, "for the human");
    let (code, l) = drain(&d, &fakes, &["--item", &it], &[]);
    assert_eq!(code, 0, "{l:?}");
    // The human's own `created` is self.
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(l[0].starts_with(&format!("{it} thread-open ")), "{l:?}");
    assert!(l[0].contains(&format!(" by={} ", handle(A))), "{l:?}");
    assert_eq!(l[1], CAUGHT_UP);
}

/// R1.8 (Q2 O1, DB6): a dead-worker notice for a key with no stream is kept and printed by its
/// next drain, once.
#[test]
fn drain_replays_attention_note() {
    let (d, fakes) = world("watch-drain-note", &[A, B]);
    let ea = claim_env(A);
    let it = create(&d, &fakes, None, "Worker dies");
    let desc = file(&d, "desc.md", b"Body\n");
    run(
        &d,
        &fakes,
        None,
        &["item", "edit", &it, "--description-file", &desc],
    );
    run(
        &d,
        &fakes,
        None,
        &[
            "item", "edit", &it, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    run(&d, &fakes, None, &["item", "qa", &it, "yes"]);
    run(&d, &fakes, None, &["item", "move", &it, "--to", "planned"]);
    let hb = handle(B);
    run(
        &d,
        &fakes,
        None,
        &[
            "item",
            "start",
            &it,
            "--dispatch",
            "ctx_00000000000b",
            "--task",
            "task_00000000000b",
            "--worktree",
            "/wt/b2",
            "--handle",
            &hb,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    let (code, l) = drain(&d, &fakes, &["--item", &it], &env_ref(&ea));
    assert_eq!(
        (code, l.last().map(String::as_str)),
        (0, Some(CAUGHT_UP)),
        "{l:?}"
    );
    // B's dispatch fails while A has no stream.
    let mut list = fixture("orchestration.workerList.json");
    let mut wk = list["workers"][0].clone();
    wk["dispatchId"] = json!("ctx_00000000000b");
    wk["projection"]["dispatchId"] = json!("ctx_00000000000b");
    wk["projection"]["id"] = json!("ctx_00000000000b");
    wk["agentTerminalHandle"] = json!(hb);
    wk["dispatchStatus"] = json!("failed");
    list["workers"] = json!([wk]);
    let path = d.fixtures.join("orchestration.workerList.json");
    std::fs::write(path, list.to_string()).expect("workers");
    read_now(&d, &fakes);
    let (code, l) = drain(&d, &fakes, &[], &env_ref(&ea));
    assert_eq!(code, 0, "{l:?}");
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(
        l[0].starts_with(&format!("{it} attention ctx_00000000000b/")),
        "{l:?}"
    );
    assert_eq!(l[1], CAUGHT_UP);
    assert_eq!(
        drain(&d, &fakes, &[], &env_ref(&ea)),
        (0, vec![CAUGHT_UP.to_owned()])
    );
}

/// R6.5 (Q5 O1): an agent's long-lived stream is not refused.
#[test]
fn agent_stream_allowed() {
    let (d, fakes) = world("watch-agent-stream", &[A]);
    let ea = claim_env(A);
    let it = create(&d, &fakes, None, "Agent stream");
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &env_ref(&ea));
    let first = w.expect("replay");
    assert!(first.starts_with(&format!("{it} created ")), "{first}");
    open_thread(&d, &fakes, None, &it, "live");
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(l[0].starts_with(&format!("{it} thread-open ")), "{l:?}");
}

// ---- --agy, --json, signals, stdout ----

#[test]
fn agy_sends_each_line_with_conversation_id() {
    let (d, fakes) = world("watch-agy", &[A]);
    common::fakes(&fakes, &["agy"]);
    std::fs::write(fakes.join("agy.script"), "agentapi send-message\t0\t\n").expect("script");
    let it = create(&d, &fakes, None, "Agy");
    let w = Watcher::spawn(
        &d,
        &fakes,
        &["--item", &it, "--agy"],
        &[("ANTIGRAVITY_CONVERSATION_ID", "conv-9")],
    );
    open_thread(&d, &fakes, Some(A), &it, "hello agy");
    let l = w.quiet(QUIET);
    assert_eq!(l.len(), 1, "{l:?}"); // the human's own `created` is self
    let args: Vec<Value> = common::calls(&fakes)
        .iter()
        .map(|c| c["args"].clone())
        .collect();
    let want: Vec<Value> = l
        .iter()
        .map(|x| json!(["agentapi", "send-message", "conv-9", x]))
        .collect();
    assert_eq!(args, want);
}

#[test]
fn json_lines_decode_to_watch_line() {
    let (mut d, fakes) = world("watch-json", &[A]);
    let it = create(&d, &fakes, None, "Json");
    open_thread(&d, &fakes, Some(A), &it, "esc \"q\" \\ done");
    let w = Watcher::spawn(&d, &fakes, &["--item", &it, "--json"], &[]);
    let mut lines = w.quiet(QUIET);
    d.stop();
    lines.push(w.expect("state"));
    assert_eq!(lines.len(), 2, "{lines:?}");
    for l in &lines {
        serde_json::from_str::<WatchLine<'_>>(l).unwrap_or_else(|e| panic!("{l}: {e}"));
    }
    let last: Value = serde_json::from_str(&lines[1]).expect("json");
    assert_eq!(last["type"], "state", "{last}");
}

#[cfg(unix)]
#[test]
fn signals_exit_128_plus_signo_with_stop_line() {
    let (d, fakes) = world("watch-signals", &[]);
    for (sig, code, name) in [(15, 143, "SIGTERM"), (2, 130, "SIGINT"), (1, 129, "SIGHUP")] {
        let mut w = Watcher::spawn(&d, &fakes, &[], &[]);
        settle();
        assert_eq!(w.signal(sig).code(), Some(code), "{name}");
        assert_eq!(w.expect(name), format!("pernix: stopped by {name}"));
    }
}

#[test]
fn closed_stdout_exits_1_and_leaves_the_burst_unacked() {
    let (d, fakes) = world("watch-epipe", &[A]);
    let it = create(&d, &fakes, None, "Pipe");
    open_thread(&d, &fakes, Some(A), &it, "to a closed stdout");
    let home = d.scratch.root.join("home");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pernix"))
        .arg("--data-dir")
        .arg(&d.data)
        .args(["watch", "--item", &it])
        .env_clear()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", &fakes)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn");
    drop(child.stdout.take());
    let deadline = std::time::Instant::now() + common::DEADLINE;
    let st = loop {
        if let Some(s) = child.try_wait().expect("wait") {
            break s;
        }
        assert!(std::time::Instant::now() < deadline, "hung");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(st.code(), Some(1));
    // The burst was not acked: the next arm replays it.
    let w = Watcher::spawn(&d, &fakes, &["--item", &it], &[]);
    assert!(
        w.expect("replay")
            .starts_with(&format!("{it} thread-open "))
    );
}
