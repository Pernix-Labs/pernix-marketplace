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
    one_repo(&d, "alice", &[A, "b2", "e5", "f6", "f7", "00", "01", "c9"]);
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
    // Foreman: `00` coordinates a run; `01` coordinates one too but is a dispatched worker.
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle("00"));
    runs["runs"][1]["coordinator_handle"] = json!(handle("01"));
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

    let id = create(&agent(&d, A), "c1", "one-off", "Who").await;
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
    // Model absent from the claim: `unknown`; a claimed foreman bit does not exist.
    let bare = d.cli().header(
        "x-pernix-terminal",
        &format!("{} tab-c9:leaf-c9 wt-c9", handle("c9")),
    );
    let (u, _) = who(&bare, "t5").await;
    assert_eq!(
        (u["agent"]["model"].as_str(), &u["agent"]["foreman"]),
        (Some("unknown"), &json!(false))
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
    t["terminals"].as_array_mut().expect("rows").push(row);
    set_terminals(&d, &t);
    // Past the 2 s `read_now` rate limit of the refusals above (injected monotonic clock).
    d.clock.advance(3_000);
    let (late, _) = who(&agent(&d, "77"), "t6").await;
    assert_eq!(late["agent"]["handle"], handle("77"));

    // Start's assignee foreman bit comes from the runs roots, never the request (R4.6).
    let h = human(&d, &session);
    for (k, n, claimed, want) in [("s1", A, true, false), ("s2", "00", false, true)] {
        let x = create(&h, k, "one-off", "Assigned").await;
        let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
        ok(&cmd(&h, &x, "m0", &am).await);
        ok(&cmd(&h, &x, "m1", &mv("planned")).await);
        let mut a = actor(n);
        a["foreman"] = json!(claimed);
        let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
            "dispatch": "ctx_000000000001", "task": "task_000000000001", "worktree": "/wt/a1",
            "actor": a}}});
        let r = ok(&cmd(&h, &x, "m2", &start).await);
        let actors = r["itemView"]["actors"].to_string();
        let row = r["itemView"]["actors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["agent"]["handle"] == handle(n))
            .cloned()
            .unwrap_or_else(|| panic!("{actors}"));
        assert_eq!(row["agent"]["foreman"], want, "{n}: {actors}");
    }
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
    let id = create(&h, "c1", "one-off", "Ch").await;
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
    let probe = std::env::temp_dir().join(format!("pnx-uid-{me}"));
    std::fs::write(&probe, b"").expect("probe");
    let file_uid = std::fs::metadata(&probe).expect("meta").uid();
    let _ = std::fs::remove_file(&probe);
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

/// Peer inside an Orca terminal (env on an intermediate parent), claim absent or stripped:
/// `NotVerified`, never `Human` (R4.10). Windows reads images, not env: unix only.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn peer_inside_orca_without_claim_is_refused() {
    let mut d = Daemon::new("actors-peer");
    d.start();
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
