//! Project routes over the listeners (project-store D1 "Key on the wire", D8, D13): sanitized
//! charter HTML, the stored key on `?project=`, and the UI-only `event: project` frame.

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon};

const KEY: &str = "project-1";
/// Orca id of `KEY`; differs from its name.
const ID: &str = "project-id-1";
/// A second Orca project with no repo, its name holding `/` and `.`.
const SLASHED: &str = "team/p.1";

/// Daemon over `r1` in Orca project `KEY`, plus project `SLASHED`; returns once `KEY` is served.
async fn world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    // Claim-less CLI callers are `Human` (outside any Orca terminal).
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &["a1"]);
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    p["projects"][1]["displayName"] = json!(SLASHED);
    p["projects"][1]["sourceRepoIds"] = json!([]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    for _ in 0..100 {
        if h.get(&format!("/api/project?project={KEY}")).await.status == 200 {
            return (d, session);
        }
        h.post_json("/api/orca/read-now", &json!({})).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("project {KEY} never served");
}

fn commands(key: &str) -> String {
    format!("/api/project/commands?project={key}")
}

async fn save(c: &Client, k: &str, base: Value, text: &str) -> Value {
    let body = json!({"kind": "save-charter", "base": base, "text": text});
    ok(&idem(c, k).post_json(&commands(KEY), &body).await)
}

/// R1.7: charter HTML is the item renderer's sanitized output, in the view and in history.
#[tokio::test(flavor = "current_thread")]
async fn charter_html_sanitized() {
    let (d, session) = world("proj-html").await;
    let h = human(&d, &session);
    let src = "# Goal\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1))\n\n- [ ] K1\n";
    let r = save(&h, "c1", Value::Null, src).await;
    assert_eq!(
        (r["held"].clone(), r["repos"].clone()),
        (json!(1), json!(1))
    );
    assert_eq!(r["summary"], "Saved.");
    for c in [h.clone(), d.cli()] {
        let v = ok(&c.get(&format!("/api/project?project={KEY}")).await);
        assert_eq!(v["charter"]["text"], src);
        let html = v["charter"]["html"].as_str().expect("html");
        assert!(html.contains("<h1>"), "{html}");
        assert!(html.contains("checkbox"), "{html}");
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("javascript:"), "{html}");
        let hist = ok(&c.get(&format!("/api/project/history?project={KEY}")).await);
        assert_eq!(hist[0]["kind"], "charter-saved");
        assert_eq!(hist[0]["charter"]["html"], v["charter"]["html"]);
    }
}

/// R4.1, D1: `project=` is the stored key (the Orca name), never the Orca id; `/` travels
/// percent-encoded; a space or no `project=` is a bad request.
#[tokio::test(flavor = "current_thread")]
async fn project_key_is_stored_name() {
    let (d, session) = world("proj-key").await;
    let h = human(&d, &session);
    let sys = ok(&h.get("/api/system").await);
    let row = sys["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .find(|p| p["key"] == ID)
        .expect("project row");
    assert_eq!(row["name"], KEY);
    assert_eq!(sys["repos"][0]["project"], KEY);

    let v = ok(&h.get(&format!("/api/project?project={KEY}")).await);
    assert_eq!(
        (v["project"].clone(), v["repos"].clone()),
        (json!(KEY), json!(1))
    );
    let v = ok(&h
        .get(&format!("/api/project?project={KEY}&retired=true"))
        .await);
    assert_eq!(v["project"], KEY);
    for path in ["/api/project", "/api/project/history"] {
        let e = err(&h.get(&format!("{path}?project={ID}")).await, 404);
        assert_eq!(e["detail"]["not-found"]["id"], "project", "{path}");
        for q in ["?project=a%20b", "", "?retired=true"] {
            let e = err(&h.get(&format!("{path}{q}")).await, 400);
            assert_eq!(e["detail"]["bad-request"]["field"], "project", "{path}{q}");
        }
    }
    let e = err(
        &idem(&h, "w1")
            .post_json(&commands(ID), &json!({"kind": "add-ruling", "quote": "q"}))
            .await,
        404,
    );
    assert_eq!(e["detail"]["not-found"]["id"], "project");

    // Percent-encoded `/` round-trips; a project with no open repo reads empty, refuses writes.
    let v = ok(&d.cli().get("/api/project?project=team%2Fp.1").await);
    assert_eq!(
        (v["project"].clone(), v["repos"].clone()),
        (json!(SLASHED), json!(0))
    );
    assert_eq!(v["rulings"], json!([]));
    let e = err(
        &idem(&h, "w2")
            .post_json(
                "/api/project/commands?project=team%2Fp.1",
                &json!({"kind": "add-ruling", "quote": "q"}),
            )
            .await,
        503,
    );
    assert_eq!(e["detail"]["unavailable"]["reason"], "project repo");
}

/// R4.5, D13: a project change sends `event: project` with the key on the UI stream, with a
/// ring id so `Last-Event-ID` replay covers it.
#[tokio::test(flavor = "current_thread")]
async fn project_frame_on_change() {
    let (d, session) = world("proj-frame").await;
    let h = human(&d, &session);
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    save(&h, "f1", Value::Null, "# K\n").await;
    let frame = loop {
        let f = sse
            .next(Duration::from_secs(5))
            .await
            .expect("project frame");
        if f.contains("event: project") {
            break f;
        }
    };
    assert!(frame.lines().any(|l| l.starts_with("id: ")), "{frame}");
    let (_, data) = parse_frame(&frame);
    assert_eq!(data, json!({"project": KEY}));
}

/// R4.5, Q9: `pernix watch` never sees a project change.
#[tokio::test(flavor = "current_thread")]
async fn project_frame_never_reaches_watch() {
    let (d, session) = world("proj-watch").await;
    let h = human(&d, &session);
    let drain = async || {
        let r = agent(&d, "a1").get("/api/events?board=set&drain=1").await;
        assert_eq!(r.status, 200, "{}", text(&r));
        String::from_utf8(r.body.to_vec()).expect("utf-8")
    };
    drain().await;
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    save(&h, "w1", Value::Null, "# K\n").await;
    let rule = json!({"kind": "add-ruling", "quote": "keep it"});
    ok(&idem(&h, "w2").post_json(&commands(KEY), &rule).await);
    let body = drain().await;
    assert!(!body.contains("event: project"), "{body}");
    assert!(!body.contains(KEY), "{body}");
    // The UI stream got both.
    let frames = sse.drain(SHORT).await;
    assert!(
        frames
            .iter()
            .filter(|(_, v)| *v == json!({"project": KEY}))
            .count()
            >= 2,
        "{frames:?}"
    );
}

/// F14, F5: a bad `retired`, `before` or `limit` names that field; `limit` is 1-200.
#[tokio::test(flavor = "current_thread")]
async fn retired_bad_value_names_retired() {
    let (d, session) = world("proj-query").await;
    let h = human(&d, &session);
    for (path, q, field) in [
        ("/api/project", "&retired=1", "retired"),
        ("/api/project/history", "&before=x", "before"),
        ("/api/project/history", "&before=pe_00000000ff", "before"),
        ("/api/project/history", "&limit=0", "limit"),
        ("/api/project/history", "&limit=201", "limit"),
        ("/api/project/history", "&limit=a", "limit"),
    ] {
        let e = err(&h.get(&format!("{path}?project={KEY}{q}")).await, 400);
        assert_eq!(e["detail"]["bad-request"]["field"], field, "{path}{q}");
    }
    for q in ["&limit=1", "&limit=200"] {
        ok(&h
            .get(&format!("/api/project/history?project={KEY}{q}"))
            .await);
    }
}

/// Experts R6.1, D10: an item agent reads the lookup of its item with no instructions, the
/// human reads them.
#[tokio::test(flavor = "current_thread")]
async fn expert_lookup_hides_instructions_from_agents() {
    let (d, session) = world("expert-read").await;
    let h = human(&d, &session);
    let add = json!({"kind": "add-expert", "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA."});
    ok(&idem(&h, "e1").post_json(&commands(KEY), &add).await);
    let mut item = new_item("task", "Item");
    item["project"] = json!(KEY);
    let id = ok(&idem(&h, "i1").post_json("/api/items", &item).await)["item"].clone();
    let path = format!("/api/experts?item={}", id.as_str().expect("item id"));
    let a = ok(&agent(&d, "a1").get(&path).await);
    assert_eq!(
        (a[0]["scope"].clone(), a[0]["instructions"].clone()),
        (json!("project"), Value::Null),
        "{a}"
    );
    assert_eq!(a[0]["instructionsHidden"], true, "{a}");
    let v = ok(&h.get(&path).await);
    assert_eq!(v[0]["instructions"], "You are a DBA.", "{v}");
}

/// Experts D4, R6.1: an item agent's write to global experts is refused, and any other command
/// kind on that route is `bad-request`.
#[tokio::test(flavor = "current_thread")]
async fn expert_commands_refuse_agents_and_other_kinds() {
    let (d, session) = world("expert-write").await;
    let h = human(&d, &session);
    let add = json!({"kind": "add-expert", "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA."});
    let e = err(
        &idem(&agent(&d, "a1"), "w1")
            .post_json("/api/experts/commands", &add)
            .await,
        403,
    );
    assert_eq!(e["detail"]["rule"], "experts-who", "{e}");
    let save = json!({"kind": "save-charter", "base": null, "text": "Goal"});
    let e = err(
        &idem(&h, "w2")
            .post_json("/api/experts/commands", &save)
            .await,
        400,
    );
    assert_eq!(e["detail"]["bad-request"]["field"], "command", "{e}");
}
