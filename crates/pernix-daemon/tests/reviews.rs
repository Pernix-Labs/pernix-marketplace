//! Review finding count and round cap over HTTP (api-gaps-2 R3, R4): `record-review`
//! `findings` stored in the round line (F5) and served on `RoundView.findings`; `null` without
//! a count or for a round loaded from a main-era line; `ReviewView.cap` and `QaView.cap`.

mod support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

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
    let id = create(&h, "c1", "task", "T").await;
    to_code_review(d, &h, &id, A).await;
    id
}

async fn record(d: &Daemon, id: &str, head: &str, findings: Option<u16>) -> Value {
    let b = agent(d, B);
    let rep = md(&b, id, "review.md", "report\n").await;
    let mut body = json!({"kind": "record-review", "report": rep, "verdict": "changes-requested", "head": head});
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
        let body = json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": "01".repeat(20), "findings": bad});
        let e = err(&cmd(&b, &id, &format!("b{i}"), &body).await, 400);
        assert_eq!(e["detail"]["bad-request"]["field"], "body", "{e}");
    }
    let v = record(&d, &id, &"01".repeat(20), Some(3)).await;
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
    let v = record(&d, &id, &"01".repeat(20), None).await;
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
    let id = create(&h, "c1", "task", "T").await;
    let v = item(&h, &id).await;
    // `pernix_rules::ROUND_CAP`; pernix-rules is not a dependency of this crate.
    assert_eq!(
        (&v["review"]["cap"], &v["qa"]["cap"]),
        (&json!(3), &json!(3))
    );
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
    let id = create(&h, "c1", "task", "T").await;
    approve_cases(&h, &id, "tc", CASES).await;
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
    record(&d, &id, &a, None).await;
    let rv = agent(&d, B);
    ok(&cmd(&rv, &id, "back", &mv("in-progress")).await);
    ok(&cmd(&impl_, &id, "p2", &json!({"kind": "record-push", "sha": b})).await);
    let v = ok(&cmd(&impl_, &id, "cr2", &mv("code-review")).await);
    let round = &v["itemView"]["review"]["rounds"][1];
    assert_eq!(round["to"], b.as_str(), "{round}");
    assert_eq!(round["from"], base.as_str(), "{round}");
}
