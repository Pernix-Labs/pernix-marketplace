//! P119 P2 design "Integration tests" over the daemon; scratch HOME and data dir, fake Orca only.

mod support;

use std::path::Path;

use serde_json::{Value, json};
use support::world::*;
use support::{Daemon, Reply};

const A: &str = "a1"; // assignee
const B: &str = "b2"; // reviewer
const Q: &str = "d4"; // QA runner

const TASKS: &str =
    "# Tasks\n\n- [ ] 1 First\n  - Agent: claude:opus-5.5\n  - Files: a.rs\n  Do a.\n";

fn head() -> String {
    "01".repeat(20)
}

fn start(n: &str) -> Value {
    json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": format!("/wt/{n}"),
        "actor": actor(n)}}})
}

fn am() -> Value {
    json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"})
}

fn rule(r: &Reply) -> Value {
    err(r, 409)["detail"]["rule"].clone()
}

fn primary(r: &Reply) -> Value {
    rule(r)["preconditions"]["primary"].clone()
}

fn not_approved(doc: &str) -> Value {
    json!({"doc-not-approved": {"doc": doc}})
}

async fn submit(h: &support::Client, id: &str, k: &str, doc: &str, text: &str) -> Value {
    let file = md(h, id, &format!("{doc}.md"), text).await;
    let hash = file["hash"].clone();
    let up = json!({"kind": "upload-doc", "doc": doc, "file": file});
    ok(&cmd(h, id, &format!("{k}-u"), &up).await);
    let body = json!({"kind": "submit-doc", "doc": doc});
    ok(&cmd(h, id, &format!("{k}-s"), &body).await);
    hash
}

async fn approve(h: &support::Client, id: &str, k: &str, doc: &str, hash: &Value) -> Reply {
    let body = json!({"kind": "approve-doc", "doc": doc, "hash": hash, "via": "ui", "quote": null});
    cmd(h, id, k, &body).await
}

async fn run(c: &support::Client, id: &str, k: &str, cases: &[(&str, Value)]) -> Reply {
    let rep = md(c, id, "run.md", "ran\n").await;
    let cases: Vec<Value> = cases
        .iter()
        .map(|(case, outcome)| json!({"case": case, "outcome": outcome, "waiver": null}))
        .collect();
    let body = json!({"kind": "record-run", "report": rep, "head": head(), "cases": cases});
    cmd(c, id, k, &body).await
}

fn pass() -> Value {
    json!("pass")
}

fn cases_gate(v: &Value) -> Value {
    v["docs"][2]["gate"].clone()
}

#[tokio::test(flavor = "current_thread")]
async fn spec_doc_phases_test_cases_and_tasks_parallel() {
    let mut d = Daemon::new("tc-spec");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "spec", "Spec").await;
    for (k, body) in [("am", am()), ("pl", mv("planned")), ("st", start(A))] {
        ok(&cmd(&h, &id, k, &body).await);
    }
    assert_eq!(item(&h, &id).await["status"], "specifying");

    let req = submit(&h, &id, "r", "requirements", "# R\n").await;
    ok(&approve(&h, &id, "ra", "requirements", &req).await);
    let design = submit(&h, &id, "d", "design", "# D\n").await;
    let cases = submit(&h, &id, "c", "test-cases", CASES).await;
    let e = rule(&approve(&h, &id, "ca0", "test-cases", &cases).await);
    assert_eq!(
        e,
        json!({"doc-order": {"doc": "test-cases", "needs": "design"}})
    );
    ok(&approve(&h, &id, "da", "design", &design).await);

    // R4-2: tasks is drafted beside test-cases but submitted only after its approval.
    let file = md(&h, &id, "tasks.md", TASKS).await;
    let tasks = file["hash"].clone();
    let up = json!({"kind": "upload-doc", "doc": "tasks", "file": file});
    ok(&cmd(&h, &id, "t-u", &up).await);
    let e = rule(
        &cmd(
            &h,
            &id,
            "t-s0",
            &json!({"kind": "submit-doc", "doc": "tasks"}),
        )
        .await,
    );
    assert_eq!(
        e,
        json!({"doc-order": {"doc": "tasks", "needs": "test-cases"}})
    );
    assert_eq!(cases_gate(&item(&h, &id).await), "pending-review");
    let v = ok(&approve(&h, &id, "ca1", "test-cases", &cases).await);
    assert_eq!(
        v["itemView"]["docs"][2]["cases"],
        json!(["TC1", "TC2"]),
        "{v}"
    );
    let r = cmd(&h, &id, "ip0", &mv("in-progress")).await;
    assert_eq!(primary(&r), not_approved("tasks"));
    ok(&cmd(
        &h,
        &id,
        "t-s1",
        &json!({"kind": "submit-doc", "doc": "tasks"}),
    )
    .await);
    ok(&approve(&h, &id, "ta", "tasks", &tasks).await);
    let v = ok(&cmd(&h, &id, "ip1", &mv("in-progress")).await);
    assert_eq!(v["itemView"]["status"], "in-progress");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn task_with_qa_cases_gate_run_fail_case_rerun_pr() {
    let mut d = Daemon::new("tc-task");
    one_repo(&d, "alice", &[A, B, Q]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let (a, b, q) = (agent(&d, A), agent(&d, B), agent(&d, Q));
    let id = create(&h, "c1", "task", "Task").await;

    let bad = md(&h, &id, "test-cases.md", "# Cases\n\n### TC1 Login\n").await;
    let up = json!({"kind": "upload-doc", "doc": "test-cases", "file": bad});
    let e = rule(&cmd(&h, &id, "bad", &up).await);
    assert_eq!(e, json!({"cases-invalid": {"line": 3}}));
    assert_eq!(cases_gate(&item(&h, &id).await), "missing");

    for (k, body) in [("am", am()), ("pl", mv("planned")), ("st", start(A))] {
        ok(&cmd(&h, &id, k, &body).await);
    }
    let branch = json!({"kind": "record-branch", "branch": "feat/tc"});
    ok(&cmd(&a, &id, "w1", &branch).await);
    let push = json!({"kind": "record-push", "sha": head()});
    ok(&cmd(&a, &id, "w2", &push).await);
    let r = cmd(&a, &id, "cr0", &mv("code-review")).await;
    assert_eq!(primary(&r), not_approved("test-cases"));
    approve_cases(&h, &id, "tc", CASES).await;
    ok(&cmd(&a, &id, "cr1", &mv("code-review")).await);
    let rep = md(&b, &id, "review.md", "ok\n").await;
    let review = json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": head()});
    ok(&cmd(&b, &id, "rv", &review).await);
    ok(&cmd(&a, &id, "qa", &mv("qa")).await);
    ok(&cmd(&a, &id, "pr", &json!({"kind": "record-pr", "number": 7})).await);

    for (k, cases, want) in [
        ("x1", vec![("TC1", pass()), ("TC9", pass())], "TC9"),
        ("x2", vec![("TC1", pass()), ("TC1", pass())], "TC1"),
        ("x3", vec![("TC1", pass())], "TC2"),
    ] {
        let e = rule(&run(&q, &id, k, &cases).await);
        assert_eq!(e, json!({"case-mismatch": {"case": want}}), "{k}");
    }

    let fail = json!({"fail": "case"});
    let v = ok(&run(&q, &id, "r1", &[("TC1", pass()), ("TC2", fail)]).await);
    assert_eq!(cases_gate(&v["itemView"]), "changes-requested", "{v}");
    let e = rule(&cmd(&q, &id, "pr0", &mv("pr")).await);
    let failed = &e["preconditions"]["failed"];
    assert_eq!(
        failed,
        &json!(["docs-approved", "cases-pass-or-waived"]),
        "{e}"
    );
    let fixed = CASES.replace("TC2 Logout", "TC2 Logout clears the session");
    approve_cases(&h, &id, "tc2", &fixed).await;
    ok(&run(&q, &id, "r2", &[("TC1", pass()), ("TC2", pass())]).await);
    let v = ok(&cmd(&q, &id, "pr1", &mv("pr")).await);
    assert_eq!(v["itemView"]["status"], "pr");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn task_without_qa_refuses_cases_straight_to_pr() {
    let mut d = Daemon::new("tc-noqa");
    one_repo(&d, "alice", &[A, B]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let (a, b) = (agent(&d, A), agent(&d, B));
    let mut body = new_item("task", "No QA");
    body["needsQa"] = json!(false);
    let r = idem(&h, "c1").post_json("/api/items", &body).await;
    let id = ok(&r)["item"].as_str().expect("item id").to_owned();

    let file = md(&h, &id, "test-cases.md", CASES).await;
    let up = json!({"kind": "upload-doc", "doc": "test-cases", "file": file});
    assert_eq!(rule(&cmd(&h, &id, "u", &up).await), "no-test-cases");

    to_code_review(&d, &h, &id, A).await;
    let rep = md(&b, &id, "review.md", "ok\n").await;
    let review = json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": head()});
    ok(&cmd(&b, &id, "rv", &review).await);
    ok(&cmd(&a, &id, "pr", &json!({"kind": "record-pr", "number": 7})).await);
    let v = ok(&cmd(&a, &id, "mv", &mv("pr")).await);
    assert_eq!(v["itemView"]["status"], "pr");
    d.stop();
}

/// Pre-P2 QA item; committed by hand because the store undoes uncommitted edits on open.
fn as_legacy_qa(d: &Daemon, main: &Path, id: &str, cases: &str) {
    let dir = find_dir(main, id).expect("item dir");
    let st = dir.join("state.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&st).expect("state.json")).unwrap();
    let o = v.as_object_mut().expect("state");
    o.remove("docs");
    // A default QA state is not written.
    let qa = o
        .entry("qa")
        .or_insert_with(|| json!({"rejections": 0, "overrides": 0}))
        .as_object_mut()
        .expect("qa");
    qa.insert("phase".into(), json!("execution"));
    qa.insert("cases".into(), json!(cases));
    qa.insert("caseReview".into(), json!(["human", "pass"]));
    std::fs::write(&st, v.to_string()).expect("write state.json");
    d.scratch.ok(&dir, &["add", "-A", "."]);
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
}

async fn legacy_in_qa(name: &str) -> (Daemon, String, String) {
    let mut d = Daemon::new(name);
    let main = one_repo(&d, "alice", &[A, B, Q]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "task", "Legacy").await;
    to_qa(&d, &h, &id, [A, B]).await;
    let a = agent(&d, A);
    ok(&cmd(&a, &id, "pr", &json!({"kind": "record-pr", "number": 7})).await);
    let v = item(&h, &id).await;
    let cases = v["attachments"][0]["id"]
        .as_str()
        .expect("attachment")
        .to_owned();
    d.stop();
    as_legacy_qa(&d, &main, &id, &cases);
    d.start();
    let v = item(&human(&d, &session), &id).await;
    // R3.1: a Task stored with no docs loads with an empty test-cases slot.
    assert_eq!(
        (&v["status"], &v["docs"][2]["gate"]),
        (&json!("qa"), &json!("missing")),
        "{v}"
    );
    (d, session, id)
}

#[tokio::test(flavor = "current_thread")]
async fn legacy_qa_item_runs_old_path() {
    let (mut d, _session, id) = legacy_in_qa("tc-legacy-old").await;
    let q = agent(&d, Q);
    let free = "docs/test-cases/feature/login.md";
    ok(&run(&q, &id, "r1", &[(free, pass())]).await);
    let v = ok(&cmd(&q, &id, "pr1", &mv("pr")).await);
    assert_eq!(v["itemView"]["status"], "pr");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn legacy_qa_item_switches_on_approval() {
    let (mut d, session, id) = legacy_in_qa("tc-legacy-new").await;
    let (h, q) = (human(&d, &session), agent(&d, Q));
    let free = "docs/test-cases/feature/login.md";
    approve_cases(&h, &id, "tc", CASES).await;
    let e = rule(&run(&q, &id, "r0", &[(free, pass())]).await);
    assert!(e["case-mismatch"].is_object(), "{e}");
    ok(&run(&q, &id, "r1", &[("TC1", pass()), ("TC2", pass())]).await);
    let v = ok(&cmd(&q, &id, "pr1", &mv("pr")).await);
    assert_eq!(v["itemView"]["status"], "pr");
    d.stop();
}

/// Q4: back in QA after a code fail, a legacy item resumes in phase execution and finishes.
#[tokio::test(flavor = "current_thread")]
async fn legacy_qa_item_resumes_after_code_fail() {
    let (mut d, session, id) = legacy_in_qa("tc-legacy-refail").await;
    let (h, a, b, q) = (
        human(&d, &session),
        agent(&d, A),
        agent(&d, B),
        agent(&d, Q),
    );
    let free = "docs/test-cases/feature/login.md";
    ok(&run(&q, &id, "lr-r1", &[(free, json!({"fail": "code"}))]).await);
    ok(&cmd(&h, &id, "lr-ip", &mv("in-progress")).await);
    let head2 = "02".repeat(20);
    ok(&cmd(
        &a,
        &id,
        "lr-p2",
        &json!({"kind": "record-push", "sha": head2}),
    )
    .await);
    ok(&cmd(&a, &id, "lr-cr2", &mv("code-review")).await);
    let rep = md(&b, &id, "review2.md", "ok\n").await;
    let review = json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": head2});
    ok(&cmd(&b, &id, "lr-rv2", &review).await);
    ok(&cmd(&a, &id, "lr-qa2", &mv("qa")).await);
    let rep = md(&q, &id, "run2.md", "ran\n").await;
    let cases = [json!({"case": free, "outcome": "pass", "waiver": null})];
    let body = json!({"kind": "record-run", "report": rep, "head": head2, "cases": cases});
    ok(&cmd(&q, &id, "lr-r2", &body).await);
    let v = ok(&cmd(&q, &id, "lr-pr2", &mv("pr")).await);
    assert_eq!(v["itemView"]["status"], "pr");
    d.stop();
}
