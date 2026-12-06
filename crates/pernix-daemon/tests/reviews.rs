//! Review finding count and round cap over HTTP (api-gaps-2 R3, R4): `record-review`
//! `findings` stored in the round line (F5) and served on `RoundView.findings`; `null` without
//! a count or for a round loaded from a main-era line; `ReviewView.cap` and `QaView.cap`.
//! QA per-case verdicts (R5): stored (F6) in request order; path, repeat, note and Q4 refusals.

mod support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::world::*;
use support::{Daemon, Reply};

const A: &str = "a1"; // implementer
const B: &str = "b2"; // reviewer

fn start(name: &str) -> (Daemon, PathBuf, String) {
    let mut d = Daemon::new(name);
    let main = one_repo(&d, "alice", &[A, B]);
    let session = seed_session(&d);
    d.start();
    (d, main, session)
}

/// Code Review item with round 1 open.
async fn in_review(d: &Daemon, session: &str) -> String {
    let h = human(d, session);
    let id = create(&h, "c1", "one-off", "T").await;
    to_code_review(d, &h, &id, A).await;
    id
}

async fn record(d: &Daemon, id: &str, findings: Option<u16>) -> Value {
    let b = agent(d, B);
    let rep = md(&b, id, "review.md", "report\n").await;
    let mut body = json!({"kind": "record-review", "report": rep, "verdict": "changes-requested"});
    if let Some(n) = findings {
        body["findings"] = json!(n);
    }
    ok(&cmd(&b, id, "rr", &body).await)
}

fn reviews_file(main: &Path, id: &str) -> String {
    let p = find_dir(main, id).expect("item dir").join("reviews.jsonl");
    std::fs::read_to_string(p).expect("reviews file")
}

/// R3.1: the count is stored in the round line and served on `RoundView.findings`.
#[tokio::test(flavor = "current_thread")]
async fn record_review_findings_served() {
    let (mut d, main, session) = start("rv-findings");
    let id = in_review(&d, &session).await;
    // Outside `u16`: serde 400 on the body, nothing recorded.
    let b = agent(&d, B);
    let rep = md(&b, &id, "review.md", "report\n").await;
    for (i, bad) in [json!(65536), json!(-1)].into_iter().enumerate() {
        let body =
            json!({"kind": "record-review", "report": rep, "verdict": "pass", "findings": bad});
        let e = err(&cmd(&b, &id, &format!("b{i}"), &body).await, 400);
        assert_eq!(e["detail"]["bad-request"]["field"], "body", "{e}");
    }
    let v = record(&d, &id, Some(3)).await;
    assert_eq!(v["itemView"]["review"]["rounds"][0]["findings"], 3, "{v}");
    let h = human(&d, &session);
    assert_eq!(item(&h, &id).await["review"]["rounds"][0]["findings"], 3);
    let file = reviews_file(&main, &id);
    assert!(
        file.contains(r#""verdict":"changes-requested","findings":3,"w":"#),
        "{file}"
    );
    d.stop();
}

/// R3.2: no count -> `null` and no `findings` key in the line (main-era bytes); the same round
/// loaded from that line after a restart is `null` too.
#[tokio::test(flavor = "current_thread")]
async fn findings_null_without_count_or_old_round() {
    let (mut d, main, session) = start("rv-null");
    let id = in_review(&d, &session).await;
    let v = record(&d, &id, None).await;
    let round = &v["itemView"]["review"]["rounds"][0];
    assert_eq!(round.get("findings"), Some(&Value::Null), "{v}");
    let file = reviews_file(&main, &id);
    assert!(!file.contains("findings"), "{file}");
    d.stop();
    d.start();
    let h = human(&d, &session);
    let round = &item(&h, &id).await["review"]["rounds"][0];
    assert_eq!(round.get("findings"), Some(&Value::Null), "{round}");
    d.stop();
}

/// R4.1: `ReviewView.cap` and `QaView.cap` are the rules' round cap (3).
#[tokio::test(flavor = "current_thread")]
async fn item_view_cap_equals_round_cap() {
    let (mut d, _main, session) = start("rv-cap");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let v = item(&h, &id).await;
    // `pernix_rules::ROUND_CAP`; pernix-rules is not a dependency of this crate.
    assert_eq!(
        (&v["review"]["cap"], &v["qa"]["cap"]),
        (&json!(3), &json!(3))
    );
    d.stop();
}

const C: &str = "c3"; // case author
const D: &str = "d4"; // case reviewer
const CA: &str = "docs/test-cases/feature/login.md";
const CB: &str = "docs/test-cases/product/a.md";

/// QA item in phase cases with case set `[CA, CB]`; returns the case reviewer's client too.
async fn in_case_review(name: &str) -> (Daemon, PathBuf, String, String) {
    let mut d = Daemon::new(name);
    let main = one_repo(&d, "alice", &[A, B, C, D]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    to_qa_cases(&d, &h, &id, [A, B, C], &[CA, CB]).await;
    (d, main, session, id)
}

async fn case_review(d: &Daemon, id: &str, key: &str, verdict: &str, cases: Value) -> Reply {
    let q = agent(d, D);
    let rep = md(&q, id, "case-review.md", "ok\n").await;
    let body =
        json!({"kind": "record-case-review", "report": rep, "verdict": verdict, "cases": cases});
    cmd(&q, id, key, &body).await
}

/// `state.json` and `history.jsonl` bytes: a refusal changes neither.
fn snapshot(main: &Path, id: &str) -> (Vec<u8>, Vec<u8>) {
    let dir = find_dir(main, id).expect("item dir");
    let read = |f: &str| std::fs::read(dir.join(f)).unwrap_or_default();
    (read("state.json"), read("history.jsonl"))
}

/// Refused 422 with `detail`; nothing changed.
async fn refused(d: &Daemon, main: &Path, id: &str, verdict: &str, cases: Value, detail: Value) {
    let before = snapshot(main, id);
    let r = case_review(d, id, "bad", verdict, cases).await;
    let e = err(&r, 422);
    assert_eq!((&e["kind"], &e["detail"]), (&json!("rule"), &detail), "{e}");
    assert_eq!(snapshot(main, id), before);
}

fn shape() -> Value {
    json!({"rule": {"text": {"shape": {"field": "qa-case-path"}}}})
}

/// R5.1: per-case verdicts stored (F6) and served in request order.
#[tokio::test(flavor = "current_thread")]
async fn case_reviews_stored_in_request_order() {
    let (mut d, main, session, id) = in_case_review("rv-cases-order").await;
    let cases = json!([
        {"case": CB, "verdict": "pass"},
        {"case": CA, "verdict": "changes-requested", "note": "Step 3 has no expected result"},
    ]);
    let v = ok(&case_review(&d, &id, "cr", "changes-requested", cases).await);
    let want = json!([
        {"case": CB, "verdict": "pass", "note": null},
        {"case": CA, "verdict": "changes-requested", "note": "Step 3 has no expected result"},
    ]);
    assert_eq!(v["itemView"]["qa"]["caseReviews"], want, "{v}");
    let state = String::from_utf8(snapshot(&main, &id).0).unwrap();
    assert!(state.contains("\"caseReviews\": ["), "{state}");
    d.stop();
    d.start();
    let h = human(&d, &session);
    assert_eq!(item(&h, &id).await["qa"]["caseReviews"], want);
    d.stop();
}

/// R5.3: a path outside the current case set is refused; nothing changes.
#[tokio::test(flavor = "current_thread")]
async fn case_path_not_current_is_422() {
    let (mut d, main, _session, id) = in_case_review("rv-cases-path").await;
    let cases = json!([{"case": "docs/test-cases/product/zz.md", "verdict": "pass"}]);
    refused(&d, &main, &id, "changes-requested", cases, shape()).await;
    d.stop();
}

/// R5.4: a repeated path is refused; nothing changes.
#[tokio::test(flavor = "current_thread")]
async fn case_path_twice_is_422() {
    let (mut d, main, _session, id) = in_case_review("rv-cases-twice").await;
    let cases = json!([
        {"case": CA, "verdict": "pass"},
        {"case": CA, "verdict": "changes-requested", "note": "x"},
    ]);
    refused(&d, &main, &id, "changes-requested", cases, shape()).await;
    d.stop();
}

/// R5.5: a note failing `check_reason` is refused; nothing changes.
#[tokio::test(flavor = "current_thread")]
async fn case_note_bad_is_422() {
    let (mut d, main, _session, id) = in_case_review("rv-cases-note").await;
    let long = "n".repeat(2049);
    let bad = [
        ("", json!({"too-short": {"field": "reason", "min": 1}})),
        (
            long.as_str(),
            json!({"too-long": {"field": "reason", "max": 2048}}),
        ),
    ];
    for (note, text) in bad {
        let cases = json!([{"case": CA, "verdict": "changes-requested", "note": note}]);
        let detail = json!({"rule": {"text": text}});
        refused(&d, &main, &id, "changes-requested", cases, detail).await;
    }
    d.stop();
}

/// R5.9 (Q4): overall `pass` with a `changes-requested` case is refused; nothing changes.
#[tokio::test(flavor = "current_thread")]
async fn pass_with_changes_requested_case_is_422() {
    let (mut d, main, _session, id) = in_case_review("rv-cases-q4").await;
    let cases = json!([
        {"case": CA, "verdict": "pass"},
        {"case": CB, "verdict": "changes-requested"},
    ]);
    refused(&d, &main, &id, "pass", cases, shape()).await;
    let cases = json!([{"case": CA, "verdict": "pass"}, {"case": CB, "verdict": "pass"}]);
    let v = ok(&case_review(&d, &id, "ok", "pass", cases).await);
    assert_eq!(v["itemView"]["qa"]["phase"], "execution", "{v}");
    d.stop();
}

/// R2-10: after a rebase the old reviewed head is no ancestor of the new one; round 2 starts
/// at the merge-base with the default branch, not at the pre-rebase head.
#[tokio::test(flavor = "current_thread")]
async fn rebased_round_starts_at_merge_base() {
    let (d, main, session) = start("rebased-round");
    let git = |args: &[&str]| d.scratch.ok(&main, args).trim().to_owned();
    git(&["remote", "set-head", "origin", "main"]);
    git(&["checkout", "-q", "-b", "feat/a"]);
    git(&["commit", "-q", "--allow-empty", "-m", "a"]);
    let a = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "main moved"]);
    git(&["push", "-q", "origin", "main"]);
    let base = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "-b", "feat/b"]);
    git(&["commit", "-q", "--allow-empty", "-m", "a rebased"]);
    let b = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "main"]);

    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let impl_ = agent(&d, A);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": actor(A)}}});
    let steps = [
        (
            &h,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (&h, mv("planned")),
        (&h, start),
        (&impl_, json!({"kind": "record-branch", "branch": "feat/a"})),
        (&impl_, json!({"kind": "record-push", "sha": a})),
        (&impl_, mv("code-review")),
    ];
    for (i, (c, body)) in steps.iter().enumerate() {
        ok(&cmd(c, &id, &format!("s{i}"), body).await);
    }
    record(&d, &id, None).await;
    let rv = agent(&d, B);
    ok(&cmd(&rv, &id, "back", &mv("in-progress")).await);
    ok(&cmd(&impl_, &id, "p2", &json!({"kind": "record-push", "sha": b})).await);
    let v = ok(&cmd(&impl_, &id, "cr2", &mv("code-review")).await);
    let round = &v["itemView"]["review"]["rounds"][1];
    assert_eq!(round["to"], b.as_str(), "{round}");
    assert_eq!(round["from"], base.as_str(), "{round}");
}
