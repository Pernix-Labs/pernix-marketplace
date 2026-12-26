//! Experts of an item over the listeners (it_6ecb454421 task 2): `GET` and `POST
//! /api/items/{id}/experts`, History lines, rights, closed items and suggestions.

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Reply};

const KEY: &str = "project-1";

/// Daemon over `r1` in Orca project `KEY`; returns once `KEY` is served.
async fn world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    // Claim-less CLI callers are `Human` (outside any Orca terminal).
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &["a1"]);
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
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

/// A project expert; returns its id.
async fn add_expert(h: &Client, k: &str, name: &str, about: &str) -> String {
    let body = json!({"kind": "add-expert", "name": name, "description": about,
        "instructions": "Secret persona text."});
    let r = idem(h, k)
        .post_json(&format!("/api/project/commands?project={KEY}"), &body)
        .await;
    ok(&r)["id"].as_str().expect("id").to_owned()
}

/// A Spec item of project `KEY`; returns its id.
async fn spec(h: &Client, k: &str, title: &str) -> String {
    let mut body = new_item("spec", title);
    body["project"] = json!(KEY);
    let r = idem(h, k).post_json("/api/items", &body).await;
    ok(&r)["item"].as_str().expect("item id").to_owned()
}

async fn view(c: &Client, id: &str) -> Value {
    ok(&c.get(&format!("/api/items/{id}/experts")).await)
}

async fn post(c: &Client, id: &str, k: &str, body: &Value) -> Reply {
    idem(c, k)
        .post_json(&format!("/api/items/{id}/experts"), body)
        .await
}

/// History summaries of the expert lines, in shown order.
async fn history(h: &Client, id: &str) -> Vec<Value> {
    item(h, id).await["history"]
        .as_array()
        .expect("history")
        .iter()
        .map(|e| e["op"].clone())
        .filter(|op| {
            op.as_object()
                .is_some_and(|o| o.keys().any(|k| k.starts_with("expert-")))
        })
        .collect()
}

/// R1.1, R1.4, R1.5, R1.9: assign, change part, replace and unassign, each in History; the UI
/// stream gets `item-experts` after an append. No answer holds the instructions.
#[tokio::test(flavor = "current_thread")]
async fn assign_change_unassign_with_history() {
    let (d, session) = world("ie-flow").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let mongo = add_expert(&h, "e2", "Mongo DBA", "Documents").await;
    let id = spec(&h, "i1", "Plan").await;
    let mut sse = Sse::open(&d, &session, None).await;

    let v = ok(&post(
        &h,
        &id,
        "a1",
        &json!({"op": "assign", "expert": dba, "part": "design"}),
    )
    .await);
    assert_eq!(v["assigned"][0]["expert"], json!(dba), "{v}");
    assert_eq!(v["assigned"][0]["part"], "design");
    assert_eq!(v["assigned"][0]["state"], "here");
    assert_eq!(v["assigned"][0]["asked"]["count"], 0);
    assert_eq!(
        v["choices"],
        json!([{"expert": mongo, "name": "Mongo DBA", "agent": "claude", "model": "opus"}])
    );
    assert_eq!(
        v["parts"],
        json!(["whole", "requirements", "design", "test-cases", "tasks"])
    );
    assert!(!v.to_string().contains("Secret persona"), "{v}");
    let frame = loop {
        let f = sse
            .next(Duration::from_secs(5))
            .await
            .expect("item-experts frame");
        if f.contains("\"item-experts\"") {
            break f;
        }
    };
    assert!(frame.contains(&id), "{frame}");

    let change = json!({"op": "change", "from": dba, "to": dba, "part": "whole"});
    ok(&post(&h, &id, "a2", &change).await);
    let replace = json!({"op": "change", "from": dba, "to": mongo, "part": "whole"});
    let v = ok(&post(&h, &id, "a3", &replace).await);
    assert_eq!(v["assigned"].as_array().map(Vec::len), Some(1), "{v}");
    assert_eq!(v["assigned"][0]["name"], "Mongo DBA");
    assert_eq!(v["assigned"][0]["model"], "opus");
    let v = ok(&post(&h, &id, "a4", &json!({"op": "unassign", "expert": mongo})).await);
    assert_eq!(v["assigned"], json!([]), "{v}");

    assert_eq!(
        history(&h, &id).await,
        [
            json!({"expert-assigned": {"expert": dba, "name": "PostgreSQL DBA", "part": "design"}}),
            json!({"expert-changed": {"from": dba, "fromName": "PostgreSQL DBA", "expert": dba,
                "name": "PostgreSQL DBA", "part": "whole"}}),
            json!({"expert-changed": {"from": dba, "fromName": "PostgreSQL DBA", "expert": mongo,
                "name": "Mongo DBA", "part": "whole"}}),
            json!({"expert-unassigned": {"expert": mongo, "name": "Mongo DBA"}}),
        ]
    );
}

/// R2.1, R2.2: a renamed expert shows its new name; a removed one keeps its row with the
/// stored name and state `removed-project`, and can still be unassigned.
#[tokio::test(flavor = "current_thread")]
async fn row_after_project_expert_is_removed() {
    let (d, session) = world("ie-removed").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    ok(&post(
        &h,
        &id,
        "a1",
        &json!({"op": "assign", "expert": dba, "part": "whole"}),
    )
    .await);
    let edit = json!({"kind": "edit-expert", "expert": dba, "name": "Postgres DBA"});
    ok(&idem(&h, "e2")
        .post_json(&format!("/api/project/commands?project={KEY}"), &edit)
        .await);
    assert_eq!(view(&h, &id).await["assigned"][0]["name"], "Postgres DBA");

    let rm = json!({"kind": "rm-expert", "expert": dba});
    ok(&idem(&h, "e3")
        .post_json(&format!("/api/project/commands?project={KEY}"), &rm)
        .await);
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"][0]["state"], "removed-project", "{v}");
    assert_eq!(v["assigned"][0]["model"], Value::Null, "{v}");
    assert_eq!(v["assigned"][0]["name"], "PostgreSQL DBA");
    assert_eq!(v["choices"], json!([]));
    let e = err(
        &post(
            &h,
            &id,
            "a2",
            &json!({"op": "change", "from": dba, "to": dba, "part": "design"}),
        )
        .await,
        409,
    );
    assert!(text_of(&e).contains("This expert was removed."), "{e}");
    let v = ok(&post(&h, &id, "a3", &json!({"op": "unassign", "expert": dba})).await);
    assert_eq!(v["assigned"], json!([]), "{v}");
}

/// D2: the same key and body twice answer the same and write one line; another body under the
/// key is refused.
#[tokio::test(flavor = "current_thread")]
async fn same_key_twice_writes_one_line() {
    let (d, session) = world("ie-idem").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let body = json!({"op": "assign", "expert": dba, "part": "design"});
    let first = ok(&post(&h, &id, "k1", &body).await);
    let again = ok(&post(&h, &id, "k1", &body).await);
    assert_eq!(first, again);
    assert_eq!(history(&h, &id).await.len(), 1);
    let other = json!({"op": "assign", "expert": dba, "part": "whole"});
    err(&post(&h, &id, "k1", &other).await, 409);
    assert_eq!(history(&h, &id).await.len(), 1);
}

/// R1.6, D11: an agent that is not the foreman is refused with 403 and the design text; the
/// foreman may assign.
#[tokio::test(flavor = "current_thread")]
async fn other_agent_refused() {
    let (d, session) = world("ie-who").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let body = json!({"op": "assign", "expert": dba, "part": "design"});
    let e = err(&post(&agent(&d, "a1"), &id, "a1", &body).await, 403);
    assert!(
        text_of(&e).contains("Only the human or the foreman can assign experts. Ask the foreman."),
        "{e}"
    );
    assert_eq!(view(&h, &id).await["assigned"], json!([]));
}

/// R1.8: a Done or Abandoned item refuses writes, keeps its rows and suggests nothing.
#[tokio::test(flavor = "current_thread")]
async fn closed_item_refused() {
    let (d, session) = world("ie-closed").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    add_expert(&h, "e2", "Cache expert", "Redis").await;
    let id = spec(&h, "i1", "Cache plan").await;
    ok(&post(
        &h,
        &id,
        "a1",
        &json!({"op": "assign", "expert": dba, "part": "design"}),
    )
    .await);
    assert_eq!(
        view(&h, &id).await["suggested"].as_array().map(Vec::len),
        Some(1)
    );
    ok(&cmd(&h, &id, "gone", &mv_reason("abandoned", "dropped")).await);
    let v = view(&h, &id).await;
    assert_eq!(v["suggested"], json!([]), "{v}");
    assert_eq!(v["assigned"][0]["expert"], json!(dba));
    let e = err(
        &post(&h, &id, "a2", &json!({"op": "unassign", "expert": dba})).await,
        409,
    );
    assert!(
        text_of(&e).contains("This item is closed. Its experts can't be changed."),
        "{e}"
    );
}

/// R4.1, R4.3, R4.5: a suggestion follows a title edit, names the word and where it is.
#[tokio::test(flavor = "current_thread")]
async fn suggestion_follows_title_edit() {
    let (d, session) = world("ie-suggest").await;
    let h = human(&d, &session);
    let mongo = add_expert(&h, "e1", "Mongo DBA", "MongoDB documents").await;
    let id = spec(&h, "i1", "Plan the work").await;
    assert_eq!(view(&h, &id).await["suggested"], json!([]));
    ok(&cmd(
        &h,
        &id,
        "t1",
        &json!({"kind": "edit-title", "title": "Move to MongoDB"}),
    )
    .await);
    let v = view(&h, &id).await;
    assert_eq!(
        v["suggested"],
        json!([{"expert": mongo, "name": "Mongo DBA", "agent": "claude",
            "reason": {"word": "MongoDB", "in": "title"}}]),
        "{v}"
    );
}

/// The refusal text of an error body, wherever the detail puts it.
fn text_of(e: &Value) -> String {
    e.to_string()
}
