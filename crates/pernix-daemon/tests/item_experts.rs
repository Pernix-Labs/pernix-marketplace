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
    let (d, session, _) = world_at(tag).await;
    (d, session)
}

/// [`world`] plus the repo's main worktree, for lines written by hand.
async fn world_at(tag: &str) -> (Daemon, String, std::path::PathBuf) {
    let mut d = Daemon::new(tag);
    // Claim-less CLI callers are `Human` (outside any Orca terminal).
    d.procs = Some(support::outside_peer());
    let main = one_repo(&d, "alice", &["a1"]);
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    let session = seed_session(&d);
    d.start();
    served(&d, &session).await;
    (d, session, main)
}

/// Returns once `KEY` is served.
async fn served(d: &Daemon, session: &str) {
    let h = human(d, session);
    for _ in 0..100 {
        if h.get(&format!("/api/project?project={KEY}")).await.status == 200 {
            return;
        }
        h.post_json("/api/orca/read-now", &json!({})).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("project {KEY} never served");
}

/// A project expert; returns its id.
async fn add_expert(h: &Client, k: &str, name: &str, about: &str) -> String {
    let body = json!({"kind": "add-expert", "name": name, "description": about,
        "instructions": "Secret persona text.", "git": true});
    let r = idem(h, k)
        .post_json(&format!("/api/project/commands?project={KEY}"), &body)
        .await;
    ok(&r)["id"].as_str().expect("id").to_owned()
}

/// A project expert kept on this computer only (git off); returns its id.
async fn add_local_expert(h: &Client, k: &str, name: &str, about: &str) -> String {
    let body = json!({"kind": "add-expert", "name": name, "description": about,
        "instructions": "Secret persona text.", "git": false});
    let r = idem(h, k)
        .post_json(&format!("/api/project/commands?project={KEY}"), &body)
        .await;
    ok(&r)["id"].as_str().expect("id").to_owned()
}

/// Switches git of `expert` in `KEY` to `git`.
async fn switch_git(h: &Client, k: &str, expert: &str, git: bool) {
    let body = json!({"kind": "save", "expert": expert,
        "projects": [{"op": "git", "project": KEY, "git": git}]});
    ok(&idem(h, k).post_json("/api/experts/save", &body).await);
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
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"][0]["name"], "Postgres DBA");
    let model = v["assigned"][0]["model"].clone();
    assert!(model.is_string(), "{v}");

    let rm = json!({"kind": "rm-expert", "expert": dba});
    ok(&idem(&h, "e3")
        .post_json(&format!("/api/project/commands?project={KEY}"), &rm)
        .await);
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"][0]["state"], "removed-project", "{v}");
    // The line stored the model (F2).
    assert_eq!(v["assigned"][0]["model"], model, "{v}");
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

/// A global expert (global-experts D4); returns its id.
async fn add_global(h: &Client, k: &str, name: &str, about: &str) -> String {
    let body = json!({"kind": "add-expert", "name": name, "description": about,
        "instructions": "Secret persona text."});
    let r = idem(h, k).post_json("/api/experts/commands", &body).await;
    ok(&r)["id"].as_str().expect("id").to_owned()
}

/// Task 7 (D4, D5, TC9 steps 4, 5): a global expert's line stores this computer; it is a choice
/// and a normal row while it lives here, "removed-computer" after this computer removes it. A
/// line whose id no history here knows, never asked on the item, is "only-on" with the stored
/// computer, and Change keeps it.
#[tokio::test(flavor = "current_thread")]
async fn global_expert_rows_here_removed_and_only_on() {
    let (mut d, session, main) = world_at("ie-global").await;
    let h = human(&d, &session);
    let helper = add_global(&h, "g1", "Release helper", "Release notes").await;
    let id = spec(&h, "i1", "Plan").await;
    let v = view(&h, &id).await;
    assert_eq!(
        v["choices"],
        json!([{"expert": helper, "name": "Release helper", "agent": "claude", "model": "opus"}]),
        "{v}"
    );
    let v = ok(&post(
        &h,
        &id,
        "a1",
        &json!({"op": "assign", "expert": helper, "part": "whole"}),
    )
    .await);
    assert_eq!(v["assigned"][0]["state"], "here", "{v}");
    assert!(v["assigned"][0].get("computer").is_none(), "{v}");

    let rm = json!({"kind": "rm-expert", "expert": helper});
    ok(&idem(&h, "g2").post_json("/api/experts/commands", &rm).await);
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"][0]["state"], "removed-computer", "{v}");
    assert_eq!(v["assigned"][0]["name"], "Release helper");
    assert_eq!(v["choices"], json!([]));
    d.stop();

    // The line on disk names this computer; a second line takes an id no history here knows.
    let dir = find_dir(&main, &id).expect("item dir");
    let file = dir.join("experts.jsonl");
    let text = std::fs::read_to_string(&file).expect("experts.jsonl");
    let mut line: Value = serde_json::from_str(text.lines().next().expect("line")).expect("json");
    assert!(
        line["computer"].as_str().is_some_and(|c| !c.is_empty()),
        "{line}"
    );
    let far = format!("{}f", &helper[..helper.len() - 1]);
    let far = if far == helper {
        format!("{}e", &helper[..helper.len() - 1])
    } else {
        far
    };
    // Written on a computer whose clock is far ahead: a later write here still folds after it
    // (F11).
    line["at"] = json!(4_102_444_800_000u64);
    line["key"] = json!("a0-far");
    line["expert"] = json!(far);
    line["name"] = json!("Mongo DBA");
    line["computer"] = json!("mac-7f3a");
    std::fs::write(&file, format!("{text}{line}\n")).expect("write");
    // A worker asked it on its own computer after an edit there: the rev is unknown here, the
    // name and computer of the line still find the row (F12). An agent's ask names the agent
    // and no role (F1).
    let rev = format!("{}d", &far[..far.len() - 1]);
    let rev = if rev == far || rev == helper {
        format!("{}c", &far[..far.len() - 1])
    } else {
        rev
    };
    let worker = json!({"agent": {"handle": handle("07"), "agent": "claude", "model": null,
        "foreman": false}});
    let started = json!({"line": "started", "id": "cs_3f9a12bc04", "turn": 1,
        "at": 1_767_225_600_100u64, "by": worker, "expert": "global", "rev": rev,
        "name": "Mongo DBA", "agent": {"agent": "claude"}, "machine": "mac-7f3a",
        "terminal": handle("07"), "q": "Which index?", "files": []});
    std::fs::write(dir.join("consultations.jsonl"), format!("{started}\n")).expect("consults");
    d.scratch.ok(&dir, &["add", "-A", "."]);
    let who = [
        "-c",
        "user.name=Scratch",
        "-c",
        "user.email=scratch@example.invalid",
    ];
    d.scratch.ok(
        &dir,
        &[&who[..], &["commit", "-q", "-m", "far line"]].concat(),
    );
    d.start();
    served(&d, &session).await;
    let h = human(&d, &session);
    let v = view(&h, &id).await;
    let row = v["assigned"]
        .as_array()
        .expect("assigned")
        .iter()
        .find(|r| r["expert"] == json!(far))
        .cloned()
        .expect("far row");
    assert_eq!(row["state"], "only-on", "{v}");
    assert_eq!(row["computer"], "mac-7f3a", "{v}");
    assert_eq!(row["name"], "Mongo DBA");
    assert_eq!(
        row["asked"],
        json!({"count": 1, "lastBy": worker, "lastRole": null, "lastAt": 1_767_225_600_100u64}),
        "{v}"
    );
    let v = ok(&post(
        &h,
        &id,
        "a2",
        &json!({"op": "change", "from": far, "to": far, "part": "design"}),
    )
    .await);
    let row = v["assigned"]
        .as_array()
        .expect("assigned")
        .iter()
        .find(|r| r["expert"] == json!(far))
        .cloned()
        .expect("far row");
    assert_eq!(row["part"], "design", "{v}");
    assert_eq!(row["computer"], "mac-7f3a", "{v}");
    let v = ok(&post(&h, &id, "a3", &json!({"op": "unassign", "expert": far})).await);
    assert_eq!(v["assigned"].as_array().map(Vec::len), Some(1), "{v}");
}

/// The refusal text of an error body, wherever the detail puts it.
fn text_of(e: &Value) -> String {
    e.to_string()
}

/// Foreman ruling msg_fd33553624ce (F3, F5): a live project expert with the name of an assigned
/// global one stands in for it: one row, its id and "Ask it about", Change of the part alone
/// accepted. Unassign leaves no line behind that could bring the global row back.
#[tokio::test(flavor = "current_thread")]
async fn project_expert_stands_in_for_a_global_one() {
    let (d, session) = world("ie-stand-in").await;
    let h = human(&d, &session);
    let g = add_global(&h, "g1", "Mongo DBA", "Documents").await;
    let id = spec(&h, "i1", "Plan").await;
    let other = spec(&h, "i2", "Other plan").await;
    let assign = json!({"op": "assign", "expert": g, "part": "whole"});
    ok(&post(&h, &id, "a1", &assign).await);
    ok(&post(&h, &other, "b1", &assign).await);
    let p = add_expert(&h, "e1", "Mongo DBA", "Indexes on documents").await;
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"].as_array().map(Vec::len), Some(1), "{v}");
    assert_eq!(v["assigned"][0]["expert"], json!(p), "{v}");
    assert_eq!(v["assigned"][0]["state"], "here", "{v}");
    assert_eq!(
        v["assigned"][0]["description"], "Indexes on documents",
        "{v}"
    );
    let change = json!({"op": "change", "from": p, "to": p, "part": "design"});
    let v = ok(&post(&h, &id, "a2", &change).await);
    assert_eq!(v["assigned"][0]["part"], "design", "{v}");
    let un = json!({"op": "unassign", "expert": p});
    assert_eq!(
        ok(&post(&h, &other, "b2", &un).await)["assigned"],
        json!([])
    );
    // The same key again answers the same.
    assert_eq!(
        ok(&post(&h, &other, "b2", &un).await)["assigned"],
        json!([])
    );
    let rm = json!({"kind": "rm-expert", "expert": p});
    ok(&idem(&h, "e2")
        .post_json(&format!("/api/project/commands?project={KEY}"), &rm)
        .await);
    assert_eq!(view(&h, &other).await["assigned"], json!([]));
}

/// Uploads and submits `doc` of `id`; returns the submit's answer and the file hash.
async fn submit(h: &Client, id: &str, k: &str, doc: &str) -> (Value, Value) {
    let file = md(h, id, &format!("{doc}.md"), "text\n").await;
    let hash = file["hash"].clone();
    let up = json!({"kind": "upload-doc", "doc": doc, "file": file});
    ok(&cmd(h, id, &format!("{k}-u"), &up).await);
    let s = json!({"kind": "submit-doc", "doc": doc});
    (ok(&cmd(h, id, &format!("{k}-s"), &s).await), hash)
}

/// The History ops of an approval without a required expert's answer.
async fn approved_without(h: &Client, id: &str) -> Vec<Value> {
    item(h, id).await["history"]
        .as_array()
        .expect("history")
        .iter()
        .filter(|e| e["op"].get("doc-approved-without").is_some())
        .cloned()
        .collect()
}

/// required-consult R1.3, R3.1, R3.7, R4.2-R4.4: a required expert without an answer is named
/// in the submit's answer and the item view until the doc is approved; the approval writes one
/// record that History shows under the approval's key, and it stays after unassign. Another
/// agent can't set the mark.
#[tokio::test(flavor = "current_thread")]
async fn required_expert_missing_until_approved() {
    let (d, session) = world("ie-required").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let body = json!({"op": "assign", "expert": dba, "part": "requirements", "required": true});
    let e = err(&post(&agent(&d, "a1"), &id, "a0", &body).await, 403);
    assert!(text_of(&e).contains("Only the human or the foreman"), "{e}");
    assert_eq!(view(&h, &id).await["assigned"], json!([]));
    ok(&post(&h, &id, "a1", &body).await);

    let (applied, hash) = submit(&h, &id, "r", "requirements").await;
    let want = json!([{"doc": "requirements",
        "experts": [{"expert": dba, "name": "PostgreSQL DBA"}]}]);
    assert_eq!(applied["itemView"]["missingExperts"], want, "{applied}");
    assert_eq!(item(&h, &id).await["missingExperts"], want);

    let approve = json!({"kind": "approve-doc", "doc": "requirements", "hash": hash, "via": "ui", "quote": null});
    ok(&cmd(&h, &id, "r-a", &approve).await);
    // A retry under the same key writes no second record.
    ok(&cmd(&h, &id, "r-a", &approve).await);
    let v = item(&h, &id).await;
    assert!(v.get("missingExperts").is_none(), "{v}");
    let rec = approved_without(&h, &id).await;
    assert_eq!(rec.len(), 1, "{rec:?}");
    assert_eq!(
        rec[0]["op"],
        json!({"doc-approved-without": {"doc": "requirements",
            "experts": [{"expert": dba, "name": "PostgreSQL DBA"}]}})
    );
    assert_eq!(rec[0]["id"]["key"], "r-a", "{rec:?}");
    assert!(rec[0]["id"]["group"].as_u64() > Some(0), "{rec:?}");

    ok(&post(&h, &id, "a2", &json!({"op": "unassign", "expert": dba})).await);
    assert_eq!(approved_without(&h, &id).await, rec);
}

/// required-consult Q1, R3.8: an answered question to the expert, from any asker, settles it.
#[tokio::test(flavor = "current_thread")]
async fn answered_question_clears_missing() {
    let (d, session) = world("ie-answered").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let body = json!({"op": "assign", "expert": dba, "part": "whole", "required": true});
    ok(&post(&h, &id, "a1", &body).await);
    submit(&h, &id, "r", "requirements").await;
    assert!(item(&h, &id).await.get("missingExperts").is_some());

    let path = format!("/api/items/{id}/consultations");
    let started = json!({"line": "started", "id": "cs_3f9a12bc04", "turn": 1,
        "at": 1_767_225_600_100u64, "terminal": handle("07"), "q": "Which index?",
        "files": [], "expert": {"project": dba}});
    let r = idem(&d.cli(), "c-started").post_json(&path, &started).await;
    let cs = ok(&r)["id"].as_str().expect("session id").to_owned();
    let ended = json!({"line": "ended", "id": cs, "turn": 1, "at": 1_767_225_600_900u64,
        "outcome": {"answered": {"a": "Use a partial index.", "cut": false}},
        "ms": 700, "changedWhileWorking": null, "wholeWait": true});
    ok(&idem(&d.cli(), "c-ended").post_json(&path, &ended).await);
    let v = item(&h, &id).await;
    assert!(v.get("missingExperts").is_none(), "{v}");
    assert_eq!(view(&h, &id).await["assigned"][0]["answered"], true);
}

/// R1.2 with a stand-in: a project row and a later required global row meet; the view shows the
/// global row's mark, and a Change without `required` keeps that mark.
#[tokio::test(flavor = "current_thread")]
async fn change_keeps_the_mark_of_the_shown_row() {
    let (d, session) = world("ie-stand-in-mark").await;
    let h = human(&d, &session);
    let p = add_expert(&h, "e1", "Alpha", "Indexes").await;
    let g = add_global(&h, "g1", "Mongo DBA", "Documents").await;
    let id = spec(&h, "i1", "Plan").await;
    ok(&post(
        &h,
        &id,
        "a1",
        &json!({"op": "assign", "expert": p, "part": "whole"}),
    )
    .await);
    let assign = json!({"op": "assign", "expert": g, "part": "whole", "required": true});
    ok(&post(&h, &id, "a2", &assign).await);
    let edit = json!({"kind": "edit-expert", "expert": p, "name": "Mongo DBA"});
    ok(&idem(&h, "e2")
        .post_json(&format!("/api/project/commands?project={KEY}"), &edit)
        .await);
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"].as_array().map(Vec::len), Some(1), "{v}");
    assert_eq!(v["assigned"][0]["expert"], json!(p), "{v}");
    assert_eq!(v["assigned"][0]["required"], true, "{v}");
    let change = json!({"op": "change", "from": p, "to": p, "part": "design"});
    let v = ok(&post(&h, &id, "a3", &change).await);
    assert_eq!(v["assigned"][0]["part"], "design", "{v}");
    assert_eq!(v["assigned"][0]["required"], true, "{v}");
}

/// Commits what was written by hand under `dir`, as the existing item test does.
fn commit(d: &Daemon, dir: &std::path::Path, msg: &str) {
    let who = [
        "-c",
        "user.name=Scratch",
        "-c",
        "user.email=scratch@example.invalid",
    ];
    d.scratch.ok(dir, &["add", "-A", "."]);
    d.scratch
        .ok(dir, &[&who[..], &["commit", "-q", "-m", msg]].concat());
}

/// `<login>/project` under `root`: the project's folder of the shared repo.
fn project_dir(root: &std::path::Path, login: &str) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir(root).ok()? {
        let p = e.ok()?.path();
        if !p.is_dir() || p.file_name().is_some_and(|n| n == ".git") {
            continue;
        }
        if p.file_name().is_some_and(|n| n == "project")
            && p.parent()
                .and_then(|x| x.file_name())
                .is_some_and(|n| n == login)
        {
            return Some(p);
        }
        if let Some(f) = project_dir(&p, login) {
            return Some(f);
        }
    }
    None
}

/// expert-projects D8, R9.1, R9.3, R9.5, R9.7, R9.8: an expert in git and assigned here. Another
/// computer switches git off by a line in the shared repo, and its old chat is there too: the row
/// is `only-on` with that computer, the lookup of an ask names it, and the chat reads in full
/// with `from`. Git on again makes the row `here`, with no new assignment.
#[tokio::test(flavor = "current_thread")]
async fn git_off_elsewhere_then_on_again() {
    let (mut d, session, main) = world_at("ie-elsewhere").await;
    let h = human(&d, &session);
    let dba = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let assign = json!({"op": "assign", "expert": dba, "part": "whole"});
    let v = ok(&post(&h, &id, "a1", &assign).await);
    assert_eq!(v["assigned"][0]["state"], "here", "{v}");
    d.stop();

    let file = project_dir(&main, "alice")
        .expect("project dir")
        .join("experts.jsonl");
    let text = std::fs::read_to_string(&file).expect("experts.jsonl");
    let add: Value = serde_json::from_str(text.lines().next().expect("add line")).expect("json");
    assert_eq!(add["id"], json!(dba));
    let off = json!({"id": "pe_00000ff001", "k": "k-off", "at": "2100-01-01T00:00:01.000Z",
        "by": "human", "project": KEY, "op": "expert", "expert": dba,
        "origin": json!({"place": "off", "machine": "mac-7f3a"}).to_string()});
    std::fs::write(&file, format!("{text}{off}\n")).expect("experts.jsonl");
    // The other computer's chat with the expert, before it switched git off.
    let worker = json!({"agent": {"handle": handle("07"), "agent": "claude", "model": null,
        "foreman": false}});
    let started = json!({"line": "started", "id": "cs_3f9a12bc04", "turn": 1,
        "at": 1_767_225_600_100u64, "by": worker, "expert": {"project": dba},
        "name": "PostgreSQL DBA", "agent": {"agent": "claude"}, "machine": "mac-7f3a",
        "terminal": handle("07"), "q": "Which index?", "files": []});
    let answered = json!({"line": "ended", "id": "cs_3f9a12bc04", "turn": 1,
        "at": 1_767_225_600_200u64, "outcome": {"answered": {"a": "Use a btree.", "cut": false}},
        "ms": 100, "changedWhileWorking": null, "wholeWait": false});
    let dir = find_dir(&main, &id).expect("item dir");
    std::fs::write(
        dir.join("consultations.jsonl"),
        format!("{started}\n{answered}\n"),
    )
    .expect("consultations.jsonl");
    commit(&d, &dir, "consultations of the other computer");
    commit(
        &d,
        file.parent().expect("project dir"),
        "git off on another computer",
    );
    d.start();
    served(&d, &session).await;
    let h = human(&d, &session);

    let v = view(&h, &id).await;
    assert_eq!(v["assigned"][0]["state"], "only-on", "{v}");
    assert_eq!(v["assigned"][0]["computer"], "mac-7f3a", "{v}");
    let lookup = ok(&h.get(&format!("/api/experts?item={id}")).await);
    let row = lookup
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["name"] == "PostgreSQL DBA")
        .cloned()
        .expect("lookup row");
    assert_eq!(row["scope"], "elsewhere", "{lookup}");
    assert_eq!(row["machine"], "mac-7f3a", "{lookup}");
    assert_eq!(row["global"], false, "{lookup}");
    let chats = ok(&h.get(&format!("/api/items/{id}/consultations")).await);
    assert_eq!(chats[0]["from"], "mac-7f3a", "{chats}");
    assert_eq!(chats[0]["turns"][0]["q"], "Which index?", "{chats}");
    assert_eq!(chats[0]["turns"][0]["answer"], "Use a btree.", "{chats}");

    // Git on again on that computer: the same row is `here`, and no assignment is added.
    let mut on = add.clone();
    on["id"] = json!("pe_00000ff002");
    on["k"] = json!("k-on");
    on["at"] = json!("2100-01-01T00:00:02.000Z");
    on["expert"] = json!(dba);
    on["origin"] = json!(
        json!({"place": "on", "rev": dba, "at": "2100-01-01T00:00:02.000Z",
        "by": "human"})
        .to_string()
    );
    d.stop();
    let text = std::fs::read_to_string(&file).expect("experts.jsonl");
    std::fs::write(&file, format!("{text}{on}\n")).expect("experts.jsonl");
    commit(&d, file.parent().expect("project dir"), "git on again");
    d.start();
    served(&d, &session).await;
    let h = human(&d, &session);
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"].as_array().map(Vec::len), Some(1), "{v}");
    assert_eq!(v["assigned"][0]["state"], "here", "{v}");
    assert!(v["assigned"][0].get("computer").is_none(), "{v}");
    assert_eq!(history(&h, &id).await.len(), 1, "no new assignment");
}

/// The same repo seen from another computer: its own data dir, no copy of a local expert, and
/// its own machine name (`pernix.machine` of the clone).
async fn other_computer(tag: &str, main: &std::path::Path) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    d.scratch
        .ok(main, &["config", "--local", "pernix.machine", "mac-b2"]);
    orca_world(
        &d,
        &["a1"],
        &[RepoRow {
            id: REPO,
            path: main,
            kind: "git",
        }],
    );
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    let session = seed_session(&d);
    d.start();
    served(&d, &session).await;
    (d, session)
}

/// The text of every file under `dir`, one string.
fn all_text(dir: &std::path::Path) -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(dir).expect("dir") {
        let p = e.expect("entry").path();
        if p.is_dir() {
            out.push_str(&all_text(&p));
        } else if let Ok(t) = std::fs::read_to_string(&p) {
            out.push_str(&t);
        }
    }
    out
}

/// expert-projects R2.6, R9.1, R9.2 (task 20): an assignment of a local expert stores the computer
/// of this clone and no text of the expert. Seen from another computer that has no copy, the row is
/// `only-on` with that computer. An expert in git stores no computer.
#[tokio::test(flavor = "current_thread")]
async fn local_expert_assignment_names_its_computer() {
    let (mut d, session, main) = world_at("ie-local").await;
    let h = human(&d, &session);
    let local = add_local_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let in_git = add_expert(&h, "e2", "Mongo DBA", "Documents").await;
    let id = spec(&h, "i1", "Plan").await;
    let v = ok(&post(
        &h,
        &id,
        "a1",
        &json!({"op": "assign", "expert": local, "part": "whole"}),
    )
    .await);
    assert_eq!(v["assigned"][0]["state"], "here", "{v}");
    ok(&post(
        &h,
        &id,
        "a2",
        &json!({"op": "assign", "expert": in_git, "part": "whole"}),
    )
    .await);
    d.stop();

    let dir = find_dir(&main, &id).expect("item dir");
    let text = std::fs::read_to_string(dir.join("experts.jsonl")).expect("experts.jsonl");
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("json"))
        .collect();
    let computer = lines[0]["computer"].as_str().expect("computer").to_owned();
    assert!(lines[1].get("computer").is_none(), "{}", lines[1]);

    let (o, os) = other_computer("ie-local-other", &main).await;
    let oh = human(&o, &os);
    let v = view(&oh, &id).await;
    let row = v["assigned"]
        .as_array()
        .expect("assigned")
        .iter()
        .find(|r| r["expert"] == json!(local))
        .cloned()
        .expect("local row");
    assert_eq!(row["state"], "only-on", "{v}");
    assert_eq!(row["computer"], json!(computer), "{v}");
    assert_eq!(row["name"], "PostgreSQL DBA", "{v}");
    let stored = all_text(&dir);
    assert!(!stored.contains("Secret persona text."), "{stored}");
    assert!(!stored.contains("Schema design"), "{stored}");
    assert!(!stored.contains("Ask it about"), "{stored}");
}

/// expert-projects R2.6 (task 20): the computer follows the place of the expert when it is
/// assigned. Git off first, then assigned: the line names this computer. Assigned while local,
/// then git on: the line is kept and the row is `here` with no new assignment.
#[tokio::test(flavor = "current_thread")]
async fn computer_follows_the_place_at_assignment() {
    let (mut d, session, main) = world_at("ie-place").await;
    let h = human(&d, &session);
    let off_first = add_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    switch_git(&h, "g1", &off_first, false).await;
    let later_on = add_local_expert(&h, "e2", "Mongo DBA", "Documents").await;
    let id = spec(&h, "i1", "Plan").await;
    let assign = |e: &str| json!({"op": "assign", "expert": e, "part": "whole"});
    ok(&post(&h, &id, "a1", &assign(&off_first)).await);
    ok(&post(&h, &id, "a2", &assign(&later_on)).await);
    switch_git(&h, "g2", &later_on, true).await;
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"].as_array().map(Vec::len), Some(2), "{v}");
    let row = v["assigned"]
        .as_array()
        .expect("assigned")
        .iter()
        .find(|r| r["expert"] == json!(later_on))
        .cloned()
        .expect("row");
    assert_eq!(row["state"], "here", "{v}");
    assert!(row.get("computer").is_none(), "{v}");
    d.stop();

    let dir = find_dir(&main, &id).expect("item dir");
    let text = std::fs::read_to_string(dir.join("experts.jsonl")).expect("experts.jsonl");
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("json"))
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0]["computer"].as_str().is_some(), "{}", lines[0]);
    assert!(lines[1]["computer"].as_str().is_some(), "{}", lines[1]);
}

/// Moves global expert `g` into `KEY`, as `pernix expert edit --global --add-project` does. The
/// expert keeps its id (expert-projects D3).
async fn move_global(h: &Client, k: &str, g: &str, git: bool) {
    let body = json!({"kind": "save", "expert": g,
        "projects": [{"op": "add", "project": KEY, "git": git}]});
    ok(&idem(h, k).post_json("/api/experts/save", &body).await);
}

/// The lines of the item's `experts.jsonl`.
fn item_lines(main: &std::path::Path, id: &str) -> Vec<Value> {
    let dir = find_dir(main, id).expect("item dir");
    let text = std::fs::read_to_string(dir.join("experts.jsonl")).expect("experts.jsonl");
    text.lines()
        .map(|l| serde_json::from_str(l).expect("json"))
        .collect()
}

/// expert-projects R2.6, D8 (task 20, rework 1): a global expert moved into a project names this
/// computer only while it is local. In git it names none, and so does a moved one whose global
/// copy is gone.
#[tokio::test(flavor = "current_thread")]
async fn moved_global_expert_names_its_computer_by_place() {
    let (mut d, session, main) = world_at("ie-moved").await;
    let h = human(&d, &session);
    let in_git = add_global(&h, "g1", "Mongo DBA", "Documents").await;
    let local = add_global(&h, "g2", "PostgreSQL DBA", "Schema design").await;
    move_global(&h, "m1", &in_git, true).await;
    move_global(&h, "m2", &local, false).await;
    let id = spec(&h, "i1", "Plan").await;
    let assign = |e: &str| json!({"op": "assign", "expert": e, "part": "whole"});
    ok(&post(&h, &id, "a1", &assign(&in_git)).await);
    ok(&post(&h, &id, "a2", &assign(&local)).await);
    d.stop();

    let lines = item_lines(&main, &id);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].get("computer").is_none(), "{}", lines[0]);
    assert!(lines[1]["computer"].as_str().is_some(), "{}", lines[1]);
}

/// expert-projects R2.6, R9.2 (task 20, rework 1): a local expert names this computer. Git on
/// here keeps that line; git off on another computer makes the row `only-on` with that computer.
#[tokio::test(flavor = "current_thread")]
async fn local_expert_row_follows_its_place() {
    let (mut d, session, main) = world_at("ie-local-place").await;
    let h = human(&d, &session);
    let local = add_local_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let assign = json!({"op": "assign", "expert": local, "part": "whole"});
    ok(&post(&h, &id, "a1", &assign).await);
    switch_git(&h, "g1", &local, true).await;
    d.stop();
    assert!(item_lines(&main, &id)[0]["computer"].as_str().is_some());

    let file = project_dir(&main, "alice")
        .expect("project dir")
        .join("experts.jsonl");
    let text = std::fs::read_to_string(&file).expect("experts.jsonl");
    let off = json!({"id": "pe_00000ff003", "k": "k-off-local", "at": "2100-01-01T00:00:03.000Z",
        "by": "human", "project": KEY, "op": "expert", "expert": local,
        "origin": json!({"place": "off", "machine": "mac-7f3a"}).to_string()});
    std::fs::write(&file, format!("{text}{off}\n")).expect("experts.jsonl");
    commit(
        &d,
        file.parent().expect("project dir"),
        "git off on another computer",
    );
    d.start();
    served(&d, &session).await;
    let h = human(&d, &session);
    let v = view(&h, &id).await;
    assert_eq!(v["assigned"][0]["state"], "only-on", "{v}");
    assert_eq!(v["assigned"][0]["computer"], "mac-7f3a", "{v}");
}

/// expert-projects R9.1, R9.2 (task 20, rework 1): an approval with a missing local expert writes
/// one record, and no file of the item holds the expert's instructions or "Ask it about".
#[tokio::test(flavor = "current_thread")]
async fn local_expert_files_hold_no_instructions_after_approval() {
    let (mut d, session, main) = world_at("ie-local-approved").await;
    let h = human(&d, &session);
    let local = add_local_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let body = json!({"op": "assign", "expert": local, "part": "requirements", "required": true});
    ok(&post(&h, &id, "a1", &body).await);
    let (_, hash) = submit(&h, &id, "r", "requirements").await;
    let approve = json!({"kind": "approve-doc", "doc": "requirements", "hash": hash,
        "via": "ui", "quote": null});
    ok(&cmd(&h, &id, "r-a", &approve).await);
    assert_eq!(approved_without(&h, &id).await.len(), 1);
    d.stop();

    let dir = find_dir(&main, &id).expect("item dir");
    let text = all_text(&dir);
    assert!(text.contains("approved-without"), "{text}");
    assert!(!text.contains("Secret persona text."), "{text}");
    assert!(!text.contains("Ask it about"), "{text}");
}

/// expert-projects R2.6 (task 20, rework 1): with no valid Pernix name of this computer, an
/// assignment of a local expert still works, and its line names no computer.
#[tokio::test(flavor = "current_thread")]
async fn local_expert_without_a_machine_name_names_no_computer() {
    let (mut d, session, main) = world_at("ie-no-machine").await;
    d.stop();
    d.scratch
        .ok(&main, &["config", "--local", "pernix.machine", "bad name!"]);
    d.start();
    served(&d, &session).await;
    let h = human(&d, &session);
    let local = add_local_expert(&h, "e1", "PostgreSQL DBA", "Schema design").await;
    let id = spec(&h, "i1", "Plan").await;
    let v = ok(&post(
        &h,
        &id,
        "a1",
        &json!({"op": "assign", "expert": local, "part": "whole"}),
    )
    .await);
    assert_eq!(v["assigned"][0]["state"], "here", "{v}");
    d.stop();

    let lines = item_lines(&main, &id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].get("computer").is_none(), "{}", lines[0]);
}
