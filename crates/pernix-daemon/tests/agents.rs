//! `GET /api/agents` (assignee-start R2.1): the whole matrix on both listeners.

mod support;

use pernix_engine::rules::matrix::Matrix;
use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

#[tokio::test(flavor = "current_thread")]
async fn matrix_read_returns_all_entries() {
    let mut d = Daemon::new("agents");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    // Wire until task 10.3: agent efforts = union of its models' efforts, workerStart = id.
    let want: Vec<Value> = Matrix::placeholder()
        .agents()
        .iter()
        .map(|a| {
            let mut efforts = Vec::new();
            for e in a.models.iter().flat_map(|m| m.efforts.iter()) {
                if !efforts.contains(e) {
                    efforts.push(*e);
                }
            }
            json!({
                "name": a.name.as_str(),
                "models": a.models.iter()
                    .map(|m| json!({"name": m.id.as_str(), "workerStart": m.id.as_str(), "recommended": m.recommended}))
                    .collect::<Vec<_>>(),
                "passEffort": !efforts.is_empty(),
                "efforts": efforts,
            })
        })
        .collect();
    assert!(!want.is_empty());
    for c in [human(&d, &session), agent(&d, "a1")] {
        let r = c.get("/api/agents").await;
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        assert_eq!(r.headers["content-type"], "application/json");
        assert_eq!(r.json(), json!({ "agents": want }));
    }
}

/// Start check (C8): a plain agent (no FM bit) is refused `ActorNotAllowed { action: Start }`.
#[tokio::test(flavor = "current_thread")]
async fn start_check_refuses_non_spawner_first() {
    let mut d = Daemon::new("start-roles");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let id = create(&human(&d, &session), "c1", "one-off", "Start").await;
    let body = json!({"key": "k1", "capacityOverride": null, "phase": "check"});
    let r = agent(&d, "a1")
        .post_json(&format!("/api/items/{id}/start"), &body)
        .await;
    let e = err(&r, 403);
    assert_eq!(e["kind"], "rule", "{e}");
    assert_eq!(
        e["detail"]["rule"]["actor-not-allowed"]["action"], "start",
        "{e}"
    );
}

/// Start check (C8): a human (H, though it holds FM) is refused
/// `ActorNotAllowed { action: Start }` before the verified-terminal check answers `NotVerified`.
#[tokio::test(flavor = "current_thread")]
async fn start_check_refuses_human_before_not_verified() {
    let mut d = Daemon::new("start-human");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let id = create(&human(&d, &session), "c1", "one-off", "Start").await;
    let body = json!({"key": "k1", "capacityOverride": null, "phase": "check"});
    let r = d
        .cli()
        .post_json(&format!("/api/items/{id}/start"), &body)
        .await;
    let e = err(&r, 403);
    assert_eq!(e["kind"], "rule", "{e}");
    let na = &e["detail"]["rule"]["actor-not-allowed"];
    assert_eq!(na["action"], "start", "{e}");
    assert_eq!(na["role"], "H", "{e}");
}
