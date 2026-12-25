//! Actor verification over the CLI listener (R4): claim rules a and b against the fake
//! runtime's terminals, `read_now` on a miss, refusal reasons, CLI-routed `stale`, foreman
//! derivation, channel on history lines and events, and peer classification on the real OS.
//!
//! No real-OS case expects `Human`: workers run the suite inside Orca terminals, where the true
//! verdict is Inside. Outside over HTTP runs the real `classify` on a scripted table
//! (`support::outside_peer`); on the real OS it is MT-PEER-1.

mod support;

#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use pernix_api::peer::{Os, ProcInfo};
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon};

const A: &str = "a1";

fn claim(d: &Daemon, h: &str, pane: &str, wt: &str) -> Client {
    d.cli()
        .header("x-pernix-terminal", &format!("{h} {pane} {wt}"))
        .header("x-pernix-agent", "claude opus-5")
}

fn reason(r: &support::Reply) -> Value {
    let e = err(r, 403);
    assert_eq!(e["kind"], "not-verified", "{e}");
    e["detail"]["not-verified"].clone()
}

fn terminals(d: &Daemon) -> Value {
    serde_json::from_slice(&std::fs::read(d.fixtures.join("terminal.list.json")).expect("read"))
        .expect("json")
}

fn set_terminals(d: &Daemon, v: &Value) {
    std::fs::write(d.fixtures.join("terminal.list.json"), v.to_string()).expect("write");
}

#[tokio::test(flavor = "current_thread")]
async fn claim_rules_reasons_read_now_and_foreman() {
    let mut d = Daemon::new("actors");
    one_repo(
        &d,
        "alice",
        &[A, "b2", "e5", "f6", "f7", "00", "01", "02", "c9"],
    );
    let mut t = terminals(&d);
    for row in t["terminals"].as_array_mut().expect("rows") {
        let h = row["handle"].as_str().expect("handle").to_owned();
        if h == handle("b2") {
            // Rule b: the live tab differs, the recorded pane key matches.
            row["tabId"] = json!("tab-moved");
            row["recordedPaneKey"] = json!("tab-b2:leaf-b2");
        } else if h == handle("f6") || h == handle("f7") {
            row["tabId"] = json!("tab-same");
            row["leafId"] = json!("leaf-same");
        } else if h == handle("e5") {
            row["tabId"] = json!("pty:9");
        }
    }
    set_terminals(&d, &t);
    // Foreman: `00` and `02` coordinate runs; `01` coordinates one too but is a dispatched worker.
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle("00"));
    runs["runs"][1]["coordinator_handle"] = json!(handle("01"));
    runs["runs"][2]["coordinator_handle"] = json!(handle("02"));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .expect("runs");
    let mut workers = fixture("orchestration.workerList.json");
    workers["workers"][0]["agentTerminalHandle"] = json!(handle("01"));
    std::fs::write(
        d.fixtures.join("orchestration.workerList.json"),
        workers.to_string(),
    )
    .expect("workers");
    let session = seed_session(&d);
    d.start();

    let id = create(&agent(&d, A), "c1", "spec", "Who").await;
    let who = async |c: &Client, k: &str| {
        let post = json!({"kind": "open-thread", "body": k, "needsReply": false, "images": [], "cites": []});
        let r = ok(&cmd(c, &id, k, &post).await);
        (
            r["events"][0]["actor"].clone(),
            r["events"][0]["channel"].clone(),
        )
    };
    // Rule a.
    let (actor_a, ch) = who(&agent(&d, A), "t1").await;
    assert_eq!(actor_a["agent"]["handle"], handle(A));
    assert_eq!(actor_a["agent"]["agent"], "claude");
    assert_eq!(actor_a["agent"]["model"], "opus-5");
    assert_eq!(actor_a["agent"]["foreman"], false);
    assert_eq!(ch, "cli-terminal");
    // Rule b.
    let (b, _) = who(&agent(&d, "b2"), "t2").await;
    assert_eq!(b["agent"]["handle"], handle("b2"));
    // Root coordinator is foreman; a dispatched coordinator is not.
    let (fm, _) = who(&agent(&d, "00"), "t3").await;
    assert_eq!(fm["agent"]["foreman"], true);
    let (c, _) = who(&agent(&d, "01"), "t4").await;
    assert_eq!(c["agent"]["foreman"], false);
    // Model absent from the claim: left out (E2); a claimed foreman bit does not exist.
    let bare = d.cli().header(
        "x-pernix-terminal",
        &format!("{} tab-c9:leaf-c9 wt-c9", handle("c9")),
    );
    let (u, _) = who(&bare, "t5").await;
    assert_eq!(
        (u["agent"]["model"].as_str(), &u["agent"]["foreman"]),
        (None, &json!(false))
    );

    // Refusals: typed reasons, nothing applied (R4.3).
    let before = item(&agent(&d, A), &id).await["history"].clone();
    let body = json!({"kind": "edit-title", "title": "refused"});
    let cs = [
        claim(&d, &handle("99"), "tab-99:leaf-99", "wt-99"),
        claim(&d, &handle(A), "tab-zz:leaf-zz", "wt-a1"),
        claim(&d, &handle("f6"), "tab-same:leaf-same", "wt-f6"),
        claim(&d, &handle("e5"), "pty:9:leaf-e5", "wt-e5"),
        claim(&d, &handle(A), "tab-a1:leaf-a1", "wt-other"),
    ];
    // Each miss waits once for a fresh read; run them together.
    let (r1, r2, r3, r4, r5) = tokio::join!(
        cmd(&cs[0], &id, "x1", &body),
        cmd(&cs[1], &id, "x2", &body),
        cmd(&cs[2], &id, "x3", &body),
        cmd(&cs[3], &id, "x4", &body),
        cmd(&cs[4], &id, "x5", &body),
    );
    for (r, want) in [
        (r1, "no-row"),
        (r2, "pane-mismatch"),
        (r3, "ambiguous-key"),
        (r4, "tab-not-open"),
        (r5, "worktree-mismatch"),
    ] {
        let v = reason(&r);
        assert_eq!(v["reason"], want, "{v}");
        assert!(v["dataAgeMs"].is_number(), "{v}");
    }
    assert_eq!(item(&agent(&d, A), &id).await["history"], before);

    // A terminal the snapshot lacks: one `read_now`, then verified (R4.4).
    let mut t = terminals(&d);
    let mut row = t["terminals"][0].clone();
    row["handle"] = json!(handle("77"));
    row["tabId"] = json!("tab-77");
    row["leafId"] = json!("leaf-77");
    row["worktreeId"] = json!("wt-77");
    row["incarnationId"] = json!("inc-77");
    t["terminals"].as_array_mut().expect("rows").push(row);
    set_terminals(&d, &t);
    // Past the 2 s `read_now` rate limit of the refusals above (injected monotonic clock).
    d.clock.advance(3_000);
    let (late, _) = who(&agent(&d, "77"), "t6").await;
    assert_eq!(late["agent"]["handle"], handle("77"));

    // A dispatched worker is never stored as foreman: not from the request, and not for a run
    // coordinator whose dispatch the read worker list lacks (R4.6).
    let h = human(&d, &session);
    // A run coordinator with an open assignment is not the foreman, so in s2 `02` sends the
    // `restart`.
    for (k, n, claimed, by) in [("s1", A, true, "00"), ("s2", "00", false, "02")] {
        let x = create(&h, k, "task", "Assigned").await;
        let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
        ok(&cmd(&h, &x, "m0", &am).await);
        ok(&cmd(&h, &x, "m1", &mv("planned")).await);
        let mut a = actor(n);
        a["foreman"] = json!(claimed);
        let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
            "dispatch": "ctx_000000000001", "task": "task_000000000001", "worktree": "/wt/a1",
            "actor": a}}});
        ok(&cmd(&h, &x, "m2", &start).await);
        // `restart` is CLI only: the foreman sends it.
        let restart = json!({"kind": "restart", "cause": "gone", "start": {
            "dispatch": "ctx_000000000002", "task": "task_000000000002", "worktree": "/wt/a1",
            "actor": a}});
        if n == "00" {
            // `00` holds the assignment, so it is no foreman and its `restart` is refused.
            err(&cmd(&agent(&d, "00"), &x, "m3x", &restart).await, 403);
        }
        let r = ok(&cmd(&agent(&d, by), &x, "m3", &restart).await);
        let recs = r["itemView"]["assignments"].as_array().expect("records");
        assert_eq!(recs.len(), 2);
        for rec in recs {
            assert_eq!(rec["actor"]["agent"]["handle"], handle(n));
            assert_eq!(rec["actor"]["agent"]["foreman"], false, "{n}: {rec}");
        }
    }
    d.stop();
}

/// E1: a foreman whose run the daemon has not read yet is not refused: the refusal forces one
/// runs read (bounded) and retries as foreman (R4.6).
#[tokio::test(flavor = "current_thread")]
async fn late_run_coordinator_creates_as_foreman() {
    let mut d = Daemon::new("actors-late-fm");
    one_repo(&d, "alice", &["00"]);
    d.start();
    // Read once with no run naming `00`: a plain agent.
    let draft = create(&agent(&d, "00"), "c0", "spec", "Draft").await;
    assert!(!draft.is_empty());
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle("00"));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .expect("runs");
    // Past any start-up `read_now` rate limit (injected monotonic clock).
    d.clock.advance(3_000);
    let mut body = new_item("task", "Planned");
    body["status"] = json!("planned");
    body["agent"] = json!("claude");
    body["model"] = json!("opus-5.5");
    body["quote"] = json!("go");
    // The foreman names a category on every create (R3.6).
    body["category"] = json!("bug");
    let r = idem(&agent(&d, "00"), "c1")
        .post_json("/api/items", &body)
        .await;
    let v = ok(&r);
    assert_eq!(v["events"][0]["actor"]["agent"]["foreman"], true, "{v}");
    d.stop();
}

/// A resumed coordinator (`b2`) coordinates a run before Orca's worker list shows its new
/// dispatch. Its record stores it as a worker, also when the caller's own foreman bit comes from
/// the forced runs read (F7). It holds the open assignment, so it is never the foreman itself.
#[tokio::test(flavor = "current_thread")]
async fn dispatched_terminal_is_stored_as_worker_while_worker_list_lags() {
    let mut d = Daemon::new("actors-late-rd");
    one_repo(&d, "alice", &[A, "b2", "00"]);
    let session = seed_session(&d);
    d.start();
    // Read once with no run naming `00`: a plain agent.
    assert!(
        !create(&agent(&d, "00"), "c0", "spec", "Draft")
            .await
            .is_empty()
    );
    let h = human(&d, &session);
    let x = create(&h, "c1", "task", "Dispatched").await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(&h, &x, "m0", &am).await);
    ok(&cmd(&h, &x, "m1", &mv("planned")).await);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_000000000001", "task": "task_000000000001", "worktree": "/wt/a1",
        "actor": actor(A)}}});
    ok(&cmd(&h, &x, "m2", &start).await);
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle("00"));
    runs["runs"][1]["coordinator_handle"] = json!(handle("b2"));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .expect("runs");
    d.clock.advance(3_000);
    let later = json!({"kind": "record-dispatch", "dispatch": "ctx_000000000002",
        "task": "task_000000000002", "worktree": "/wt/a1", "actor": actor("b2")});
    let v = ok(&cmd(&agent(&d, "00"), &x, "m3", &later).await);
    assert_eq!(v["events"][0]["actor"]["agent"]["foreman"], true, "{v}");
    let rec = &v["itemView"]["assignments"][1]["actor"]["agent"];
    assert_eq!(rec["handle"], handle("b2"), "{v}");
    assert_eq!(rec["foreman"], false, "{v}");
    assert_eq!(v["itemView"]["assignee"]["agent"]["handle"], handle("b2"));
    // The worker list still lacks the dispatch, but `b2` holds the open assignment: no foreman.
    let post = json!({"kind": "open-thread", "body": "live", "needsReply": false, "images": [], "cites": []});
    let v = ok(&cmd(&agent(&d, "b2"), &x, "m4", &post).await);
    assert_eq!(v["events"][0]["actor"]["agent"]["foreman"], false, "{v}");
    // As the assignee, not as foreman, it records its own worker and stays the assignee.
    let own = json!({"kind": "record-dispatch", "dispatch": "ctx_000000000003",
        "task": "task_000000000003", "worktree": "/wt/a1", "actor": actor(A)});
    let v = ok(&cmd(&agent(&d, "b2"), &x, "m5", &own).await);
    assert_eq!(v["events"][0]["actor"]["agent"]["foreman"], false, "{v}");
    let recs = &v["itemView"]["assignments"];
    assert_eq!(recs[2]["actor"]["agent"]["handle"], handle(A), "{v}");
    assert_eq!(v["itemView"]["assignee"]["agent"]["handle"], handle("b2"));
    d.stop();
}

/// Terminals section served by the CLI fallback: a terminal it lacks is `stale` with its age.
#[tokio::test(flavor = "current_thread")]
async fn cli_routed_terminals_are_stale() {
    let mut d = Daemon::new("actors-stale");
    one_repo(&d, "alice", &[A]);
    // Socket shape drift routes `terminal.list` to the CLI (P4); the CLI answers the recording.
    std::fs::write(d.fixtures.join("terminal.list.json"), r#"{"terminals":{}}"#).expect("drift");
    let cli_fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join("cli/terminal.list.json");
    let cfg = d.orca_cli.with_file_name("fake-orca.cfg");
    std::fs::write(
        &cfg,
        format!("terminal list --json\t{}\t0\n", cli_fixture.display()),
    )
    .expect("cfg");
    d.start();
    let r = cmd(
        &agent(&d, A),
        "it_0000000000",
        "x1",
        &json!({"kind": "resume"}),
    )
    .await;
    let v = reason(&r);
    assert_eq!(v["reason"], "stale", "{v}");
    assert!(v["dataAgeMs"].is_number(), "{v}");
    d.stop();
}

/// History lines and events record the channel (R4.12, R4.13).
#[tokio::test(flavor = "current_thread")]
async fn channel_on_history_lines_and_events() {
    let mut d = Daemon::new("actors-ch");
    d.procs = Some(support::outside_peer());
    let main = one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    let id = create(&h, "c1", "spec", "Ch").await;
    let post = json!({"kind": "open-thread", "body": "hi", "needsReply": false, "images": [], "cites": []});
    ok(&cmd(&agent(&d, A), &id, "t1", &post).await);
    // Claim-less CLI request from outside Orca: `Human` on `cli-human` (R4.7).
    ok(&cmd(&d.cli(), &id, "t2", &post).await);
    let evs = sse.drain(SHORT).await;
    let chans: Vec<&Value> = evs.iter().map(|(_, e)| &e["channel"]).collect();
    assert_eq!(
        chans,
        [&json!("ui"), &json!("cli-terminal"), &json!("cli-human")],
        "{evs:?}"
    );
    let hist = std::fs::read_to_string(find_dir(&main, &id).expect("dir").join("history.jsonl"))
        .expect("history");
    let lines: Vec<&str> = hist.lines().collect();
    assert_eq!(lines.len(), 3, "{hist}");
    assert!(lines[0].contains(r#""ch":"ui""#), "{hist}");
    assert!(lines[1].contains(r#""ch":"cli-terminal""#), "{hist}");
    assert!(lines[2].contains(r#""ch":"cli-human""#), "{hist}");
    // Round trip through the store: the item view after a restart keeps both.
    d.stop();
    d.start();
    let v = item(&human(&d, &session), &id).await;
    let chans: Vec<&Value> = v["history"]
        .as_array()
        .expect("history")
        .iter()
        .map(|e| &e["channel"])
        .collect();
    assert_eq!(
        chans,
        [&json!("ui"), &json!("cli-terminal"), &json!("cli-human")]
    );
    d.stop();
}

/// Unreadable peer (EPERM on every read): a claim-less CLI request is `NotVerified`
/// `peer-unknown`, never `Human` (R4.10, R17.4).
#[tokio::test(flavor = "current_thread")]
async fn unreadable_peer_is_not_verified() {
    let mut d = Daemon::new("actors-eperm");
    d.procs = Some(support::unreadable_peer());
    d.start();
    let v = reason(&d.cli().get("/api/board").await);
    assert_eq!(v["reason"], "peer-unknown", "{v}");
    d.stop();
}

/// The real readers agree with what the test process knows about itself.
#[cfg(unix)]
#[test]
fn real_readers_consistent_for_own_pid() {
    use std::os::unix::fs::MetadataExt as _;
    let me = std::process::id();
    let scratch = support::Scratch::new("uid");
    let probe = scratch.root.join("probe");
    std::fs::write(&probe, b"").expect("probe");
    let file_uid = std::fs::metadata(&probe).expect("meta").uid();
    assert_eq!(Os.uid(me).expect("uid"), file_uid);
    assert_eq!(
        Os.parent(me).expect("parent"),
        Some(std::os::unix::process::parent_id())
    );
    assert_eq!(
        Os.exec_env(me)
            .expect("env")
            .and_then(|e| e.handle)
            .as_deref(),
        std::env::var("ORCA_TERMINAL_HANDLE").ok().as_deref()
    );
    assert!(Os.session_leader(me).expect("sid").is_some());
    let exe = std::env::current_exe().expect("exe");
    let img = Os.image(me).expect("image");
    assert_eq!(
        Some(&*img.basename),
        exe.file_name().and_then(|n| n.to_str())
    );
}

// ---- peer classification on the real OS (re-exec of this test binary) ----

const ROLE: &str = "PNX_PEER_ROLE";
#[cfg(unix)]
const SOCK: &str = "PNX_PEER_SOCK";
#[cfg(unix)]
const TOKEN: &str = "PNX_PEER_TOKEN";
#[cfg(unix)]
const CLAIM: &str = "PNX_PEER_CLAIM";

/// This test binary on `test`, env scrubbed to PATH, a scratch HOME and this process's
/// `PNX_PEER_*` vars; callers add the role vars.
fn reexec(test: &str) -> std::process::Command {
    let mut c = std::process::Command::new(std::env::current_exe().expect("exe"));
    c.args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env_clear();
    let home = std::env::temp_dir().join("pnx-peer-home");
    c.env("HOME", &home).env("USERPROFILE", &home);
    for (k, v) in std::env::vars_os() {
        if k == "PATH" || k.to_string_lossy().starts_with("PNX_PEER_") {
            c.env(k, v);
        }
    }
    c
}

/// Re-exec role `env`: prints its env var names.
#[test]
fn peer_env() {
    if std::env::var(ROLE).as_deref() != Ok("env") {
        return;
    }
    for (k, _) in std::env::vars_os() {
        println!("PEER_ENV {}", k.to_string_lossy());
    }
}

/// A re-exec sees only PATH, a scratch HOME and the `PNX_PEER_*` vars (standing test-env rule).
#[test]
fn reexec_env_is_scrubbed() {
    let out = reexec("peer_env").env(ROLE, "env").output().expect("env");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let keys: Vec<&str> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("PEER_ENV "))
        .collect();
    assert!(keys.contains(&ROLE), "{stdout}");
    for k in keys {
        assert!(
            ["PATH", "HOME", "USERPROFILE"].contains(&k) || k.starts_with("PNX_PEER_"),
            "{k} leaked into the re-exec"
        );
    }
}

/// Intermediate parent: carries `ORCA_TERMINAL_HANDLE`, starts the client with it stripped.
#[test]
fn peer_mid() {
    if std::env::var(ROLE).as_deref() != Ok("mid") {
        return;
    }
    let out = reexec("peer_child")
        .env(ROLE, "child")
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env_remove("ORCA_PANE_KEY")
        .env_remove("ORCA_WORKTREE_ID")
        .output()
        .expect("child");
    print!("{}", String::from_utf8_lossy(&out.stdout));
}

/// Client: one claim-less (or partial-claim) request; prints the reply.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn peer_child() {
    if std::env::var(ROLE).as_deref() != Ok("child") {
        return;
    }
    let mut headers = vec![
        ("host".to_owned(), "localhost".to_owned()),
        (
            "x-pernix-token".to_owned(),
            std::env::var(TOKEN).expect("token"),
        ),
    ];
    if let Ok(c) = std::env::var(CLAIM) {
        headers.push(("x-pernix-terminal".to_owned(), c));
    }
    let c = Client {
        target: support::Target::Unix(std::env::var(SOCK).expect("sock").into()),
        headers,
    };
    let r = c.get("/api/board").await;
    println!("PEER_REPLY {} {}", r.status, text(&r));
}

/// Peer inside an Orca terminal (env on an intermediate parent) whose handle is not in
/// `terminal.list`, claim absent or partial: `NotVerified`, not `Human` (agent-terminal-identity
/// R3.4). Windows reads images, not env: unix only.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn peer_inside_orca_without_claim_is_refused() {
    // Fresh rows without handle 42 make the outcome independent of the runner's ancestry: a
    // plain runner gives Env(42) -> Unresolved, an Orca runner gives Conflict -> agent path,
    // both refused with in-orca-terminal-without-claim. Without rows CI got agent-state-unknown.
    let mut d = Daemon::new("actors-peer");
    one_repo(&d, "alice", &[A]);
    seat::ps(&d, &[("wt-a1", None)], false);
    let s = seed_session(&d);
    d.start();
    seat::read_rows(&d, &s).await;
    let sock = d.running.as_ref().expect("up").cli.clone();
    let token = std::fs::read_to_string(d.data.join("cli.token")).expect("token");
    for partial in [None, Some(handle("42"))] {
        let mut mid = reexec("peer_mid");
        mid.env(ROLE, "mid")
            .env(SOCK, &sock)
            .env(TOKEN, token.trim())
            .env("ORCA_TERMINAL_HANDLE", handle("42"));
        if let Some(p) = &partial {
            mid.env(CLAIM, p);
        }
        let out = tokio::task::spawn_blocking(move || mid.output().expect("mid"))
            .await
            .expect("join");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout
            .lines()
            .find_map(|l| l.split_once("PEER_REPLY ").map(|(_, r)| r))
            .unwrap_or_else(|| panic!("no reply: {stdout}"));
        let (status, body) = line.split_once(' ').expect("reply");
        assert_eq!(status, "403", "{partial:?}: {body}");
        let v: Value = serde_json::from_str(body).expect("json");
        assert!(
            v["detail"]["not-verified"]["reason"]["in-orca-terminal-without-claim"].is_object(),
            "{partial:?}: {v}"
        );
    }
    tokio::time::sleep(Duration::from_millis(1)).await;
    d.stop();
}

/// `routes::seat` over scripted peers, fake-orca rows and the injected clock
/// (agent-terminal-identity T1-T10). Windows reads no env (NG3): unix only.
#[cfg(unix)]
mod seat {
    use super::*;
    use pernix_api::peer::ExecEnv;
    use pernix_engine::verify::AGENT_FRESH_MS;
    use std::sync::Arc;
    use support::{Chain, Hop, chain};

    fn hop(image: &'static str, handle: Option<&str>, launch: bool) -> Hop {
        Hop {
            image,
            env: Some(ExecEnv {
                handle: handle.map(Into::into),
                pane: None,
                launch,
            }),
            path: None,
            start: 1,
        }
    }

    fn hidden(image: &'static str) -> Hop {
        Hop {
            image,
            env: None,
            path: None,
            start: 1,
        }
    }

    /// `pernix` holding pane `n`'s handle under a hidden login shell.
    fn plain(n: &str) -> Vec<Hop> {
        vec![hop("pernix", Some(&handle(n)), false), hidden("zsh")]
    }

    /// `pernix` and `claude` holding pane `n`'s handle, each under a hidden login shell.
    fn agent_hops(n: &str) -> Vec<Hop> {
        vec![
            hop("pernix", Some(&handle(n)), false),
            hidden("zsh"),
            hop("claude", Some(&handle(n)), false),
            hidden("zsh"),
        ]
    }

    /// Orca gives the row of pane `pane` the handle `h`, then the clock moves past `read_now`'s
    /// limit and an unlisted claim forces one read, so the new rows are current on return.
    async fn new_handle(d: &Daemon, pane: &str, h: &str) {
        let mut t = terminals(d);
        for row in t["terminals"].as_array_mut().expect("rows") {
            if row["tabId"] == json!(format!("tab-{pane}")) {
                row["handle"] = json!(handle(h));
            }
        }
        set_terminals(d, &t);
        d.clock.advance(3_000);
        claim(d, &handle("99"), "tab-99:leaf-99", "wt-99")
            .get("/api/board")
            .await;
    }

    /// `worktree.ps`: one worktree per entry, with a `done` agent row on the given pane key.
    pub(super) fn ps(d: &Daemon, wts: &[(&str, Option<&str>)], truncated: bool) {
        let rows: Vec<Value> = wts
            .iter()
            .map(|(wt, pane)| {
                let agents: Vec<Value> = pane
                    .iter()
                    .map(|p| json!({"paneKey": p, "state": "done"}))
                    .collect();
                json!({"worktreeId": wt, "repoId": REPO, "path": format!("/w/{wt}"), "agents": agents})
            })
            .collect();
        let total = rows.len() + usize::from(truncated);
        let v = json!({"worktrees": rows, "truncated": truncated, "totalCount": total});
        std::fs::write(d.fixtures.join("worktree.ps.json"), v.to_string()).expect("ps");
    }

    /// Daemon with terminals `a1`, `b2`, the given `worktree.ps` and peer chain; returns the
    /// chain, a UI session and an item, after the first good agents and terminals read.
    async fn world(
        tag: &str,
        wts: &[(&str, Option<&str>)],
        truncated: bool,
        hops: Vec<Hop>,
    ) -> (Daemon, Arc<Chain>, String, String) {
        let mut d = Daemon::new(tag);
        let c = chain(hops);
        d.procs = Some(Arc::clone(&c) as _);
        one_repo(&d, "alice", &[A, "b2"]);
        ps(&d, wts, truncated);
        let s = seed_session(&d);
        d.start();
        read_rows(&d, &s).await;
        let id = create(&human(&d, &s), "c0", "task", "Seat").await;
        (d, c, s, id)
    }

    /// Waits for the daemon's first good agents and terminals read.
    pub(super) async fn read_rows(d: &Daemon, s: &str) {
        let t0 = std::time::Instant::now();
        loop {
            let v = ok(&human(d, s).get("/api/system").await);
            let read = |n: &str| {
                v["orca"]["sections"]
                    .as_array()
                    .expect("sections")
                    .iter()
                    .any(|x| x["section"] == n && x["ageMs"].is_number())
            };
            if read("agents") && read("terminals") {
                break;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "no Orca read: {v}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Actor and channel of one `open-thread` by `c`.
    async fn acted(c: &Client, id: &str, k: &str) -> (Value, Value) {
        let post = json!({"kind": "open-thread", "body": k, "needsReply": false, "images": [], "cites": []});
        let r = ok(&cmd(c, id, k, &post).await);
        (
            r["events"][0]["actor"].clone(),
            r["events"][0]["channel"].clone(),
        )
    }

    async fn refused(c: &Client, id: &str, k: &str) -> Value {
        reason(&cmd(c, id, k, &json!({"kind": "edit-title", "title": k})).await)
    }

    fn in_orca(v: &Value) -> bool {
        v["reason"]["in-orca-terminal-without-claim"].is_object()
    }

    fn human_cli() -> (Value, Value) {
        (json!("human"), json!("cli-human"))
    }

    /// T1: plain pane (holder `a1`, terminal row, no agent row) with a claim is `Human`;
    /// `pernix open` mints a session.
    #[tokio::test(flavor = "current_thread")]
    async fn plain_pane_with_claim_is_human() {
        let (mut d, _c, _s, id) = world("seat-plain1", &[("wt-a1", None)], false, plain(A)).await;
        assert_eq!(acted(&agent(&d, A), &id, "t1").await, human_cli(), "T1");
        let r = agent(&d, A)
            .post_json("/api/session/token", &json!({}))
            .await;
        assert!(ok(&r)["url"].is_string(), "T1 mint");
        d.stop();
    }

    /// T2: the same pane without a claim is `Human`.
    #[tokio::test(flavor = "current_thread")]
    async fn plain_pane_without_claim_is_human() {
        let (mut d, _c, _s, id) = world("seat-plain2", &[("wt-a1", None)], false, plain(A)).await;
        assert_eq!(acted(&d.cli(), &id, "t2").await, human_cli(), "T2");
        d.stop();
    }

    /// T3-T6, T9, T10: agent signals and unresolved panes never yield `Human`.
    #[tokio::test(flavor = "current_thread")]
    async fn agent_pane_is_never_human() {
        let (mut d, c, _s, id) = world(
            "seat-agent",
            &[("wt-a1", None), ("wt-b2", Some("tab-b2:leaf-b2"))],
            false,
            plain("b2"),
        )
        .await;
        // T3: S1 row for the pane, claim -> that agent.
        let (actor_b, ch) = acted(&agent(&d, "b2"), &id, "t3").await;
        assert_eq!(actor_b["agent"]["handle"], handle("b2"), "T3");
        assert_eq!(ch, "cli-terminal", "T3");
        // T4: env stripped on the peer, `claude` between it and the holder shell.
        c.set(vec![
            hop("pernix", None, false),
            hop("claude", None, false),
            hop("zsh", Some(&handle(A)), false),
        ]);
        let v = refused(&d.cli(), &id, "t4").await;
        assert!(in_orca(&v), "T4: {v}");
        // T5: hand-started `claude` in plain pane `a1`, no row, no launch marker.
        c.set(vec![
            hop("pernix", Some(&handle(A)), false),
            hidden("zsh"),
            hop("claude", Some(&handle(A)), false),
            hidden("zsh"),
        ]);
        let v = refused(&d.cli(), &id, "t5").await;
        assert!(in_orca(&v), "T5: {v}");
        d.clock.advance(2_000);
        let (actor_a, ch) = acted(&agent(&d, A), &id, "t5c").await;
        assert_eq!(
            (&actor_a["agent"]["handle"], &ch),
            (&json!(handle(A)), &json!("cli-terminal")),
            "T5"
        );
        // T6: launch marker on the pane shell, no row.
        c.set(vec![
            hop("pernix", Some(&handle(A)), false),
            hop("zsh", Some(&handle(A)), true),
        ]);
        let v = refused(&d.cli(), &id, "t6").await;
        assert!(in_orca(&v), "T6: {v}");
        // T9: holder handle absent from `terminal.list`.
        c.set(plain("99"));
        let v = refused(&d.cli(), &id, "t9").await;
        assert!(in_orca(&v), "T9: {v}");
        // T9: rows fresh, a new plain terminal missing at the last read: one forced read
        // finds it (R3.4). 2 000 ms = `READ_NOW_MIN_MS`, still within `AGENT_FRESH_MS`.
        let mut t = terminals(&d);
        let mut row = t["terminals"][0].clone();
        row["handle"] = json!(handle("c3"));
        row["tabId"] = json!("tab-c3");
        row["leafId"] = json!("leaf-c3");
        row["incarnationId"] = json!("inc-c3");
        t["terminals"].as_array_mut().expect("rows").push(row);
        set_terminals(&d, &t);
        d.clock.advance(2_000);
        c.set(plain("c3"));
        assert_eq!(acted(&d.cli(), &id, "t9b").await, human_cli(), "T9 new");
        // T10: outside Orca, no claim -> `Human` (regression).
        c.set(vec![hop("pernix", None, false)]);
        assert_eq!(acted(&d.cli(), &id, "t10").await, human_cli(), "T10");
        d.stop();
    }

    /// R3.4 on a cut `terminal.list`: a handle missing from fresh rows gets one forced read
    /// before refusal; still missing, it is refused `agent-state-unknown` (P104 D1).
    #[tokio::test(flavor = "current_thread")]
    async fn cut_list_missing_handle_reads_once_before_refusal() {
        let mut d = Daemon::new("seat-cut");
        let c = chain(plain(A));
        d.procs = Some(Arc::clone(&c) as _);
        one_repo(&d, "alice", &[A, "b2"]);
        ps(&d, &[("wt-a1", None), ("wt-b2", None)], false);
        let mut t = terminals(&d);
        t["truncated"] = json!(true);
        set_terminals(&d, &t);
        let s = seed_session(&d);
        d.start();
        read_rows(&d, &s).await;
        let id = create(&human(&d, &s), "c0", "task", "Seat").await;
        // A new plain terminal missing at the last (cut) read: the forced read finds it.
        let mut row = t["terminals"][0].clone();
        row["handle"] = json!(handle("c3"));
        row["tabId"] = json!("tab-c3");
        row["leafId"] = json!("leaf-c3");
        row["incarnationId"] = json!("inc-c3");
        t["terminals"].as_array_mut().expect("rows").push(row);
        set_terminals(&d, &t);
        d.clock.advance(2_000);
        c.set(plain("c3"));
        assert_eq!(acted(&d.cli(), &id, "c1").await, human_cli(), "cut new");
        // Missing after the forced read too: refused, never `Human`.
        d.clock.advance(2_000);
        c.set(plain("99"));
        let v = refused(&d.cli(), &id, "c2").await;
        assert_eq!(v["reason"], "agent-state-unknown", "cut missing: {v}");
        d.stop();
    }

    /// C1 and DA2: forged plain handles under a readable agent take the agent path, never
    /// `Human`: a peer copied into a fake `Orca.app` bundle, a forged peer handle with the real
    /// agent's handle on `claude` above, and an env-stripped peer under `claude` holding the
    /// handle and `ORCA_AGENT_LAUNCH`.
    #[tokio::test(flavor = "current_thread")]
    async fn forged_handles_take_agent_path() {
        let (mut d, c, _s, id) = world(
            "seat-forge",
            &[("wt-a1", None), ("wt-b2", Some("tab-b2:leaf-b2"))],
            false,
            plain(A),
        )
        .await;
        let mut fake = hop("pernix", Some(&handle(A)), false);
        fake.path = Some("/tmp/x/Orca.app/pernix");
        let cases = [
            (
                "c1",
                vec![
                    fake,
                    hidden("zsh"),
                    hop("claude", Some(&handle("b2")), true),
                    hidden("zsh"),
                ],
            ),
            (
                "da2",
                vec![
                    hop("pernix", Some(&handle(A)), false),
                    hidden("zsh"),
                    hop("claude", Some(&handle("b2")), false),
                    hidden("zsh"),
                ],
            ),
            (
                "strip",
                vec![
                    hidden("pernix"),
                    hidden("zsh"),
                    hop("claude", Some(&handle("b2")), true),
                    hidden("zsh"),
                ],
            ),
        ];
        for (k, hops) in cases {
            c.set(hops);
            let v = refused(&d.cli(), &id, k).await;
            assert!(in_orca(&v), "{k}: {v}");
            d.clock.advance(2_000);
            let (actor, ch) = acted(&agent(&d, "b2"), &id, &format!("{k}c")).await;
            assert_eq!(actor["agent"]["handle"], handle("b2"), "{k}");
            assert_eq!(ch, "cli-terminal", "{k}");
        }
        d.stop();
    }

    /// T7: Orca unavailable, a failing fresh read, or a partial read missing the pane's
    /// worktree -> `agent-state-unknown`, claim or not (`Who` and `AckWho`).
    #[tokio::test(flavor = "current_thread")]
    async fn unknown_agent_state_is_refused() {
        let mut d = Daemon::new("seat-down");
        d.procs = Some(chain(plain(A)));
        d.fake.stop();
        d.start();
        let v = reason(&d.cli().get("/api/board").await);
        assert_eq!(v["reason"], "agent-state-unknown", "T7 unavailable: {v}");
        let r = agent(&d, A).post_json("/api/watch/acks", &json!({})).await;
        let v = reason(&r);
        assert_eq!(v["reason"], "agent-state-unknown", "T7 ack: {v}");
        d.stop();

        let (mut d, _c, _s, id) = world("seat-partial", &[("wt-b2", None)], true, plain(A)).await;
        for (k, c) in [("p1", d.cli()), ("p2", agent(&d, A))] {
            let v = refused(&c, &id, k).await;
            assert_eq!(v["reason"], "agent-state-unknown", "T7 partial {k}: {v}");
            assert!(v["dataAgeMs"].is_number(), "{v}");
        }
        // Complete read: the same pane is plain (past the `read_now` rate limit).
        ps(&d, &[("wt-a1", None), ("wt-b2", None)], false);
        d.clock.advance(3_000);
        assert_eq!(acted(&d.cli(), &id, "p3").await, human_cli(), "T7 complete");
        // Rows age past `AGENT_FRESH_MS` and the forced read fails.
        d.fake.stop();
        d.clock.advance(AGENT_FRESH_MS + 1);
        let v = refused(&d.cli(), &id, "p4").await;
        assert_eq!(v["reason"], "agent-state-unknown", "T7 failed read: {v}");
        assert!(v["dataAgeMs"].is_number(), "{v}");
        d.stop();
    }

    /// T8: a `done` row keeps the pane an agent pane; once Orca drops it, a forced read makes
    /// the pane plain.
    #[tokio::test(flavor = "current_thread")]
    async fn done_row_then_dropped() {
        let (mut d, _c, _s, id) = world(
            "seat-done",
            &[("wt-a1", Some("tab-a1:leaf-a1"))],
            false,
            plain(A),
        )
        .await;
        let v = refused(&d.cli(), &id, "d1").await;
        assert!(in_orca(&v), "T8 done row: {v}");
        ps(&d, &[("wt-a1", None)], false);
        d.clock.advance(3_000);
        assert_eq!(acted(&d.cli(), &id, "d2").await, human_cli(), "T8 dropped");
        d.stop();
    }

    /// Hops of a later agent in the shell of `A`: its `claude` has another start time.
    fn later_hops(n: &str) -> Vec<Hop> {
        vec![
            hop("pernix", Some(&handle(n)), false),
            hidden("zsh"),
            at(hop("claude", Some(&handle(n)), false), 3),
            hidden("zsh"),
        ]
    }

    fn at(mut h: Hop, start: u64) -> Hop {
        h.start = start;
        h
    }

    /// Refusal detail and message of a `not-verified` answer.
    fn refusal(r: &support::Reply) -> (Value, String) {
        let e = err(r, 403);
        (
            e["detail"]["not-verified"].clone(),
            e["message"].as_str().unwrap_or_default().to_owned(),
        )
    }

    /// Read and write of agent `A` both answer 200; the write's actor is `handle(A)`.
    async fn goes_on(d: &Daemon, id: &str, k: &str) {
        let board = agent(d, A).get("/api/board").await;
        assert_eq!(board.status, 200, "{k} read: {}", text(&board));
        let (actor, _) = acted(&agent(d, A), id, k).await;
        assert_eq!(actor["agent"]["handle"], handle(A), "{k}");
    }

    /// R1.1-R1.4: a known agent whose handle changed goes on with its unchanged claim, reads and
    /// writes alike, through more changes and a restart. Its foreman role follows its current
    /// terminal (R2.2, R2.3).
    #[tokio::test(flavor = "current_thread")]
    async fn changed_agent_goes_on() {
        let (mut d, _c, s, id) = world(
            "seat-changed",
            &[("wt-a1", None), ("wt-b2", None)],
            false,
            agent_hops(A),
        )
        .await;
        d.clock.advance(2_000);
        let (known, _) = acted(&agent(&d, A), &id, "g1").await;
        assert_eq!(
            known["agent"]["handle"],
            handle(A),
            "known before the change"
        );
        new_handle(&d, A, "d4").await;
        goes_on(&d, &id, "g2").await;
        new_handle(&d, A, "d5").await;
        goes_on(&d, &id, "g3").await;
        d.stop();
        d.start();
        read_rows(&d, &s).await;
        goes_on(&d, &id, "g4").await;
        // A claim with the newest handle is the same agent: its actor is H1.
        let (actor, _) = acted(
            &claim(&d, &handle("d5"), "tab-a1:leaf-a1", "wt-a1"),
            &id,
            "g5",
        )
        .await;
        assert_eq!(actor["agent"]["handle"], handle(A), "claim with H3");
        // Watch acks are not refused as unverified.
        let r = agent(&d, A).post_json("/api/watch/acks", &json!({})).await;
        let kind =
            serde_json::from_slice::<Value>(&r.body).map_or(Value::Null, |v| v["kind"].clone());
        assert!(
            !(r.status == 403 && kind == "not-verified"),
            "acks: {}",
            text(&r)
        );
        for (who, foreman) in [("d5", true), ("b2", false)] {
            let mut runs = fixture("orchestration.runList.json");
            runs["runs"][0]["coordinator_handle"] = json!(handle(who));
            std::fs::write(
                d.fixtures.join("orchestration.runList.json"),
                runs.to_string(),
            )
            .expect("runs");
            d.clock.advance(3_000);
            // An unlisted claim forces one read, so the runs are current on return.
            claim(&d, &handle("99"), "tab-99:leaf-99", "wt-99")
                .get("/api/board")
                .await;
            let (actor, _) = acted(&agent(&d, A), &id, &format!("fm-{who}")).await;
            assert_eq!(actor["agent"]["foreman"], foreman, "run on {who}");
        }
        d.stop();
    }

    /// R3.1, R3.2: an agent that implemented an item cannot review it after its handle changed,
    /// with its old handle or its new one. Another agent's review is accepted.
    #[tokio::test(flavor = "current_thread")]
    async fn changed_agent_never_reviews_its_own_work() {
        let (mut d, c, s, id) = world(
            "seat-own-review",
            &[("wt-a1", None), ("wt-b2", None)],
            false,
            agent_hops(A),
        )
        .await;
        d.clock.advance(2_000);
        to_code_review(&d, &human(&d, &s), &id, A).await;
        new_handle(&d, A, "d4").await;
        let rep = md(&human(&d, &s), &id, "review.md", "report\n").await;
        let review = json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": "01".repeat(20)});
        for (k, who) in [
            ("r1", agent(&d, A)),
            ("r2", claim(&d, &handle("d4"), "tab-a1:leaf-a1", "wt-a1")),
        ] {
            let r = cmd(&who, &id, k, &review).await;
            assert_eq!(err(&r, 403)["kind"], "rule", "{k}: {}", text(&r));
            assert!(text(&r).contains("not independent"), "{k}: {}", text(&r));
        }
        c.set(agent_hops("b2"));
        d.clock.advance(2_000);
        ok(&cmd(&agent(&d, "b2"), &id, "r3", &review).await);
        d.stop();
    }

    /// R3.6, NG6: A and B run one after the other in one shell, and both had a command before the
    /// change. Both go on as H1 after it, and B's review of A's work is refused.
    #[tokio::test(flavor = "current_thread")]
    async fn two_agents_known_before_the_change_stay_one() {
        let (mut d, c, s, id) = world(
            "seat-two",
            &[("wt-a1", None), ("wt-b2", None)],
            false,
            agent_hops(A),
        )
        .await;
        // A's claude is process 2 (start 1); B's claude is process 3 (start 2). Each shell
        // position keeps its start time while the other agent calls.
        let a_hops = vec![
            hop("pernix", Some(&handle(A)), false),
            hidden("zsh"),
            hop("claude", Some(&handle(A)), false),
            at(hidden("zsh"), 2),
        ];
        let b_hops = vec![
            hop("pernix", Some(&handle(A)), false),
            hidden("zsh"),
            hidden("zsh"),
            at(hop("claude", Some(&handle(A)), false), 2),
            hidden("zsh"),
        ];
        c.set(a_hops.clone());
        d.clock.advance(2_000);
        to_code_review(&d, &human(&d, &s), &id, A).await;
        c.set(b_hops.clone());
        d.clock.advance(2_000);
        acted(&agent(&d, A), &id, "two-b1").await;
        new_handle(&d, A, "d4").await;
        c.set(a_hops);
        let (actor, _) = acted(&agent(&d, A), &id, "two-a2").await;
        assert_eq!(actor["agent"]["handle"], handle(A), "A after the change");
        c.set(b_hops);
        let (actor, _) = acted(&agent(&d, A), &id, "two-b2").await;
        assert_eq!(actor["agent"]["handle"], handle(A), "B after the change");
        let rep = md(&human(&d, &s), &id, "review.md", "report\n").await;
        let review = json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": "01".repeat(20)});
        let r = cmd(&agent(&d, A), &id, "two-rv", &review).await;
        assert_eq!(err(&r, 403)["kind"], "rule", "{}", text(&r));
        assert!(text(&r).contains("not independent"), "{}", text(&r));
        d.stop();
    }

    /// R5.1, R5.2, R6.4: a later agent in the same shell, its `claude` with another start time,
    /// is refused on read, write and ack, with the new-terminal text. Nothing is changed.
    #[tokio::test(flavor = "current_thread")]
    async fn later_agent_in_the_shell_is_refused() {
        let (mut d, c, s, id) = world(
            "seat-later",
            &[("wt-a1", None), ("wt-b2", None)],
            false,
            agent_hops(A),
        )
        .await;
        d.clock.advance(2_000);
        acted(&agent(&d, A), &id, "l0").await;
        new_handle(&d, A, "d4").await;
        c.set(later_hops(A));
        d.clock.advance(2_000);
        let (items, file) = (
            item(&human(&d, &s), &id).await,
            std::fs::read(d.data.join(pernix_engine::identity::FILE)).expect("identities"),
        );
        for (what, r) in later_answers(&d, &id).await {
            let (v, msg) = refusal(&r);
            assert_eq!(v["reason"], "no-row", "{what}: {v}");
            assert!(
                msg.contains("gave this terminal a new handle"),
                "{what}: {msg}"
            );
            assert!(msg.contains("NEW terminal"), "{what}: {msg}");
        }
        assert_eq!(item(&human(&d, &s), &id).await, items, "history");
        assert_eq!(
            std::fs::read(d.data.join(pernix_engine::identity::FILE)).expect("identities"),
            file,
            "identities.json"
        );
        d.stop();

        // The row already has the new handle, the daemon has not read it: the first command of
        // the later agent forces the read and is refused the same way.
        let (mut e, c, _s, id) = world(
            "seat-later-unread",
            &[("wt-a1", None), ("wt-b2", None)],
            false,
            agent_hops(A),
        )
        .await;
        e.clock.advance(2_000);
        acted(&agent(&e, A), &id, "u0").await;
        let mut t = terminals(&e);
        for row in t["terminals"].as_array_mut().expect("rows") {
            if row["tabId"] == json!("tab-a1") {
                row["handle"] = json!(handle("d4"));
            }
        }
        set_terminals(&e, &t);
        c.set(later_hops(A));
        e.clock.advance(2_000);
        let r = agent(&e, A).get("/api/board").await;
        let (v, msg) = refusal(&r);
        assert_eq!(v["reason"], "no-row", "unread: {v}");
        assert!(msg.contains("NEW terminal"), "unread: {msg}");
        e.stop();
    }

    /// The later agent's read, write and watch ack, in that order.
    async fn later_answers(d: &Daemon, id: &str) -> Vec<(&'static str, support::Reply)> {
        let board = agent(d, A).get("/api/board").await;
        let write = cmd(
            &agent(d, A),
            id,
            "lw",
            &json!({"kind": "open-thread", "body": "lw", "needsReply": false, "images": [], "cites": []}),
        )
        .await;
        let ack = agent(d, A).post_json("/api/watch/acks", &json!({})).await;
        vec![("read", board), ("write", write), ("ack", ack)]
    }
}
