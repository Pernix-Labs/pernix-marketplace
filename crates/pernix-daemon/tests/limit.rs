//! `GET` / `PUT /api/limit` (assignee-start C16, R13.2) and the count + limit on the board and
//! system views (R13.10).

mod support;

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Reply};

const FM: &str = "00";
const AG: &str = "01";
const WORKER: &str = "02";

/// Foreman `00` (root run coordinator), plain agent `01`, worker `02` in worktree `r1::/wt/one`.
fn world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[FM, AG, WORKER]);
    let path = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for row in t["terminals"].as_array_mut().unwrap() {
        if row["handle"] == handle(WORKER).as_str() {
            row["worktreeId"] = json!("r1::/wt/one");
        }
    }
    std::fs::write(&path, t.to_string()).unwrap();
    let mut runs = fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(handle(FM));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .unwrap();
    let session = seed_session(&d);
    d.start();
    (d, session)
}

async fn put(c: &Client, n: Value) -> Reply {
    c.put_json("/api/limit", &json!({ "inProgressLimit": n }))
        .await
}

async fn limit(c: &Client) -> Value {
    ok(&c.get("/api/limit").await)
}

/// R13.2: everyone reads; H (UI, CLI) and FM set at once; another agent is refused
/// `ActorNotAllowed { action: Override }`; outside 1..=99 is `BadRequest`; refusals change nothing.
#[tokio::test(flavor = "current_thread")]
async fn limit_route_read_set_actors() {
    let (d, session) = world("limit-route");
    let (ui, cli, fm, ag) = (human(&d, &session), d.cli(), agent(&d, FM), agent(&d, AG));
    for c in [&ui, &cli, &fm, &ag] {
        assert_eq!(limit(c).await, json!({"count": 0, "limit": 2}));
    }
    assert_eq!(
        ok(&put(&ui, json!(5)).await),
        json!({"count": 0, "limit": 5})
    );
    assert_eq!(
        ok(&put(&cli, json!(6)).await),
        json!({"count": 0, "limit": 6})
    );
    assert_eq!(
        ok(&put(&fm, json!(4)).await),
        json!({"count": 0, "limit": 4})
    );
    let e = err(&put(&ag, json!(7)).await, 403);
    assert_eq!(e["kind"], "rule", "{e}");
    assert_eq!(
        e["detail"]["rule"]["actor-not-allowed"]["action"], "override",
        "{e}"
    );
    for n in [json!(0), json!(100)] {
        let e = err(&put(&ui, n).await, 400);
        assert_eq!(e["kind"], "bad-request", "{e}");
        assert_eq!(
            e["detail"]["bad-request"]["field"], "inProgressLimit",
            "{e}"
        );
    }
    for n in [json!(70000), json!("3"), Value::Null] {
        let e = err(&put(&ui, n).await, 400);
        assert_eq!(e["kind"], "bad-request", "{e}");
    }
    assert_eq!(limit(&ag).await, json!({"count": 0, "limit": 4}));
}

/// Planned one-off with a matrix agent and model.
async fn planned(h: &Client, title: &str) -> String {
    let id = create(h, &format!("c-{title}"), "one-off", title).await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(h, &id, &format!("am-{title}"), &am).await);
    ok(&cmd(h, &id, &format!("pl-{title}"), &mv("planned")).await);
    id
}

async fn start(c: &Client, id: &str, body: &Value) -> Value {
    ok(&c.post_json(&format!("/api/items/{id}/start"), body).await)
}

fn check() -> Value {
    json!({"key": "start-check", "capacityOverride": null, "phase": "check"})
}

/// R13.10: board, system status and the limit route carry the same count and limit; a live
/// start lease counts.
#[tokio::test(flavor = "current_thread")]
async fn views_carry_count_and_limit() {
    let (d, session) = world("limit-views");
    let (h, fm) = (human(&d, &session), agent(&d, FM));
    let views = |want: Value| {
        let (h, want) = (h.clone(), want);
        async move {
            assert_eq!(limit(&h).await, want);
            assert_eq!(ok(&h.get("/api/board").await)["inProgress"], want);
            assert_eq!(ok(&h.get("/api/system").await)["inProgress"], want);
        }
    };
    views(json!({"count": 0, "limit": 2})).await;
    let one = planned(&h, "One").await;
    let lease = start(&fm, &one, &check()).await["lease"].clone();
    // The live lease counts before anything is recorded.
    views(json!({"count": 1, "limit": 2})).await;
    let record = json!({"key": "start-ctx_000000000001", "capacityOverride": null,
        "phase": "record", "lease": lease, "receipt": {"dispatch": "ctx_000000000001",
        "task": "task_000000000001", "terminal": handle(WORKER), "state": "ready"}});
    start(&fm, &one, &record).await;
    assert_eq!(item(&h, &one).await["status"], "in-progress");
    views(json!({"count": 1, "limit": 2})).await;
    ok(&put(&h, json!(3)).await);
    views(json!({"count": 1, "limit": 3})).await;
}
