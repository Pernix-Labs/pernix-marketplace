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
const C: &str = "c3"; // QA case author
const D: &str = "d4"; // QA case reviewer and runner

/// Every `CommandKind` tag (`CmdTag` minus `Create`).
const TAGS: [&str; 47] = [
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
    "record-qa-cases",
    "record-case-review",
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
];

/// `System`-only kinds (P2 "Command actors"): no client acts as `System` (NG9, R4.11), so over
/// HTTP they have a rejection only.
const SYSTEM_ONLY: [&str; 3] = ["record-ci", "record-conflict", "record-merged"];

/// `dag` over `/commands` is override only (spec-engine D7), which needs a materialized DAG with an
/// escalated coord; its happy path is in `pernix-engine/tests/dag.rs`, here it has rejections only.
const NO_HAPPY_PATH: [&str; 1] = ["dag"];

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

    let x = create(&h, "cx", "one-off", "Walk").await;
    let y = create(&h, "cy", "one-off", "Follow-up").await;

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
    w.ok(&h, &x, json!({"kind": "edit-type", "type": "spec"}))
        .await;
    w.ok(&h, &x, json!({"kind": "edit-type", "type": "one-off"}))
        .await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    w.ok(&h, &x, am).await;
    let dep = json!({"kind": "add-dependency", "target": y, "until": "merge"});
    w.ok(&h, &x, dep).await;
    w.ok(&h, &x, json!({"kind": "remove-dependency", "target": y}))
        .await;
    let skips = json!({"kind": "set-skips", "skips": ["qa"], "reason": "no cases"});
    w.ok(&h, &y, skips).await;
    w.ok(&h, &x, json!({"kind": "record-ruling", "quote": "ship it"}))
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
    // Restart (Q7 b1), CLI only: a new record for agent A, status unchanged.
    let restart = json!({"kind": "restart", "cause": "terminal gone", "start": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/a1",
        "actor": actor(A)}});
    let ui = err(&cmd(&h, &x, "restart-ui", &restart).await, 403);
    assert_eq!(ui["kind"], "channel-not-allowed", "{ui}");
    let v = w.ok(&d.cli(), &x, restart).await;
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
        let body = json!({"kind": "record-review", "report": rep, "verdict": verdict});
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
    w.ok(&b, &x, mv("qa")).await;

    // QA: C writes cases, D reviews and runs, one FAIL(env) waived by H.
    let (ca, cb) = (
        "docs/test-cases/product/a.md",
        "docs/test-cases/product/b.md",
    );
    let cases = md(&c, &x, "cases.md", "a\nb\n").await;
    let body = json!({"kind": "record-qa-cases", "file": cases, "paths": [ca, cb]});
    w.ok(&c, &x, body).await;
    let rep = md(&q, &x, "case-review.md", "ok\n").await;
    let body = json!({"kind": "record-case-review", "report": rep, "verdict": "pass"});
    w.ok(&q, &x, body).await;
    let rep = md(&q, &x, "run.md", "ran\n").await;
    let body = json!({"kind": "record-run", "report": rep, "head": sha(4), "cases": [
        {"case": ca, "outcome": "pass", "waiver": null},
        {"case": cb, "outcome": {"fail": "env"}, "waiver": null}]});
    w.ok(&q, &x, body).await;
    let waive = json!({"kind": "waive-case", "run": 0, "case": cb,
        "waiver": {"reason": "env only", "followUp": y}});
    w.ok(&h, &x, waive).await;
    let mut to_pr = mv("pr");
    to_pr["pr"] = json!(7);
    w.ok(&h, &x, to_pr).await;

    // PR sub-states by H; `System`-only records are refused.
    w.ok(
        &h,
        &x,
        json!({"kind": "record-verdict", "verdict": "approved"}),
    )
    .await;
    w.ok(&h, &x, json!({"kind": "grant-merge"})).await;
    w.ok(&h, &x, json!({"kind": "revoke-merge"})).await;
    let sys = [
        json!({"kind": "record-ci", "head": sha(4), "ci": "green"}),
        json!({"kind": "record-conflict", "conflict": false}),
        json!({"kind": "record-merged", "sha": sha(4)}),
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
    w.ok(
        &h,
        &x,
        json!({"kind": "end-assignment", "reason": "done", "cause": null}),
    )
    .await;
    w.ok(
        &h,
        &x,
        json!({"kind": "record-cleanup", "fates": ["removed", "removed"]}),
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
    let z = create(&h, "cz", "one-off", "Gone").await;
    ok(&cmd(&h, &z, "gone", &mv_reason("abandoned", "dropped")).await);
    let before = item(&h, &z).await;
    let mut rejected = BTreeSet::new();
    for (i, body) in w
        .bodies
        .iter()
        .chain(&sys)
        .chain([&dag_override])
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
    let id = create(&h, "c1", "one-off", "Once").await;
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
    let id = create(&h, "c1", "one-off", "Once").await;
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
        .post_json("/api/items", &new_item("one-off", "Once"))
        .await);
    assert_eq!(
        (r["item"].as_str(), &r["replayed"]),
        (Some(id.as_str()), &json!(true))
    );
    let e = idem(&h, "c1")
        .post_json("/api/items", &new_item("one-off", "Different"))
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
    let foreign = create(&h, "c1", "one-off", "Alice's").await;
    // Done items are sealed by the store (P3 R12.3).
    let sealed = create(&h, "c2", "one-off", "Sealed").await;
    for (k, body) in [
        (
            "s1",
            json!({"kind": "set-skips", "skips": ["code-review", "qa", "pr"], "reason": "r"}),
        ),
        (
            "s2",
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        ("s3", mv("planned")),
        (
            "s4",
            json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
            "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/b",
            "actor": actor(A)}}}),
        ),
        (
            "s5",
            json!({"kind": "end-assignment", "reason": "done", "cause": null}),
        ),
        (
            "s6",
            json!({"kind": "record-cleanup", "fates": ["removed"]}),
        ),
        ("s7", mv("done")),
    ] {
        ok(&cmd(&h, &sealed, k, &body).await);
    }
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
