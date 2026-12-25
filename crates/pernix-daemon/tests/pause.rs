//! Pause agents per project end to end (pause-agents "Integration tests", C5, C6; R3.1, R3.7,
//! R4.1, R5.3): fake-orca, scratch data dir, the foreman `00` and the coordinator `01` with an
//! open assignment in Orca project `proj`. Rings are read from `fake-orca.log`; the
//! injected clock moves only when a test says so.

mod support;

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pernix_orca::bell::{self, Mailbox, Ring};
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon};

const FM: &str = "00";
const CO: &str = "01";
/// The items' project, the Orca name of the project of repo `r1`: the pause key.
const PROJECT: &str = "proj";
const REASON: &str = "Orca Restart";
/// The recorded run whose coordinator the foreman is.
const RUN: &str = "run_ef4146b6df13";
/// The coordinator's worktree in Orca, under repo `r1`.
const WT: &str = "r1::/wt/one";
/// Past the 60 s spacing between two rings of one key.
const SPACING: u64 = 61_000;
/// Past the 2 s bell settle.
const SETTLE: u64 = 2_500;

/// Foreman `00` (root run coordinator), coordinator `01` in worktree `WT`, repo `r1` in
/// project `PROJECT`; returns once the project is served.
async fn world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[FM, CO]);
    let path = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for row in t["terminals"].as_array_mut().unwrap() {
        if row["handle"] == handle(CO).as_str() {
            row["worktreeId"] = json!(WT);
        }
    }
    std::fs::write(&path, t.to_string()).unwrap();
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle(FM));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .unwrap();
    let mut p = fixture("project.list.json");
    p["projects"][0]["displayName"] = json!(PROJECT);
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).unwrap();
    ok_rules(&d);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let end = Instant::now() + Duration::from_secs(10);
    while h
        .get(&format!("/api/project?project={PROJECT}"))
        .await
        .status
        != 200
    {
        assert!(Instant::now() < end, "project {PROJECT} never served");
        h.post_json("/api/orca/read-now", &json!({})).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    (d, session)
}

/// fake-orca answers every doorbell to both mailboxes with the `ok` receipt.
fn ok_rules(d: &Daemon) {
    let ok = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../pernix-orca/tests/fixtures/bell/ok.json");
    let mut cfg = String::new();
    for to in [Mailbox::run(RUN), Mailbox::term(&handle(CO))] {
        for events in 1..=16 {
            let mut buf = String::new();
            let r = Ring {
                to: to.clone().expect("mailbox"),
                events,
            };
            let argv = bell::argv(&r, &mut buf).join(" ");
            writeln!(cfg, "{argv}\t{}\t0", ok.display()).expect("write");
        }
    }
    std::fs::write(d.orca_cli.with_file_name("fake-orca.cfg"), cfg).expect("cfg");
}

/// The coordinator's claim: its row sits in `WT`, not `wt-01`.
fn coord(d: &Daemon) -> Client {
    d.cli()
        .header(
            "x-pernix-terminal",
            &format!("{} tab-{CO}:leaf-{CO} {WT}", handle(CO)),
        )
        .header("x-pernix-agent", "claude opus-5")
}

/// Planned Task with a matrix agent and model.
async fn planned(h: &Client, title: &str) -> String {
    let id = create(h, &format!("c-{title}"), "task", title).await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(h, &id, &format!("am-{title}"), &am).await);
    ok(&cmd(h, &id, &format!("pl-{title}"), &mv("planned")).await);
    id
}

fn check() -> Value {
    json!({"key": "start-check", "capacityOverride": null, "phase": "check"})
}

/// The foreman starts `id` with the coordinator as its terminal: an open agent assignment.
async fn assign(d: &Daemon, id: &str) {
    let fm = agent(d, FM);
    let plan = ok(&fm
        .post_json(&format!("/api/items/{id}/start"), &check())
        .await);
    let record = json!({"key": "start-ctx_000000000001", "capacityOverride": null,
        "phase": "record", "lease": plan["lease"], "receipt": {"dispatch": "ctx_000000000001",
        "task": "task_000000000001", "terminal": handle(CO), "state": "ready"}});
    ok(&fm
        .post_json(&format!("/api/items/{id}/start"), &record)
        .await);
}

fn orca_log(d: &Daemon) -> PathBuf {
    d.orca_cli.with_file_name("fake-orca.log")
}

/// The `--to` mailbox of every doorbell send so far, oldest first.
fn sends(d: &Daemon) -> Vec<String> {
    std::fs::read_to_string(orca_log(d))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("orchestration send "))
        .filter_map(|l| l.split(" --to ").nth(1)?.split([' ', '\t']).next())
        .map(str::to_owned)
        .collect()
}

/// No ring in flight on any key.
fn folded(d: &Daemon) -> bool {
    let core = d.running.as_ref().expect("up").core().expect("core");
    let c = core
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    c.watch().state().keys.values().all(|k| !k.bell.inflight)
}

/// Moves the clock past the settle until `n` sends show, folded.
async fn settle(d: &Daemon, n: usize) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        d.clock.advance(SETTLE);
        let s = sends(d);
        if s.len() >= n && folded(d) {
            return s;
        }
        assert!(Instant::now() < end, "no send {n}: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// `GET /api/events?<query>drain=1` as `c`, acked: the `(event, data)` frames before `state`.
async fn drain(c: &Client, query: &str) -> Vec<(String, Value)> {
    let r = c.get(&format!("/api/events?{query}drain=1")).await;
    assert_eq!(r.status, 200, "{}", text(&r));
    let body = String::from_utf8(r.body.to_vec()).expect("utf-8");
    let frames: Vec<(String, Value)> = body
        .split("\n\n")
        .filter(|f| !f.trim().is_empty() && !f.starts_with(':'))
        .map(parse_frame)
        .collect();
    let watch = frames
        .iter()
        .find(|f| f.0 == "hello")
        .map(|f| f.1["watch"].clone())
        .expect("hello");
    let ids: Vec<&Value> = frames
        .iter()
        .filter_map(|f| f.1.get("id").filter(|i| i.get("item").is_some()))
        .collect();
    let r = c
        .post_json(
            "/api/watch/acks",
            &json!({"watch": watch, "events": ids, "caughtUp": true}),
        )
        .await;
    assert_eq!(r.status, 204, "{}", text(&r));
    frames
}

/// In-process `pernix --data-dir <data> <args>` as terminal `n` in worktree `wt`, on a blocking
/// thread: (exit code, stdout, stderr). The fake CLI build runs only `PERNIX_TEST_ORCA`, the
/// scratch fake-orca; it never reads `PATH` or the installed app for `orca`.
async fn pernix(d: &Daemon, n: &str, wt: &str, args: &[&str]) -> (u8, String, String) {
    let home = d.scratch.root.join("home");
    let env = pernix_cli::Env {
        home: Some(home.clone().into()),
        userprofile: Some(home.into()),
        path: std::env::var_os("PATH").map(|p| support::no_orca_path(&p)),
        pernix_test_orca: Some(d.orca_cli.clone().into()),
        orca_terminal_handle: Some(handle(n).into()),
        orca_pane_key: Some(format!("tab-{n}:leaf-{n}").into()),
        orca_worktree_id: Some(wt.into()),
        pernix_agent: Some("claude".into()),
        pernix_model: Some("opus-5".into()),
        ..pernix_cli::Env::default()
    };
    let argv: Vec<OsString> = ["pernix".into(), "--data-dir".into(), d.data.clone().into()]
        .into_iter()
        .chain(args.iter().map(OsString::from))
        .collect();
    tokio::task::spawn_blocking(move || {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = pernix_cli::run(argv, &env, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    })
    .await
    .expect("join pernix")
}

/// Both watch keys exist with nothing owed: the foreman watches the board, the coordinator
/// its own items. Returns the send count once quiet.
async fn quiet(d: &Daemon) -> usize {
    drain(&agent(d, FM), "board=set&").await;
    drain(&coord(d), "").await;
    let n = settle(d, 0).await.len();
    drain(&agent(d, FM), "").await;
    drain(&coord(d), "").await;
    n
}

async fn pause(h: &Client) {
    let r = h
        .post_json(
            "/api/pauses",
            &json!({"projects": [PROJECT], "reason": REASON}),
        )
        .await;
    assert_eq!(ok(&r)["pauses"][0]["project"], PROJECT);
}

/// Steps 1, 2, 3 and 5: pause rings the foreman and the coordinator once each, the drain prints
/// the pause line, a start is refused, the coordinator's call carries the stderr line; resume
/// rings again, the drain prints the resume line, a start is allowed.
#[tokio::test(flavor = "current_thread")]
async fn pause_rings_refuses_and_resumes() {
    let (d, session) = world("pause-path").await;
    let h = human(&d, &session);
    let open = planned(&h, "Open").await;
    assign(&d, &open).await;
    let next = planned(&h, "Next").await;
    let n0 = quiet(&d).await;

    // 1. One ring per mailbox; the foreman's drain prints the pause line.
    pause(&h).await;
    let s = settle(&d, n0 + 2).await;
    let mut rung = s[n0..].to_vec();
    rung.sort();
    let mut want = vec![format!("run:{RUN}"), handle(CO)];
    want.sort();
    assert_eq!(rung, want, "{s:?}");
    let (code, out, _) = pernix(&d, FM, &format!("wt-{FM}"), &["watch", "--drain"]).await;
    assert_eq!(code, 0, "{out}");
    let tail = format!(
        ": {REASON}. Finish the current step, commit finished work, leave no half-written file, \
         start nothing new, end the turn and wait for resume."
    );
    assert!(
        out.lines()
            .any(|l| l.starts_with(&format!("{PROJECT} pause by you at ")) && l.ends_with(&tail)),
        "{out}"
    );
    let (code, out, _) = pernix(&d, CO, WT, &["watch", "--drain"]).await;
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&tail), "{out}");

    // 2. A start in the paused project: exit 10 with the R4.1 text, nothing spawned.
    let (code, _, err) = pernix(&d, FM, &format!("wt-{FM}"), &["item", "start", &next]).await;
    assert_eq!(code, 10, "{err}");
    assert!(
        err.contains(&format!(
            "Agents are paused in {PROJECT}: {REASON}. Resume the project first."
        )),
        "{err}"
    );
    assert_eq!(item(&h, &next).await["status"], "planned");

    // 3. The coordinator's call: the stderr line once, the exit code its own.
    let (code, _, err) = pernix(&d, CO, WT, &["item", "show", &open]).await;
    assert_eq!(code, 0, "{err}");
    let paused = format!("Agents are paused in {PROJECT}: {REASON}. Wait for resume.");
    assert_eq!(err.matches(&paused).count(), 1, "{err}");

    // 5. Resume: one more ring per mailbox, the resume line, a start allowed again. The clock
    // first passes the bell spacing after the pause rings.
    d.clock.advance(SPACING);
    let r = h
        .post_json("/api/pauses/resume", &json!({"projects": [PROJECT]}))
        .await;
    assert_eq!(ok(&r)["pauses"], json!([]));
    let s = settle(&d, n0 + 4).await;
    let mut rung = s[n0 + 2..].to_vec();
    rung.sort();
    assert_eq!(rung, want, "{s:?}");
    let (code, out, _) = pernix(&d, FM, &format!("wt-{FM}"), &["watch", "--drain"]).await;
    assert_eq!(code, 0, "{out}");
    assert!(
        out.lines()
            .any(|l| l.starts_with(&format!("{PROJECT} resume by you at "))
                && l.ends_with(". Drain your watch lines and go on from where you stopped.")),
        "{out}"
    );
    let plan = ok(&agent(&d, FM)
        .post_json(&format!("/api/items/{next}/start"), &check())
        .await);
    assert!(plan["lease"].is_string(), "{plan}");

    // 6. API-1 (review round 1): a 4 KiB reason with an umlaut and a line break still lets the
    // coordinator's calls run (header cut: core.rs `paused_line_cuts_long_reason`); the watch
    // line keeps the full reason. `PAUSED` holds this process's first line, so no text check.
    let reason = format!("Grün\nstop {}", "x".repeat(4096));
    let r = h
        .post_json(
            "/api/pauses",
            &json!({"projects": [PROJECT], "reason": reason}),
        )
        .await;
    assert_eq!(ok(&r)["pauses"][0]["reason"], reason.as_str());
    let (code, _, err) = pernix(&d, CO, WT, &["item", "show", &open]).await;
    assert_eq!(code, 0, "{err}");
    let (code, out, err) = pernix(&d, CO, WT, &["watch", "--drain"]).await;
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(&"x".repeat(4096)), "{out}");
}

/// Step 4: the daemon stops after `POST /api/pauses` and before any ring; after the restart the
/// first Orca change still rings both mailboxes, and the foreman drains the pause line.
#[tokio::test(flavor = "current_thread")]
async fn restart_after_store_still_rings() {
    let (mut d, session) = world("pause-restart").await;
    let h = human(&d, &session);
    let open = planned(&h, "Open").await;
    assign(&d, &open).await;
    let n0 = quiet(&d).await;
    pause(&h).await;
    assert!(folded(&d));
    assert_eq!(sends(&d).len(), n0, "rang before the restart");
    d.stop();
    d.start();
    let h = human(&d, &session);
    let r = h.post_json("/api/orca/read-now", &json!({})).await;
    assert!(r.status < 300, "{}", text(&r));
    let s = settle(&d, n0 + 2).await;
    let mut rung = s[n0..].to_vec();
    rung.sort();
    let mut want = vec![format!("run:{RUN}"), handle(CO)];
    want.sort();
    assert_eq!(rung, want, "{s:?}");
    let got = drain(&agent(&d, FM), "").await;
    let p = got
        .iter()
        .find(|f| f.0 == "pause")
        .unwrap_or_else(|| panic!("{got:?}"));
    assert_eq!(p.1["project"], PROJECT, "{p:?}");
    assert_eq!(p.1["reason"], REASON, "{p:?}");
}
