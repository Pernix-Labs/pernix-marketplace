//! Agents that wait for the person, end to end (wait-permission "Integration tests"; R1, R3,
//! R4, R6, R9): fake Orca, scratch data dir, the foreman `00`, the coordinator `01` with an open
//! assignment and a run worker `02` of the coordinator's run. Orca state comes from scripted
//! `worktree.ps` and `orchestration.workerList` fixtures and test-triggered reads.

mod support;

use std::ffi::OsString;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon};

const FM: &str = "00";
const CO: &str = "01";
const WK: &str = "02";
/// The coordinator's run, the worker's. The foreman coordinates the first recorded run.
const RUN2: &str = "run_6051e18af376";
/// The coordinator's worktree in Orca.
const WT: &str = "r1::/wt/one";
/// The worker's dispatch.
const WD: &str = "ctx_00000000000a";
/// Orca's `agentWait.since` of the coordinator's question: 2026-12-25 13:34 UTC.
const SINCE: i64 = 1_798_205_640_000;
const SINCE2: i64 = SINCE + 60_000;
/// Past the read-now spacing and the bell settle.
const STEP: u64 = 2_500;

/// Foreman `00` coordinates the first recorded run, coordinator `01` (worktree `WT`) coordinates `RUN2`, worker
/// `02`; no agent waits, no worker row. Returns once the first Orca read is in.
async fn world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[FM, CO, WK]);
    let path = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for row in t["terminals"].as_array_mut().unwrap() {
        if row["handle"] == handle(CO).as_str() {
            row["worktreeId"] = json!(WT);
        }
    }
    std::fs::write(&path, t.to_string()).unwrap();
    let mut runs = fixture("orchestration.runList.json");
    let mut second = runs["runs"][1].clone();
    runs["runs"][0]["coordinator_handle"] = json!(handle(FM));
    second["coordinator_handle"] = json!(handle(CO));
    runs["runs"] = json!([runs["runs"][0].clone(), second]);
    assert_eq!(runs["runs"][1]["id"], RUN2);
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .unwrap();
    ps(&d, None, None);
    workers(&d, None);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    until(&d, &h, "/api/board", |_| true).await;
    (d, session)
}

/// A waiting agent row (`agent-*` reason, `since`) or an answered one (`agentWait: null`).
fn row(n: &str, wait: Option<(&str, i64)>) -> Value {
    let w = wait.map_or(
        Value::Null,
        |(reason, since)| json!({"source": "prompt-text", "reason": reason, "since": since}),
    );
    json!({"paneKey": format!("tab-{n}:leaf-{n}"), "state": "working", "agentType": "claude",
        "agentWait": w})
}

/// `worktree.ps`: the coordinator's and the worker's agent rows in `WT`.
fn ps(d: &Daemon, co: Option<(&str, i64)>, wk: Option<(&str, i64)>) {
    let wt = json!({"worktreeId": WT, "repoId": REPO, "path": "/wt/one",
        "agents": [row(CO, co), row(WK, wk)]});
    let v = json!({"worktrees": [wt], "truncated": false, "totalCount": 1});
    std::fs::write(d.fixtures.join("worktree.ps.json"), v.to_string()).expect("ps");
}

/// `orchestration.workerList`: the worker of `RUN2` with dispatch status `status`, or none.
fn workers(d: &Daemon, status: Option<&str>) {
    let rows: Vec<Value> = status
        .iter()
        .map(|s| {
            json!({"dispatchId": WD, "taskId": "task_00000000000a", "runId": RUN2,
                "agentTerminalHandle": handle(WK), "dispatchStatus": s,
                "projection": {"outcome": if *s == "failed" { "failed" } else { "in_progress" }}})
        })
        .collect();
    let v = json!({"page": {"hasMore": false, "limit": 5000, "nextCursor": null,
        "total": rows.len()}, "workers": rows});
    std::fs::write(
        d.fixtures.join("orchestration.workerList.json"),
        v.to_string(),
    )
    .expect("workers");
}

/// Asks for an Orca read until `GET path` as `c` answers 200 with `done(body)`.
async fn until(d: &Daemon, c: &Client, path: &str, done: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let r = c.get(path).await;
        if r.status == 200 {
            let v: Value = serde_json::from_slice(&r.body).expect("json");
            if done(&v) {
                return v;
            }
        }
        assert!(Instant::now() < end, "{path} never done: {}", text(&r));
        d.clock.advance(STEP);
        c.post_json("/api/orca/read-now", &json!({})).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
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

/// Planned Task, started by the foreman with the coordinator's terminal: an open assignment.
async fn assigned(d: &Daemon, h: &Client) -> String {
    let id = create(h, "c-open", "task", "Open").await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(h, &id, "am-open", &am).await);
    ok(&cmd(h, &id, "pl-open", &mv("planned")).await);
    let fm = agent(d, FM);
    let check = json!({"key": "start-check", "capacityOverride": null, "phase": "check"});
    let plan = ok(&fm
        .post_json(&format!("/api/items/{id}/start"), &check)
        .await);
    let record = json!({"key": "start-ctx_000000000001", "capacityOverride": null,
        "phase": "record", "lease": plan["lease"], "receipt": {"dispatch": "ctx_000000000001",
        "task": "task_000000000001", "terminal": handle(CO), "state": "ready"}});
    ok(&fm
        .post_json(&format!("/api/items/{id}/start"), &record)
        .await);
    id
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

/// The watch frames whose `kind` is `kind`.
fn of(frames: &[(String, Value)], kind: &str) -> Vec<Value> {
    frames
        .iter()
        .filter(|f| f.1["kind"] == kind)
        .map(|f| f.1.clone())
        .collect()
}

/// Whether `v` (item view or board entry) carries `waiting-human` / `agent-blocked`.
fn blocked(v: &Value) -> bool {
    v["flags"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|f| f["kind"] == "waiting-human" && f["reason"].to_string().contains("agent-blocked"))
}

/// The board entry of `id`.
async fn entry(c: &Client, id: &str) -> Value {
    let b = ok(&c.get("/api/board").await);
    b["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("{id} not on the board: {b}"))
}

/// The `start-blocked` ops of the item's history.
fn start_blocked(v: &Value) -> Vec<Value> {
    v["history"]
        .as_array()
        .expect("history")
        .iter()
        .filter_map(|e| e["op"].get("start-blocked").cloned())
        .collect()
}

/// In-process `pernix --data-dir <data> <args>` as terminal `n` in worktree `wt`: (exit code,
/// stdout, stderr). The fake CLI build runs only the scratch fake-orca.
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

/// Steps 1, 3, 5 and 2: the coordinator waits (item `waits`, flag, board `wait`, one foreman
/// line, none to the assignee), the same `since` after a restart sends nothing, the CLI shows
/// it, the answered row clears it all and sends nothing.
#[tokio::test(flavor = "current_thread")]
async fn coordinator_wait_shows_and_clears() {
    let (mut d, session) = world("waits-coord").await;
    let h = human(&d, &session);
    let id = assigned(&d, &h).await;
    // Watch keys: the foreman on the board, the coordinator on its own items.
    drain(&agent(&d, FM), "board=set&").await;
    drain(&coord(&d), "").await;

    // 1. A waiting row of the open assignment.
    ps(&d, Some(("agent-approval-prompt", SINCE)), None);
    let path = format!("/api/items/{id}");
    let v = until(&d, &h, &path, |v| v["waits"].is_array()).await;
    let want = json!([{"role": "coordinator", "agent": "claude", "model": "opus-5.5",
        "kind": "permission", "since": SINCE, "terminal": handle(CO),
        "dispatch": "ctx_000000000001"}]);
    assert_eq!(v["waits"], want, "{v}");
    assert!(blocked(&v), "{}", v["flags"]);
    let e = entry(&h, &id).await;
    assert_eq!(e["wait"], want[0], "{e}");
    assert!(blocked(&e), "{}", e["flags"]);
    let all = drain(&agent(&d, FM), "").await;
    let fm = of(&all, "wait");
    assert_eq!(fm.len(), 1, "{all:?}");
    assert_eq!(fm[0]["detail"]["wait"]["wait"], want[0], "{fm:?}");
    assert_eq!(
        of(&drain(&coord(&d), "").await, "wait"),
        Vec::<Value>::new()
    );

    // 3. The same question after a pernixd restart: no second foreman line.
    d.stop();
    d.start();
    let h = human(&d, &session);
    let v = until(&d, &h, &path, |v| v["waits"].is_array()).await;
    assert_eq!(v["waits"], want, "{v}");
    assert_eq!(
        of(&drain(&agent(&d, FM), "").await, "wait"),
        Vec::<Value>::new()
    );

    // 5. CLI parity: the `Waiting` block and `waits`.
    let (code, out, err) = pernix(&d, CO, WT, &["item", "show", &id]).await;
    assert_eq!(code, 0, "{err}");
    let line = format!(
        "\nWaiting\ncoordinator · claude · opus-5.5 · permission · since 2026-12-25T13:34:00Z · {}\n",
        handle(CO)
    );
    assert!(out.contains(&line), "{out}");
    let (code, out, err) = pernix(&d, CO, WT, &["item", "show", &id, "--json"]).await;
    assert_eq!(code, 0, "{err}");
    let j: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(j["waits"], want, "{out}");

    // 2. Answered: `waits`, flag and `wait` gone, no line.
    ps(&d, None, None);
    let v = until(&d, &h, &path, |v| v.get("waits").is_none()).await;
    assert!(!blocked(&v), "{}", v["flags"]);
    let e = entry(&h, &id).await;
    assert!(e.get("wait").is_none() && !blocked(&e), "{e}");
    assert_eq!(
        of(&drain(&agent(&d, FM), "").await, "wait"),
        Vec::<Value>::new()
    );
    assert_eq!(
        of(&drain(&coord(&d), "").await, "wait"),
        Vec::<Value>::new()
    );
}

/// Step 4: a run worker of the coordinator waits, then its dispatch fails: one `start-blocked`
/// history line, one watch line each to the assignee and the foreman, none after a restart.
#[tokio::test(flavor = "current_thread")]
async fn worker_failed_while_waiting_is_recorded_once() {
    let (mut d, session) = world("waits-worker").await;
    let h = human(&d, &session);
    let id = assigned(&d, &h).await;
    drain(&agent(&d, FM), "board=set&").await;
    drain(&coord(&d), "").await;
    // `pernix role start` wrote the role file (D7).
    let roles = d.data.join("role-starts");
    std::fs::create_dir_all(&roles).unwrap();
    std::fs::write(roles.join(handle(WK)), format!("{id} architect\n")).unwrap();

    workers(&d, Some("dispatched"));
    ps(&d, None, Some(("agent-trust-workspace", SINCE2)));
    let path = format!("/api/items/{id}");
    let v = until(&d, &h, &path, |v| v["waits"].is_array()).await;
    let want = json!({"role": "architect", "agent": "claude", "kind": "trust", "since": SINCE2,
        "terminal": handle(WK), "dispatch": WD});
    assert_eq!(v["waits"], json!([want]), "{v}");
    let fm = of(&drain(&agent(&d, FM), "").await, "wait");
    assert_eq!(fm.len(), 1, "{fm:?}");

    // The dispatch fails while the agent still waits.
    workers(&d, Some("failed"));
    let v = until(&d, &h, &path, |v| !start_blocked(v).is_empty()).await;
    let line = json!({"role": "architect", "agent": "claude", "dispatch": WD,
        "reason": "failed", "kind": "trust", "terminal": handle(WK)});
    assert_eq!(start_blocked(&v), vec![line.clone()], "{v}");
    for c in [agent(&d, FM), coord(&d)] {
        let got = of(&drain(&c, "").await, "start-blocked");
        assert_eq!(got.len(), 1, "{got:?}");
    }

    // After a pernixd restart: no second history line, no second watch line.
    d.stop();
    d.start();
    let h = human(&d, &session);
    let v = until(&d, &h, &path, |v| {
        v["assignments"][0]["liveness"]["observedAgeMs"].is_number()
    })
    .await;
    assert_eq!(start_blocked(&v), vec![line], "{v}");
    for c in [agent(&d, FM), coord(&d)] {
        assert_eq!(
            of(&drain(&c, "").await, "start-blocked"),
            Vec::<Value>::new()
        );
    }
}
