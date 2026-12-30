//! Every command kind through `POST /api/items/{id}/commands` (R6.1, R17.4): happy path and one
//! rejection each, idempotent retry and conflict, create retry across a restart, save failures
//! (foreign login, sealed) leave board, history and events unchanged (R1.5).

mod support;

use std::collections::BTreeSet;

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon};

const A: &str = "a1"; // implementer (AS)
const B: &str = "b2"; // reviewer (RV)
const C: &str = "c3"; // Spike assignee
const D: &str = "d4"; // QA runner

/// Every `CommandKind` tag (`CmdTag` minus `Create`).
const TAGS: [&str; 61] = [
    "move",
    "start",
    "request-start",
    "cancel-start-request",
    "restart",
    "override",
    "edit-title",
    "edit-description",
    "edit-agent-model",
    "edit-effort",
    "edit-type",
    "add-dependency",
    "remove-dependency",
    "set-skips",
    "set-auto-approve",
    "set-auto-merge",
    "grant-merge",
    "revoke-merge",
    "add-attachment",
    "upload-doc",
    "submit-doc",
    "approve-doc",
    "add-note",
    "edit-note",
    "delete-note",
    "request-changes",
    "open-thread",
    "reply",
    "resolve-thread",
    "reopen-thread",
    "record-branch",
    "record-push",
    "record-review",
    "record-run",
    "waive-case",
    "record-ci",
    "record-conflict",
    "record-merged",
    "record-verdict",
    "record-cleanup",
    "end-assignment",
    "pause",
    "resume",
    "record-ruling",
    "dag",
    "record-dispatch",
    "record-pr",
    "request-merge",
    "record-merge-refused",
    "declare-qa",
    "record-spike-report",
    "accept-spike",
    "set-role-agent",
    "edit-priority",
    "edit-size",
    "edit-category",
    "record-closed",
    "decide-doc",
    "wait",
    "record-nudge",
    "record-wait-end",
];

/// `System`-only kinds (P2 "Command actors"): no client acts as `System` (NG9, R4.11), so over
/// HTTP they have a rejection only.
const SYSTEM_ONLY: [&str; 7] = [
    "record-ci",
    "record-conflict",
    "record-merged",
    "record-merge-refused",
    "record-closed",
    "record-nudge",
    "record-wait-end",
];

/// `dag` over `/commands` is override only (spec-engine D7), which needs a materialized DAG with an
/// escalated coord; its happy path is in `pernix-engine/tests/dag.rs`, here it has rejections only.
/// `grant-merge` needs CI green, which only `System` records (R2-12); its HTTP happy path is
/// `ci_recorder.rs::grant_merge_and_approve_after_recorded_green` (CI green through `fake-gh`).
/// `decide-doc` needs an open doc decision, which this walk never makes; its happy path is in
/// `pernix-cli/tests/commands.rs` (`doc_decide_exit_codes`), here it has rejections only.
const NO_HAPPY_PATH: [&str; 3] = ["dag", "grant-merge", "decide-doc"];

fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(20)
}

/// Sends commands and records every accepted body by kind.
struct Walk {
    done: BTreeSet<String>,
    bodies: Vec<Value>,
    n: u32,
}

impl Walk {
    async fn ok(&mut self, c: &Client, id: &str, body: Value) -> Value {
        self.n += 1;
        let r = cmd(c, id, &format!("w{}", self.n), &body).await;
        assert_eq!(r.status, 200, "{body}: {}", text(&r));
        self.done
            .insert(body["kind"].as_str().expect("kind").to_owned());
        self.bodies.push(body);
        r.json()
    }
}

fn post(body: &str) -> Value {
    json!({"body": body, "needsReply": false, "images": [], "cites": []})
}

fn merged(mut a: Value, kind: &str) -> Value {
    a["kind"] = json!(kind);
    a
}

#[tokio::test(flavor = "current_thread")]
async fn every_command_kind_happy_path_and_rejection() {
    let mut d = Daemon::new("cmds");
    // Claim-less CLI calls are `Human` on `cli-human`: the one channel `restart` takes here.
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A, B, C, D]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let (a, b, c, q) = (agent(&d, A), agent(&d, B), agent(&d, C), agent(&d, D));
    let mut w = Walk {
        done: BTreeSet::new(),
        bodies: Vec::new(),
        n: 0,
    };

    let x = create(&h, "cx", "task", "Walk").await;
    let y = create(&h, "cy", "task", "Follow-up").await;

    // Draft fields.
    w.ok(&h, &x, json!({"kind": "edit-title", "title": "Walk 2"}))
        .await;
    w.ok(
        &h,
        &x,
        json!({"kind": "edit-description", "description": "**d**"}),
    )
    .await;
    w.ok(&h, &x, json!({"kind": "edit-effort", "effort": "high"}))
        .await;
    w.ok(
        &h,
        &x,
        json!({"kind": "edit-type", "type": "spec", "size": "small"}),
    )
    .await;
    w.ok(&h, &x, json!({"kind": "edit-type", "type": "task"}))
        .await;
    w.ok(
        &h,
        &x,
        json!({"kind": "edit-priority", "priority": "high", "quote": null}),
    )
    .await;
    w.ok(&h, &x, json!({"kind": "edit-size", "size": "tiny"}))
        .await;
    w.ok(&h, &x, json!({"kind": "edit-category", "category": "bug"}))
        .await;
    w.ok(&h, &x, json!({"kind": "declare-qa", "needs": true}))
        .await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    w.ok(&h, &x, am).await;
    let dep = json!({"kind": "add-dependency", "target": y, "until": "merge"});
    w.ok(&h, &x, dep).await;
    w.ok(&h, &x, json!({"kind": "remove-dependency", "target": y}))
        .await;
    w.ok(&h, &y, json!({"kind": "declare-qa", "needs": false}))
        .await;
    let skips = json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "no cases"});
    w.ok(&h, &y, skips).await;
    w.ok(&h, &x, json!({"kind": "record-ruling", "quote": "ship it"}))
        .await;
    w.ok(
        &h,
        &x,
        json!({"kind": "set-role-agent", "role": "qa", "entry": {"agent": "claude"}, "quote": null}),
    )
    .await;

    // Threads (any actor; resolve by H or author).
    let t = w.ok(&a, &x, merged(post("question"), "open-thread")).await;
    let th = t["itemView"]["threads"][0]["id"]
        .as_str()
        .expect("thread")
        .to_owned();
    w.ok(
        &h,
        &x,
        json!({"kind": "reply", "thread": th, "post": post("answer")}),
    )
    .await;
    w.ok(
        &h,
        &x,
        json!({"kind": "resolve-thread", "thread": th, "note": "ok"}),
    )
    .await;
    w.ok(&a, &x, json!({"kind": "reopen-thread", "thread": th}))
        .await;

    // Attachments and notes on a custom markdown file.
    let file = md(&h, &x, "plan.md", "one\ntwo\n").await;
    let v = w.ok(&h, &x, merged(file, "add-attachment")).await;
    let at = attachment_id(&v, "plan.md");
    let add =
        json!({"kind": "add-note", "target": at, "lines": {"start": 1, "end": 2}, "body": "n"});
    let v = w.ok(&h, &x, add.clone()).await;
    let note = v["itemView"]["notes"][0]["id"]
        .as_str()
        .expect("note")
        .to_owned();
    w.ok(
        &h,
        &x,
        json!({"kind": "edit-note", "note": note, "body": "n2"}),
    )
    .await;
    w.ok(&h, &x, json!({"kind": "delete-note", "note": note}))
        .await;
    w.ok(&h, &x, add).await;
    w.ok(&h, &x, json!({"kind": "request-changes", "target": at}))
        .await;

    // Spec-only commands on a Spec item.
    let s = create(&h, "cs", "spec", "Spec").await;
    w.ok(
        &h,
        &s,
        json!({"kind": "set-auto-approve", "set": ["tasks"]}),
    )
    .await;
    w.ok(&h, &s, json!({"kind": "set-auto-merge", "on": true}))
        .await;
    let req = md(&h, &s, "requirements.md", "r\n").await;
    let hash = req["hash"].clone();
    let up = json!({"kind": "upload-doc", "doc": "requirements", "file": req});
    w.ok(&h, &s, up).await;
    w.ok(&h, &s, json!({"kind": "submit-doc", "doc": "requirements"}))
        .await;
    let approve = json!({"kind": "approve-doc", "doc": "requirements", "hash": hash, "via": "ui", "quote": null});
    w.ok(&h, &s, approve).await;

    // Spike: started with agent C, report by C, accepted by H.
    let sp = create(&h, "cp", "spike", "Spike").await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    w.ok(&h, &sp, am).await;
    w.ok(&h, &sp, mv("planned")).await;
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000d", "task": "task_00000000000d", "worktree": "/wt/c1",
        "actor": actor(C)}}});
    w.ok(&h, &sp, start).await;
    let rep = md(&c, &sp, "spike.md", "found\n").await;
    w.ok(
        &c,
        &sp,
        json!({"kind": "record-spike-report", "report": rep}),
    )
    .await;
    w.ok(&h, &sp, json!({"kind": "accept-spike", "noFollowUp": null}))
        .await;

    approve_cases(&h, &x, "tc", CASES).await;

    // Planned, started with agent A, paused and resumed.
    w.ok(&h, &x, mv("planned")).await;
    w.ok(&h, &x, json!({"kind": "request-start"})).await;
    let cancel = json!({"kind": "cancel-start-request", "reason": "not yet"});
    w.ok(&h, &x, cancel).await;
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": actor(A)}}});
    w.ok(&h, &x, start).await;
    w.ok(
        &h,
        &x,
        json!({"kind": "pause", "sha": null, "note": "lunch"}),
    )
    .await;
    w.ok(&h, &x, json!({"kind": "resume"})).await;
    // One hour after the start, by the daemon's own clock.
    let until = item(&h, &x).await["statusSince"].as_i64().unwrap() + 3_600_000;
    let wait = json!({"kind": "wait", "what": "load test", "until": until});
    w.ok(&a, &x, wait).await;
    // Restart (Q7 b1), CLI only: a new record for agent A, status unchanged.
    let restart = json!({"kind": "restart", "cause": "terminal gone", "start": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/a1",
        "actor": actor(A)}});
    let ui = err(&cmd(&h, &x, "restart-ui", &restart).await, 403);
    assert_eq!(ui["kind"], "channel-not-allowed", "{ui}");
    let v = w.ok(&d.cli(), &x, restart).await;
    assert_eq!(v["itemView"]["status"], "in-progress");
    // A later dispatch (E5): the open record ends superseded, a new one opens.
    let later = json!({"kind": "record-dispatch", "dispatch": "ctx_00000000000c",
        "task": "task_00000000000c", "worktree": "/wt/a1", "actor": actor(A)});
    let v = w.ok(&h, &x, later).await;
    assert_eq!(v["itemView"]["status"], "in-progress");
    w.ok(
        &a,
        &x,
        json!({"kind": "record-branch", "branch": "feat/walk"}),
    )
    .await;

    // Three rejected review rounds hold the cap; Override lifts it (R5.5).
    let review = async |w: &mut Walk, round: u8, verdict: &str| {
        let rep = md(&b, &x, &format!("review-{round}.md"), "report\n").await;
        let body =
            json!({"kind": "record-review", "report": rep, "verdict": verdict, "head": sha(round)});
        w.ok(&b, &x, body).await
    };
    for round in 1..=3u8 {
        w.ok(&a, &x, json!({"kind": "record-push", "sha": sha(round)}))
            .await;
        w.ok(&a, &x, mv("code-review")).await;
        review(&mut w, round, "changes-requested").await;
        if round < 3 {
            w.ok(&b, &x, mv("in-progress")).await;
        }
    }
    let v = w
        .ok(&h, &x, json!({"kind": "override", "reason": "one more"}))
        .await;
    assert_eq!(v["itemView"]["status"], "in-progress");
    w.ok(&a, &x, json!({"kind": "record-push", "sha": sha(4)}))
        .await;
    w.ok(&a, &x, mv("code-review")).await;
    review(&mut w, 4, "pass").await;
    w.ok(&a, &x, mv("qa")).await;

    // QA: D runs the approved cases, one FAIL(env) waived by H.
    let rep = md(&q, &x, "run.md", "ran\n").await;
    let body = json!({"kind": "record-run", "report": rep, "head": sha(4), "cases": [
        {"case": "TC1", "outcome": "pass", "waiver": null},
        {"case": "TC2", "outcome": {"fail": "env"}, "waiver": null}]});
    w.ok(&q, &x, body).await;
    let waive = json!({"kind": "waive-case", "run": 0, "case": "TC2",
        "waiver": {"reason": "env only", "followUp": y}});
    w.ok(&h, &x, waive).await;
    // The open PR linked before the move (E8); the move needs no `pr` then.
    w.ok(&a, &x, json!({"kind": "record-pr", "number": 7}))
        .await;
    let v = w.ok(&h, &x, mv("pr")).await;
    assert_eq!(v["itemView"]["pr"]["number"], 7, "{v}");

    // PR sub-states by H; `System`-only records are refused.
    // R2-12: approval and merge permission wait for CI green, recorded by `System` only.
    for (k, body) in [
        (
            "ap",
            json!({"kind": "record-verdict", "verdict": "approved"}),
        ),
        ("gm", json!({"kind": "grant-merge"})),
    ] {
        let r = cmd(&h, &x, k, &body).await;
        assert!(text(&r).contains("ci-not-green"), "{}", text(&r));
    }
    w.ok(
        &h,
        &x,
        json!({"kind": "record-verdict", "verdict": "changes"}),
    )
    .await;
    w.ok(&h, &x, json!({"kind": "revoke-merge"})).await;
    // CI is not green, so the daemon wants no merge and calls no `gh`.
    w.ok(&h, &x, json!({"kind": "request-merge"})).await;
    let sys = [
        json!({"kind": "record-ci", "head": sha(4), "ci": "green"}),
        json!({"kind": "record-conflict", "conflict": false}),
        json!({"kind": "record-merged", "sha": sha(4)}),
        json!({"kind": "record-merge-refused", "head": sha(4), "message": "refused"}),
        json!({"kind": "record-closed", "closed": true}),
        json!({"kind": "record-nudge", "to": "foreman", "why": "late", "step": "close"}),
        json!({"kind": "record-wait-end", "why": "later-turn"}),
    ];
    for (i, body) in sys.iter().enumerate() {
        let before = item(&h, &x).await["history"].clone();
        let e = err(&cmd(&h, &x, &format!("sys{i}"), body).await, 403);
        assert_eq!(e["kind"], "rule");
        assert!(e["detail"]["rule"]["actor-not-allowed"].is_object(), "{e}");
        assert_eq!(item(&h, &x).await["history"], before);
    }
    // Non-override DAG commands are refused at `/commands` (D7); override is the one plain form.
    let round = json!({"kind": "dag", "round": {"coord": "1", "sha": sha(4),
        "verifyTask": "task_00000000000c"}});
    let e = err(&cmd(&h, &x, "dag-round", &round).await, 400);
    assert_eq!(e["detail"]["bad-request"]["field"], "dag", "{e}");
    let dag_override = json!({"kind": "dag", "override": {"coord": "1", "reason": "one more"}});
    let decide = json!({"kind": "decide-doc", "doc": "design", "fits": true, "reason": "why"});
    w.ok(
        &h,
        &x,
        json!({"kind": "end-assignment", "reason": "done", "cause": null}),
    )
    .await;
    w.ok(
        &h,
        &x,
        json!({"kind": "record-cleanup", "fates": ["removed", "removed", "removed"]}),
    )
    .await;

    // A new tag fails here until `TAGS` lists it (`Create` is the one `CmdTag` not listed).
    assert_eq!(TAGS.len() + 1, pernix_engine::CmdTag::COUNT);
    let expected: BTreeSet<String> = TAGS
        .iter()
        .filter(|t| !SYSTEM_ONLY.contains(t) && !NO_HAPPY_PATH.contains(t))
        .map(|t| (*t).to_owned())
        .collect();
    assert_eq!(w.done, expected);

    // One rejection per kind: every body on an Abandoned item is `ItemTerminal`, nothing changes.
    let z = create(&h, "cz", "task", "Gone").await;
    ok(&cmd(&h, &z, "gone", &mv_reason("abandoned", "dropped")).await);
    let before = item(&h, &z).await;
    let mut rejected = BTreeSet::new();
    for (i, body) in w
        .bodies
        .iter()
        .chain(&sys)
        .chain([&dag_override, &json!({"kind": "grant-merge"}), &decide])
        .enumerate()
    {
        let c = if body["kind"] == "restart" {
            d.cli()
        } else {
            h.clone()
        };
        let r = cmd(&c, &z, &format!("z{i}"), body).await;
        let e = err(&r, 409);
        assert_eq!(e["detail"]["rule"], "item-terminal", "{body}: {e}");
        rejected.insert(body["kind"].as_str().expect("kind").to_owned());
    }
    assert_eq!(rejected.len(), TAGS.len());
    assert_eq!(item(&h, &z).await["history"], before["history"]);
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn body_parse_error_carries_the_parser_error() {
    let mut d = Daemon::new("body-err");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "spec", "Once").await;
    let bad = json!({"kind": "delete-note", "note": "bogus"});
    let e = err(&cmd(&h, &id, "b1", &bad).await, 400);
    let detail = &e["detail"]["bad-request"];
    assert_eq!(detail["field"], "body", "{e}");
    let reason = detail["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("invalid") && reason.contains("id"), "{e}");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn idempotent_retry_conflict_and_create_across_restart() {
    let mut d = Daemon::new("idem");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "spec", "Once").await;
    let t = json!({"kind": "edit-title", "title": "Twice"});
    let first = ok(&cmd(&h, &id, "t1", &t).await);
    assert_eq!(first["replayed"], false);
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    // Same key, same command: original outcome, no new event (R1.6, R1.8).
    let again = ok(&cmd(&h, &id, "t1", &t).await);
    assert_eq!(again["replayed"], true);
    assert_eq!(again["events"][0]["id"], first["events"][0]["id"]);
    // Same key from another channel replays too (DE7: fingerprint excludes the channel).
    let again = ok(&cmd(&agent(&d, A), &id, "t1", &t).await);
    assert_eq!(again["replayed"], true);
    // Same key, other command.
    let e = err(
        &cmd(
            &h,
            &id,
            "t1",
            &json!({"kind": "edit-title", "title": "Other"}),
        )
        .await,
        409,
    );
    assert_eq!(e["detail"]["rule"], "idempotency-conflict", "{e}");
    assert!(sse.drain(SHORT).await.is_empty());
    assert_eq!(
        item(&h, &id).await["history"].as_array().map(Vec::len),
        Some(2)
    );
    // Missing or invalid key: refused before rules.
    for key in [None, Some("bad key!")] {
        let mut c = h.clone();
        if let Some(k) = key {
            c = c.header("idempotency-key", k);
        }
        let r = c.post_json(&format!("/api/items/{id}/commands"), &t).await;
        assert_eq!(
            err(&r, 400)["detail"]["bad-request"]["field"],
            "idempotency-key"
        );
    }

    // Create retried after a restart returns the original item (R1.6, DE3).
    d.stop();
    d.start();
    let h = human(&d, &session);
    let r = ok(&idem(&h, "c1")
        .post_json("/api/items", &new_item("spec", "Once"))
        .await);
    assert_eq!(
        (r["item"].as_str(), &r["replayed"]),
        (Some(id.as_str()), &json!(true))
    );
    let e = idem(&h, "c1")
        .post_json("/api/items", &new_item("task", "Different"))
        .await;
    assert_eq!(err(&e, 409)["detail"]["rule"], "idempotency-conflict");
    let board = ok(&h.get("/api/board").await);
    assert_eq!(board["entries"].as_array().map(Vec::len), Some(1));
    d.stop();
}

/// Snapshot of what a failed save must not change.
async fn state(h: &Client, id: &str) -> (Value, Value) {
    let mut board = ok(&h.get("/api/board").await)["entries"].clone();
    // `verify_seals` runs after start and moves `seal` on its own (P3 NFR); not a write.
    for e in board.as_array_mut().expect("entries") {
        e["seal"] = Value::Null;
    }
    (board, item(h, id).await["history"].clone())
}

#[tokio::test(flavor = "current_thread")]
async fn save_failure_foreign_login_and_sealed_change_nothing() {
    let mut d = Daemon::new("savefail");
    let main = one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let foreign = create(&h, "c1", "task", "Alice's").await;
    // Done items are sealed by the store (P3 R12.3).
    let sealed = create(&h, "c2", "spike", "Sealed").await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(&h, &sealed, "s2", &am).await);
    ok(&cmd(&h, &sealed, "s3", &mv("planned")).await);
    spike_to_done(&d, &h, &sealed, A, "s").await;
    d.stop();
    // The clone now belongs to `bob`: alice's items are foreign (R2.7).
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "bob"]);
    d.start();
    let h = human(&d, &session);
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    let entry = ok(&h.get("/api/board").await)["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["id"] == foreign)
        .cloned()
        .expect("entry");
    assert_eq!(
        (entry["login"].as_str(), &entry["writable"]),
        (Some("alice"), &json!(false))
    );
    let before = state(&h, &foreign).await;
    let e = err(
        &cmd(
            &h,
            &foreign,
            "f1",
            &json!({"kind": "edit-title", "title": "Mine"}),
        )
        .await,
        409,
    );
    assert_eq!(e["kind"], "store");
    assert_eq!(e["detail"]["store"]["code"], "not-own-item", "{e}");
    assert_eq!(state(&h, &foreign).await, before);
    assert!(sse.drain(SHORT).await.is_empty());
    d.stop();

    // Back to alice. A Done item is terminal, so rules refuse before the store; to reach the
    // store's `Sealed` the Done item's `seal` file is copied onto an open item (merge-shaped).
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    let dir = |id: &str| find_dir(&main, id).expect("item dir");
    std::fs::copy(dir(&sealed).join("seal"), dir(&foreign).join("seal")).expect("seal");
    d.start();
    let h = human(&d, &session);
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    let before = state(&h, &foreign).await;
    let r = cmd(
        &h,
        &foreign,
        "x1",
        &json!({"kind": "edit-title", "title": "Late"}),
    )
    .await;
    let e = err(&r, 409);
    assert_eq!(e["kind"], "store");
    assert_eq!(e["detail"]["store"]["code"], "sealed", "{e}");
    assert_eq!(state(&h, &foreign).await, before);
    assert!(sse.drain(SHORT).await.is_empty());
    // A terminal item is refused by rules first, also with nothing changed.
    let before = state(&h, &sealed).await;
    let r = cmd(
        &h,
        &sealed,
        "x2",
        &json!({"kind": "edit-title", "title": "Late"}),
    )
    .await;
    assert_eq!(err(&r, 409)["detail"]["rule"], "item-terminal");
    assert_eq!(state(&h, &sealed).await, before);
    d.stop();
}

// ---- DAG override from the UI listener (project-store D11, R7) ----

/// Spec item with coord 1 escalated after three rejects, assigned to agent `A` (engine
/// `tests/dag.rs` `escalated`, through a `Core` over the daemon's data before it starts).
/// Returns the started daemon, a UI client and the item id.
fn escalated_world(tag: &str) -> (Daemon, Client, String) {
    use std::collections::HashMap;

    use pernix_engine::model::text::{
        parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
        parse_repo_key, parse_task_id,
    };
    use pernix_engine::model::wire::{CoordAction, CoordResult, DagOp, DagRecord, MaterializePlan};
    use pernix_engine::model::{
        Actor, AgentActor, Channel, Command, CommandKind, Coord, CreateItem, DagVerdict, DocKind,
        GitSha, ItemId, ItemType, MediaType, NewAttachment, Status, TaskId, Via,
    };
    use pernix_engine::{Clock, Core};

    const TASKS: &str = "# Tasks\n\n\
- [ ] 1 First\n  - Agent: claude:opus-5.5\n  - Files: a.rs\n  Do a.\n\
- [ ] 2 Second\n  - Deps: 1\n  - Agent: claude\n  - Files: b.rs\n\
- [ ] 3 Third\n  - Deps: 1\n  - Agent: claude\n  - Verify: none\n  - Files: c.rs\n";

    let mut d = Daemon::new(tag);
    let (mut core, clock, _) = store_core(&d.scratch, 0, 0, |_| {});
    let html: std::sync::Arc<str> = std::sync::Arc::from("<p>x</p>");
    let render = || {
        let html = std::sync::Arc::clone(&html);
        move |_: &str, _| std::sync::Arc::clone(&html)
    };
    let a_s = Actor::Agent(AgentActor {
        handle: parse_handle(&handle(A)).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    });
    let key = |k: &str| parse_idem_key(k).unwrap();
    let task = |n: u32| -> TaskId { parse_task_id(&format!("task_{n:012x}")).unwrap() };
    let run = |core: &mut Core, k: &str, kind: CommandKind, who: &Actor, id: ItemId| {
        let ch = if matches!(who, Actor::Human) {
            Channel::Ui
        } else {
            Channel::CliTerminal
        };
        let mut out = Vec::new();
        core.command(
            id,
            Command { key: key(k), kind },
            who,
            ch,
            &mut render(),
            &mut out,
        )
        .unwrap_or_else(|e| panic!("{k}: {e:?}"));
    };
    let check = |core: &mut Core, k: &str, op: DagOp, id: ItemId| -> Value {
        let mut out = Vec::new();
        core.dag_check(id, key(k), op, &a_s, &mut render(), &mut out)
            .unwrap_or_else(|e| panic!("{k}: {e:?}"));
        serde_json::from_slice(&out).unwrap()
    };
    let record = |core: &mut Core, k: &str, lease: &str, rec: DagRecord, id: ItemId| {
        let mut out = Vec::new();
        core.dag_record(id, key(k), lease, rec, &a_s, &mut render(), &mut out)
            .unwrap_or_else(|e| panic!("{k}: {e:?}"));
    };
    let kind = |v: Value| -> CommandKind { serde_json::from_value(v).unwrap() };
    let mv = |to: &str| {
        kind(
            json!({"kind": "move", "to": to, "reason": null, "quote": null, "supersededBy": null, "pr": null}),
        )
    };

    let mut out = Vec::new();
    let id = core
        .create(
            CreateItem {
                priority: None,
                size: None,
                category: None,
                ty: ItemType::Spec,
                status: Status::Draft,
                title: "Spec item".into(),
                description: "Body".into(),
                project: parse_project_key("proj").unwrap(),
                repo: parse_repo_key(REPO).unwrap(),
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
            },
            key("sc"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    let h = Actor::Human;
    run(
        &mut core,
        "sm",
        kind(json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"})),
        &h,
        id,
    );
    run(&mut core, "sp", mv("planned"), &h, id);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_000000000001", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": actor(A)}}});
    run(&mut core, "ss", kind(start), &h, id);
    for (k, doc, text) in [
        ("r", DocKind::Requirements, "# R\n"),
        ("d", DocKind::Design, "# D\n"),
        ("c", DocKind::TestCases, "### TC1 Login\nCovers: R1.1\n"),
        ("t", DocKind::Tasks, TASKS),
    ] {
        let s = core
            .stage(id, text.as_bytes(), &MediaType::Markdown)
            .unwrap();
        let file = NewAttachment {
            name: "doc.md".into(),
            media: MediaType::Markdown,
            size: s.size,
            hash: s.hash,
            lines: s.lines,
        };
        let hash = file.hash;
        run(
            &mut core,
            &format!("{k}u"),
            CommandKind::UploadDoc {
                doc,
                file,
                cases: None,
            },
            &h,
            id,
        );
        run(
            &mut core,
            &format!("{k}s"),
            CommandKind::SubmitDoc { doc },
            &h,
            id,
        );
        let approve = CommandKind::ApproveDoc {
            doc,
            hash,
            via: Via::Ui,
            quote: None,
        };
        run(&mut core, &format!("{k}a"), approve, &h, id);
    }
    run(&mut core, "si", mv("in-progress"), &h, id);

    // Materialize: every coord created with task 1, 2, 3.
    let v = check(&mut core, "mc", DagOp::Materialize { dry_run: false }, id);
    let plan: MaterializePlan = serde_json::from_value(v["plan"].clone()).unwrap();
    let mut made: HashMap<Coord, TaskId> = HashMap::new();
    let results = plan
        .coords
        .iter()
        .zip(1..)
        .map(|(pc, n)| {
            let t = task(n);
            let deps = pc.deps.iter().map(|d| made[d]).collect();
            made.insert(pc.coord, t);
            CoordResult {
                coord: pc.coord,
                action: CoordAction::Create,
                task: Some(t),
                deps,
                blocked: None,
            }
        })
        .collect();
    let rec = DagRecord::Materialize {
        results,
        orphans: Vec::new(),
        failed: None,
        interrupted: false,
    };
    record(&mut core, "mr", plan.lease.as_deref().unwrap(), rec, id);

    let c1: Coord = pernix_engine::model::parse_coord("1").unwrap();
    let sha = |n: u8| GitSha::parse(&format!("{n:02x}").repeat(20)).unwrap();
    let mint = |core: &mut Core, k: &str, op: DagOp, t: TaskId| {
        let step = check(core, &format!("{k}c"), op, id);
        let lease = step["mint"]["lease"].as_str().unwrap().to_owned();
        record(
            core,
            &format!("{k}r"),
            &lease,
            DagRecord::Mint { task: t },
            id,
        );
    };
    let reject = |r: &str| DagOp::VerifyDone {
        coord: c1,
        verdict: DagVerdict::Reject,
        requests: Some(r.into()),
    };
    for n in 1..=2u8 {
        let done = DagOp::ImplDone {
            coord: c1,
            sha: sha(n),
            note: None,
        };
        mint(&mut core, &format!("i{n}"), done, task(50 + u32::from(n)));
        mint(
            &mut core,
            &format!("v{n}"),
            reject("1. fix a.rs:3"),
            task(60 + u32::from(n)),
        );
    }
    mint(
        &mut core,
        "i3",
        DagOp::ImplDone {
            coord: c1,
            sha: sha(3),
            note: None,
        },
        task(53),
    );
    let r = check(&mut core, "v3", reject("still wrong"), id);
    assert_eq!(
        r["done"]["outcome"],
        json!({"escalated": {"rejects": 3}}),
        "{r}"
    );
    core.commit_due(clock.now(), true);
    drop(core);

    orca_world(
        &d,
        &[A],
        &[RepoRow {
            id: REPO,
            path: &d.scratch.root.join("main"),
            kind: "git",
        }],
    );
    let session = seed_session(&d);
    d.start();
    let ui = human(&d, &session);
    (d, ui, id.to_string())
}

fn dag_override(coord: &str, reason: &str) -> Value {
    json!({"kind": "dag", "override": {"coord": coord, "reason": reason}})
}

fn coord_state(item: &Value, coord: &str) -> Value {
    item["dag"]["coords"]
        .as_array()
        .expect("coords")
        .iter()
        .find(|c| c["coord"] == coord)
        .expect("coord")["state"]
        .clone()
}

/// R7.1: H on the UI listener grants one more round of an escalated coord.
#[tokio::test(flavor = "current_thread")]
async fn ui_override_grants_round() {
    let (mut d, h, id) = escalated_world("ui-override");
    assert_eq!(coord_state(&item(&h, &id).await, "1"), "escalated");
    let a = ok(&cmd(&h, &id, "o1", &dag_override("1", "worth one more")).await);
    let summaries: Vec<&str> = a["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter_map(|e| e["summary"].as_str())
        .collect();
    assert_eq!(
        summaries,
        ["1 override: one more round (worth one more)"],
        "{a}"
    );
    let v = item(&h, &id).await;
    assert_eq!(coord_state(&v, "1"), "awaiting-impl", "{v}");
    let last = v["history"]
        .as_array()
        .expect("history")
        .last()
        .expect("event")
        .clone();
    assert_eq!(
        (last["actor"].clone(), last["channel"].clone()),
        (json!("human"), json!("ui")),
        "{last}"
    );
    d.stop();
}

/// R7.3: an empty, blank or over-2048-byte reason is refused by `check_reason` (the existing
/// text rule, 422); nothing written.
#[tokio::test(flavor = "current_thread")]
async fn ui_override_reason_required() {
    let (mut d, h, id) = escalated_world("ui-override-reason");
    let before = item(&h, &id).await["history"].clone();
    let long = "x".repeat(2049);
    for (n, reason) in ["", "   ", long.as_str()].into_iter().enumerate() {
        let e = err(
            &cmd(&h, &id, &format!("r{n}"), &dag_override("1", reason)).await,
            422,
        );
        assert!(e["detail"]["rule"]["text"].is_object(), "{n}: {e}");
    }
    assert_eq!(item(&h, &id).await["history"], before);
    // 2048 bytes is still accepted.
    ok(&cmd(&h, &id, "r3", &dag_override("1", &"x".repeat(2048))).await);
    d.stop();
}

/// R7.4: not escalated, an agent caller and another caller's DAG lease are refused; nothing
/// written.
#[tokio::test(flavor = "current_thread")]
async fn ui_override_refusals() {
    let (mut d, h, id) = escalated_world("ui-override-refuse");
    let before = item(&h, &id).await["history"].clone();
    let e = err(&cmd(&h, &id, "n1", &dag_override("2", "go")).await, 409);
    assert_eq!(
        e["detail"]["rule"]["dag"]["not-escalated"]["coord"], "2",
        "{e}"
    );
    let a = agent(&d, A);
    let e = err(&cmd(&a, &id, "n2", &dag_override("1", "go")).await, 403);
    assert_eq!(
        e["detail"]["rule"]["actor-not-allowed"]["action"], "spec-dag-override",
        "{e}"
    );
    // Agent A holds the DAG lease (a materialize check); H is refused busy until it ends.
    let take = json!({"key": "k1", "phase": "check", "op": {"materialize": {"dryRun": false}}});
    let p = ok(&a.post_json(&format!("/api/items/{id}/dag"), &take).await);
    assert!(p["plan"]["lease"].is_string(), "{p}");
    let e = err(&cmd(&h, &id, "n3", &dag_override("1", "go")).await, 409);
    assert!(
        e["detail"]["rule"]["dag"]["busy"]["until"].is_number(),
        "{e}"
    );
    assert_eq!(item(&h, &id).await["history"], before);
    d.stop();
}
