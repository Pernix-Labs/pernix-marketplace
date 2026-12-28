//! `GET /api/agents` (assignee-start R2.1, R12.6, R12.14): the whole matrix on both listeners.

mod support;

use std::time::{Duration, Instant};

use pernix_orca::Method;
use pernix_orca::fake::Script;
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, catalog_fixture};

async fn until(c: &Client, path: &str, done: impl Fn(&Value) -> bool) -> Value {
    let t0 = Instant::now();
    loop {
        let r = c.get(path).await;
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        let v = r.json();
        if done(&v) || t0.elapsed() > Duration::from_secs(10) {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn source_is(s: &'static str) -> impl Fn(&Value) -> bool {
    move |v: &Value| v["source"] == s || v["agents"]["source"] == s
}

#[tokio::test(flavor = "current_thread")]
async fn matrix_read_returns_all_entries() {
    let mut d = Daemon::new("agents");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let lmh = json!(["low", "medium", "high"]);
    let want = json!([{
        "name": "claude", "label": "claude", "isDefault": true, "expert": true, "own": null,
        "models": [
            {"id": "opus-5.5", "label": "opus-5.5", "isDefault": true, "efforts": lmh, "recommended": true, "saved": false},
            {"id": "sonnet-5.5", "label": "sonnet-5.5", "isDefault": false, "efforts": lmh, "recommended": false, "saved": false},
        ],
    }]);
    for c in [human(&d, &session), agent(&d, "a1")] {
        let v = until(&c, "/api/agents", source_is("orca")).await;
        let r = c.get("/api/agents").await;
        assert_eq!(r.headers["content-type"], "application/json");
        assert_eq!(v["agents"], want, "{v}");
        assert!(v["reason"].is_null() && v["readAt"].is_i64(), "{v}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn matrix_read_reports_source() {
    let mut d = Daemon::new("agents-source");
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &["a1"]);
    d.start();
    let fresh = until(&d.cli(), "/api/agents", source_is("orca")).await;
    assert_eq!(fresh["source"], "orca", "{fresh}");
    let read_at = fresh["readAt"].as_i64().expect("readAt");
    let file: Value =
        serde_json::from_slice(&std::fs::read(d.data.join("agents.json")).unwrap()).unwrap();
    assert_eq!(file, fresh, "last-good file = the served matrix");
    d.stop();
    d.fake.stop();
    d.start();
    let v = d.cli().get("/api/agents").await.json();
    assert_eq!(v["source"], "stale", "{v}");
    assert_eq!(v["readAt"], read_at, "{v}");
    assert_eq!(v["agents"], fresh["agents"], "{v}");
    let reason = v["reason"].as_str().expect("reason");
    assert!(reason.starts_with("last-good list from 20"), "{reason}");
    assert!(reason.ends_with("Z, no Orca read yet"), "{reason}");
}

#[tokio::test(flavor = "current_thread")]
async fn system_status_reports_matrix_mode() {
    let refused = "catalog refused by Orca for claude: fake_capability_denied \
                   savedOnly is not supported by this host";
    type Prep = fn(&Daemon);
    let cases: [(&str, Prep, &str, Option<&str>); 7] = [
        ("orca", |_| {}, "orca", None),
        (
            "refused",
            |d| {
                d.fake.script(
                    Method::ModelCatalog,
                    Script::Error {
                        code: "fake_capability_denied".into(),
                        message: "savedOnly is not supported by this host".into(),
                    },
                );
            },
            "agents-only",
            Some(refused),
        ),
        (
            "shape",
            |d| copy(d, "bad-shape.json"),
            "agents-only",
            Some("catalog shape unknown for claude"),
        ),
        (
            "incomplete",
            |d| copy(d, "models-incomplete.json"),
            "agents-only",
            Some("catalog incomplete for claude"),
        ),
        (
            "listing",
            |d| copy(d, "models-listing.json"),
            "agents-only",
            Some("catalog incomplete for claude"),
        ),
        (
            "unavailable",
            |d| {
                std::fs::remove_file(d.data.join("agents.json")).unwrap();
                d.fake.stop();
            },
            "unavailable",
            Some("nothing read from Orca and no last-good list"),
        ),
        (
            "malformed",
            |d| {
                std::fs::write(d.data.join("agents.json"), b"{\"agents\": 7}").unwrap();
                d.fake.stop();
            },
            "unavailable",
            Some("last-good list malformed, renamed agents.json.bad-"),
        ),
    ];
    for (tag, prep, mode, why) in cases {
        let mut d = Daemon::new(&format!("mode-{tag}"));
        d.procs = Some(support::outside_peer());
        one_repo(&d, "alice", &["a1"]);
        prep(&d);
        d.start();
        let c = d.cli();
        let sys = until(&c, "/api/system", source_is(mode)).await;
        let a = &sys["agents"];
        assert_eq!(a["source"], mode, "{tag}: {a}");
        match why {
            None => assert!(a["reason"].is_null(), "{tag}: {a}"),
            Some(w) => {
                let r = a["reason"].as_str().unwrap_or_default();
                assert!(r.starts_with(w), "{tag}: {r}");
            }
        }
        let m = c.get("/api/agents").await.json();
        assert_eq!(
            (&m["source"], &m["readAt"], &m["reason"]),
            (&a["source"], &a["readAt"], &a["reason"]),
            "{tag}"
        );
        if mode == "agents-only" {
            assert_eq!(m["agents"][0]["name"], "claude", "{tag}: {m}");
            assert_eq!(m["agents"][0]["models"], json!([]), "{tag}: agent only");
        }
        if tag == "malformed" {
            let bad = std::fs::read_dir(&d.data)
                .unwrap()
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .any(|n| n.starts_with("agents.json.bad-"));
            assert!(bad, "malformed file moved aside");
        }
        if tag == "orca" {
            d.stop();
            d.fake.stop();
            d.start();
            let a = d.cli().get("/api/system").await.json()["agents"].clone();
            assert_eq!(a["source"], "stale", "{a}");
            let r = a["reason"].as_str().unwrap_or_default();
            assert!(r.starts_with("last-good list from "), "{r}");
            assert!(a["readAt"].is_i64(), "{a}");
        }
    }
}

fn copy(d: &Daemon, name: &str) {
    std::fs::copy(
        catalog_fixture(name),
        d.fixtures.join("agentSession.modelCatalog.json"),
    )
    .expect("catalog fixture");
}

/// Start check (C8): a plain agent (no FM bit) is refused `ActorNotAllowed { action: Start }`.
#[tokio::test(flavor = "current_thread")]
async fn start_check_refuses_non_spawner_first() {
    let mut d = Daemon::new("start-roles");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let id = create(&human(&d, &session), "c1", "task", "Start").await;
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
    let id = create(&human(&d, &session), "c1", "task", "Start").await;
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
