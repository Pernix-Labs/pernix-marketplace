//! `GET /api/agents` (assignee-start R2.1): the whole matrix on both listeners.

mod support;

use pernix_engine::rules::matrix::MATRIX;
use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

#[tokio::test(flavor = "current_thread")]
async fn matrix_read_returns_all_entries() {
    let mut d = Daemon::new("agents");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let want: Vec<Value> = MATRIX
        .iter()
        .map(|a| {
            json!({
                "name": a.name,
                "models": a.models.iter()
                    .map(|m| json!({"name": m.name, "workerStart": m.worker_start}))
                    .collect::<Vec<_>>(),
                "efforts": a.efforts,
                "passEffort": a.pass_effort,
                "stages": a.stages,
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

/// Start check (C8): `may_spawn` refuses before the verified-terminal check.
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
