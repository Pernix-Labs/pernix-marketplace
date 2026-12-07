//! Item types Task and Spike end to end over the daemon (P119 P1 design "Integration tests"):
//! Task start gated on the QA declaration, Spike report, acceptance, follow-up and Done, and a
//! data dir holding legacy `one-off` items. Scratch HOME and data dir, fake Orca only.

mod support;

use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

const A: &str = "a1";

fn start(n: &str) -> Value {
    json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": format!("/wt/{n}"),
        "actor": actor(n)}}})
}

fn am() -> Value {
    json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"})
}

/// Primary failed precondition of a refused command.
fn primary(r: &support::Reply) -> Value {
    err(r, 409)["detail"]["rule"]["preconditions"]["primary"].clone()
}

/// Draft `ty` item with agent and model, moved to Planned.
async fn planned(h: &support::Client, key: &str, body: &Value) -> String {
    let r = idem(h, key).post_json("/api/items", body).await;
    let id = ok(&r)["item"].as_str().expect("item id").to_owned();
    ok(&cmd(h, &id, &format!("{key}-am"), &am()).await);
    ok(&cmd(h, &id, &format!("{key}-pl"), &mv("planned")).await);
    id
}

/// R4.7: a Task with no QA declaration does not start; declared, it starts and the worker takes
/// it to Code Review.
#[tokio::test(flavor = "current_thread")]
async fn task_start_needs_qa_declaration() {
    let mut d = Daemon::new("types-task");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let a = agent(&d, A);
    let mut body = new_item("task", "Undeclared");
    body["needsQa"] = Value::Null;
    let id = planned(&h, "c1", &body).await;
    assert_eq!(item(&h, &id).await["needsQa"], Value::Null);

    let r = cmd(&h, &id, "s1", &start(A)).await;
    assert_eq!(primary(&r), "qa-undeclared");
    assert_eq!(item(&h, &id).await["status"], "planned");

    let qa = json!({"kind": "declare-qa", "needs": true});
    ok(&cmd(&h, &id, "q1", &qa).await);
    let v = item(&h, &id).await;
    assert_eq!((&v["needsQa"], &v["skips"]), (&json!(true), &json!([])));
    ok(&cmd(&h, &id, "s2", &start(A)).await);
    let branch = json!({"kind": "record-branch", "branch": "feat/task"});
    ok(&cmd(&a, &id, "w1", &branch).await);
    let push = json!({"kind": "record-push", "sha": "01".repeat(20)});
    ok(&cmd(&a, &id, "w2", &push).await);
    approve_cases(&h, &id, "tc", CASES).await;
    ok(&cmd(&a, &id, "w3", &mv("code-review")).await);
    assert_eq!(item(&h, &id).await["status"], "code-review");
    d.stop();
}

/// Starts Spike `id` for agent `A` and records its report; returns the agent client.
async fn reported(d: &Daemon, h: &support::Client, id: &str) -> support::Client {
    let a = agent(d, A);
    ok(&cmd(h, id, "s1", &start(A)).await);
    assert_eq!(item(h, id).await["status"], "in-progress");
    let report = md(&a, id, "spike.md", "findings\n").await;
    let rec = json!({"kind": "record-spike-report", "report": report});
    let v = ok(&cmd(&a, id, "r1", &rec).await);
    assert!(v["itemView"]["spike"]["report"].is_string(), "{v}");
    assert!(v["itemView"]["spike"]["accepted"].is_null(), "{v}");
    a
}

/// R2: Spike created, started, report recorded and accepted; Done waits for the follow-up
/// (`relatesTo` the Spike), then cleanup and the ended assignment.
#[tokio::test(flavor = "current_thread")]
async fn spike_report_accept_follow_up_done() {
    let mut d = Daemon::new("types-spike");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = planned(&h, "c1", &new_item("spike", "Research")).await;
    let v = item(&h, &id).await;
    assert_eq!(v["type"], "spike");
    assert_eq!(v["skips"], json!(["code-review", "qa", "pr"]));
    let a = reported(&d, &h, &id).await;
    assert!(item(&h, &id).await.to_string().contains("spike-review"));

    // The assignee cannot accept its own report; Done waits for acceptance.
    let accept = json!({"kind": "accept-spike", "noFollowUp": null});
    let e = err(&cmd(&a, &id, "a0", &accept).await, 403);
    assert!(e["detail"]["rule"]["actor-not-allowed"].is_object(), "{e}");
    assert_eq!(
        primary(&cmd(&h, &id, "d0", &mv("done")).await),
        "spike-not-accepted"
    );
    let v = ok(&cmd(&h, &id, "a1", &accept).await);
    assert_eq!(v["itemView"]["spike"]["accepted"]["by"], "human", "{v}");
    assert_eq!(
        primary(&cmd(&h, &id, "d1", &mv("done")).await),
        "follow-up-missing"
    );

    // Follow-up Task relates to the Spike.
    let mut follow = new_item("task", "Build it");
    follow["relatesTo"] = json!([id]);
    let r = idem(&h, "c2").post_json("/api/items", &follow).await;
    let f = ok(&r)["item"].as_str().expect("item id").to_owned();
    assert_eq!(item(&h, &f).await["relatesTo"], json!([id]));

    let clean = json!({"kind": "record-cleanup", "fates": ["removed"]});
    ok(&cmd(&h, &id, "e1", &clean).await);
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    ok(&cmd(&h, &id, "e2", &end).await);
    let v = ok(&cmd(&h, &id, "d2", &mv("done")).await);
    assert_eq!(v["itemView"]["status"], "done");
    d.stop();
}

/// R2: a Spike accepted with a no-follow-up reason reaches Done with no related item.
#[tokio::test(flavor = "current_thread")]
async fn spike_no_follow_up_done() {
    let mut d = Daemon::new("types-spike-nf");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = planned(&h, "c1", &new_item("spike", "Look")).await;
    reported(&d, &h, &id).await;
    let accept = json!({"kind": "accept-spike", "noFollowUp": "nothing to build"});
    let v = ok(&cmd(&h, &id, "a1", &accept).await);
    assert_eq!(
        v["itemView"]["spike"]["accepted"]["noFollowUp"],
        "nothing to build"
    );
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    ok(&cmd(&h, &id, "e1", &end).await);
    let clean = json!({"kind": "record-cleanup", "fates": ["removed"]});
    ok(&cmd(&h, &id, "e2", &clean).await);
    let v = ok(&cmd(&h, &id, "d1", &mv("done")).await);
    assert_eq!(v["itemView"]["status"], "done");
    d.stop();
}

/// Rewrites `item.md` of `id` as a legacy `one-off` with no QA declaration, and drops the
/// `spike` state a legacy item never had.
fn as_legacy(main: &std::path::Path, id: &str) {
    let dir = find_dir(main, id).expect("item dir");
    let md = dir.join("item.md");
    let text = std::fs::read_to_string(&md).expect("item.md");
    let text: String = text
        .lines()
        .map(|l| match l {
            "type: task" | "type: spike" => "type: one-off",
            l => l,
        })
        .filter(|l| !l.starts_with("needsQa:"))
        .flat_map(|l| [l, "\n"])
        .collect();
    assert!(text.contains("type: one-off\n"), "{text}");
    std::fs::write(&md, text).expect("write item.md");
    let st = dir.join("state.json");
    if let Ok(bytes) = std::fs::read(&st) {
        let mut v: Value = serde_json::from_slice(&bytes).expect("state.json");
        if let Some(o) = v.as_object_mut() {
            o.remove("spike");
        }
        std::fs::write(&st, v.to_string()).expect("write state.json");
    }
}

/// R1.9, R1.10: a data dir with a report-only, an in-QA and a Planned `one-off` item loads as a
/// Spike, a Task with QA declared and an undeclared Task; the next write stores `task`.
#[tokio::test(flavor = "current_thread")]
async fn legacy_one_off_data_dir_maps() {
    let mut d = Daemon::new("types-legacy");
    let main = one_repo(&d, "alice", &[A, "b2", "c3"]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let report = planned(&h, "c1", &new_item("spike", "Report only")).await;
    ok(&cmd(&h, &report, "s1", &start(A)).await);
    let qa = create(&h, "c2", "task", "In QA").await;
    to_code_review(&d, &h, &qa, "c3").await;
    let b = agent(&d, "b2");
    let rep = md(&b, &qa, "review.md", "ok\n").await;
    let review =
        json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": "01".repeat(20)});
    ok(&cmd(&b, &qa, "q1", &review).await);
    ok(&cmd(&agent(&d, "c3"), &qa, "q2", &mv("qa")).await);
    let plan = planned(&h, "c3", &new_item("task", "Planned")).await;
    d.stop();

    // Committed by hand: the store undoes uncommitted edits on open.
    for id in [&report, &qa, &plan] {
        as_legacy(&main, id);
        let dir = find_dir(&main, id).expect("item dir");
        d.scratch.ok(&dir, &["add", "-A", "."]);
    }
    let dir = find_dir(&main, &plan).expect("item dir");
    let who = [
        "-c",
        "user.name=Scratch",
        "-c",
        "user.email=scratch@example.invalid",
    ];
    d.scratch.ok(
        &dir,
        &[&who[..], &["commit", "-q", "-m", "legacy"]].concat(),
    );
    d.start();
    let h = human(&d, &session);
    let want = [
        (&report, "spike", Value::Null, "in-progress"),
        (&qa, "task", json!(true), "qa"),
        (&plan, "task", Value::Null, "planned"),
    ];
    for (id, ty, needs, status) in &want {
        let v = item(&h, id).await;
        assert_eq!(
            (&v["type"], &v["needsQa"], &v["status"]),
            (&json!(ty), needs, &json!(status)),
            "{id}"
        );
    }
    assert!(item(&h, &report).await["spike"].is_object());
    let board = ok(&h.get("/api/board").await);
    for (id, ty, ..) in &want {
        let e = board["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .find(|e| e["id"] == id.as_str())
            .expect("entry");
        assert_eq!(e["type"], *ty, "{e}");
    }

    // The next write stores the new name.
    let title = json!({"kind": "edit-title", "title": "Planned 2"});
    ok(&cmd(&h, &plan, "t1", &title).await);
    let md = std::fs::read_to_string(find_dir(&main, &plan).expect("dir").join("item.md"))
        .expect("item.md");
    assert!(
        md.contains("type: task\n") && !md.contains("one-off"),
        "{md}"
    );
    d.stop();
}
