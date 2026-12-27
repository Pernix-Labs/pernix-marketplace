//! Daemon merge executor end to end (design P3 "Integration tests"): the in-process daemon, the
//! cargo-built `fake-gh` answering both GraphQL rounds from a fixture, scratch HOME and data.
//! Auto Merge on merges on request; off merges on grant; GitHub's `errors` raise Attention with
//! no repeat call; a new push clears the refusal. No test runs the real `gh`.

mod support;

use std::time::{Duration, Instant};

use pernix_engine::ci::merge::{mutation, query_id};
use pernix_engine::model::GitSha;
use serde_json::{Value, json};
use support::world::*;
use support::{CI_FIRST, CI_HEAD, Client, Daemon, GH_NO_LOGIN, ci_item, gh_ok};

const MIN: u64 = 60_000;
/// Merge commit of `merge-ok.json`.
const MERGED: &str = "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a";
const PUSHED: &str = "6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b";

/// Polls `f` for up to 10 s, 50 ms apart.
async fn until<F: AsyncFnMut() -> bool>(what: &str, mut f: F) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f().await {
        assert!(Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Merge rounds in the `fake-gh` log as `(query, mutation)` counts. Every round runs
/// `gh api graphql` with the body on stdin, so the body size tells the merge rounds from CI.
fn merge_calls(d: &Daemon) -> (usize, usize) {
    let head = GitSha::parse(CI_HEAD).expect("head");
    let q = format!("stdin={}", query_id("o", "r", 7).len());
    let m = format!("stdin={}", mutation("PR_7", head).len());
    let log = std::fs::read_to_string(d.gh_dir.join("fake-gh.log")).unwrap_or_default();
    let n = |s: &str| log.lines().filter(|l| l.ends_with(s)).count();
    (n(&q), n(&m))
}

/// Started daemon over [`Daemon::ci_world`] answering from `fixture`; item in PR #7 with CI
/// green, Auto Merge `auto` and an approved verdict on [`CI_HEAD`].
async fn ready(tag: &str, fixture: &str, auto: bool) -> (Daemon, Client, Client, String) {
    let mut d = Daemon::new(tag);
    let session = d.ci_world();
    d.gh(&gh_ok(fixture, 0));
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    let am = json!({"kind": "set-auto-merge", "on": auto});
    ok(&cmd(&h, &id, "m0", &am).await);
    d.ci_advance(&h, CI_FIRST).await;
    until("ci green", async || {
        item(&h, &id).await["pr"]["ci"] == "green"
    })
    .await;
    let v = json!({"kind": "record-verdict", "verdict": "approved"});
    ok(&cmd(&h, &id, "m1", &v).await);
    let pr = item(&h, &id).await["pr"].clone();
    assert_eq!(pr["verdictHead"], CI_HEAD, "{pr}");
    (d, h, a, id)
}

async fn request(d: &Daemon, h: &Client, id: &str) {
    let v = ok(&cmd(h, id, "m2", &json!({"kind": "request-merge"})).await);
    assert!(v.to_string().contains("merge-requested"), "{v}");
    d.ci_advance(h, 1).await;
}

async fn merged(h: &Client, id: &str) -> Value {
    item(h, id).await["pr"]["merged"].clone()
}

fn has_flag(v: &Value, reason: &str) -> bool {
    v["flags"]
        .as_array()
        .is_some_and(|f| f.iter().any(|f| f["reason"] == reason))
}

#[tokio::test(flavor = "current_thread")]
async fn auto_merge_on_merges_on_request() {
    let (d, h, _a, id) = ready("merge-on", "merge-ok.json", true).await;
    d.ci_advance(&h, 5 * MIN).await;
    tokio::time::sleep(SHORT).await;
    assert_eq!(merge_calls(&d), (0, 0), "no merge before the request");
    assert_eq!(merged(&h, &id).await, Value::Null);

    request(&d, &h, &id).await;
    until("merged", async || merged(&h, &id).await == MERGED).await;
    assert_eq!(merge_calls(&d), (1, 1), "two GraphQL rounds");
    let v = item(&h, &id).await;
    let last = v["history"].as_array().expect("history").last().cloned();
    assert_eq!(
        last.as_ref().map(|e| &e["actor"]),
        Some(&json!("system")),
        "{v}"
    );
    assert!(!has_flag(&v, "merge-refused"), "{v}");
}

#[tokio::test(flavor = "current_thread")]
async fn auto_merge_off_merges_on_grant() {
    let (d, h, _a, id) = ready("merge-off", "merge-ok.json", false).await;
    request(&d, &h, &id).await;
    d.ci_advance(&h, 10 * MIN).await;
    tokio::time::sleep(SHORT).await;
    assert_eq!(merge_calls(&d), (0, 0), "no permission, no merge");
    let v = item(&h, &id).await;
    assert_eq!(v["pr"]["merged"], Value::Null, "{v}");
    assert!(has_flag(&v, "merge-permission"), "{v}");

    ok(&cmd(&h, &id, "m3", &json!({"kind": "grant-merge"})).await);
    d.ci_advance(&h, 1).await;
    until("merged", async || merged(&h, &id).await == MERGED).await;
    assert_eq!(merge_calls(&d), (1, 1));
}

#[tokio::test(flavor = "current_thread")]
async fn errors_raise_attention_once_and_push_clears() {
    let (mut d, h, a, id) = ready("merge-refused", "green.json", true).await;
    d.gh(&gh_ok("merge-refused.json", 0));
    request(&d, &h, &id).await;
    until("refused", async || {
        item(&h, &id).await["pr"]["mergeRefused"].is_object()
    })
    .await;
    let v = item(&h, &id).await;
    assert_eq!(
        v["pr"]["mergeRefused"]["message"], r#"Required status check "e2e" is expected."#,
        "{v}"
    );
    assert!(has_flag(&v, "merge-refused"), "{v}");
    assert_eq!(merge_calls(&d), (1, 0), "round 1 refused, no round 2");

    // CI keeps polling; the merge is not tried again until an input changes (R8.7).
    for _ in 0..3 {
        d.ci_advance(&h, 20 * MIN).await;
        tokio::time::sleep(SHORT).await;
    }
    assert_eq!(merge_calls(&d), (1, 0), "no repeat call");
    assert!(item(&h, &id).await["pr"]["mergeRefused"].is_object());

    let push = json!({"kind": "record-push", "sha": PUSHED});
    ok(&cmd(&a, &id, "m4", &push).await);
    let v = item(&h, &id).await;
    assert!(v["pr"].get("mergeRefused").is_none(), "{v}");
    assert!(!has_flag(&v, "merge-refused"), "{v}");
    // The verdict was on the old head: no merge until a new verdict.
    d.ci_advance(&h, 20 * MIN).await;
    tokio::time::sleep(SHORT).await;
    assert_eq!(merge_calls(&d), (1, 0));
    assert_eq!(merged(&h, &id).await, Value::Null);
}

/// it_abec27b9b0: `gh` fails to read the token for a while. The merge is not refused: the item
/// says it waits for GitHub, and the next try after `gh` answers again merges once.
#[tokio::test(flavor = "current_thread")]
async fn brief_token_failure_waits_then_merges() {
    let (mut d, h, _a, id) = ready("merge-retry", "merge-ok.json", true).await;
    d.gh(GH_NO_LOGIN);
    request(&d, &h, &id).await;
    until("merge tried", async || {
        let pr = item(&h, &id).await;
        pr.get("mergeWaiting").is_some() || pr["pr"]["mergeRefused"].is_object()
    })
    .await;
    let v = item(&h, &id).await;
    assert!(v["pr"].get("mergeRefused").is_none(), "{v}");
    assert!(!has_flag(&v, "merge-refused"), "{v}");

    d.gh(&gh_ok("merge-ok.json", 0));
    d.ci_advance(&h, MIN).await;
    until("merged", async || merged(&h, &id).await == MERGED).await;
    assert_eq!(merge_calls(&d), (1, 1), "one merge call");
    assert!(item(&h, &id).await.get("mergeWaiting").is_none());
}
