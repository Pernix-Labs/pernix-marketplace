//! Project routes over the listeners (project-store D1 "Key on the wire", D8, D13): sanitized
//! charter HTML, the stored key on `?project=`, and the UI-only `event: project` frame.

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Reply};

const KEY: &str = "project-1";
/// Orca id of `KEY`; differs from its name.
const ID: &str = "project-id-1";
/// A second Orca project with no repo, its name holding `/` and `.`.
const SLASHED: &str = "team/p.1";

/// Daemon over `r1` in Orca project `KEY`, plus project `SLASHED`; returns once `KEY` is served.
async fn world(tag: &str) -> (Daemon, String) {
    let (d, session, _) = world_at(tag).await;
    (d, session)
}

/// [`world`] and the working tree of its repo.
async fn world_at(tag: &str) -> (Daemon, String, std::path::PathBuf) {
    let mut d = Daemon::new(tag);
    // Claim-less CLI callers are `Human` (outside any Orca terminal).
    d.procs = Some(support::outside_peer());
    let main = one_repo(&d, "alice", &["a1"]);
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
            return (d, session, main);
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

/// expert-projects R10.8: a new global expert is refused on the CLI listener, for the human, with
/// `no-new-global` (409) and nothing written. The web form adds it.
#[tokio::test(flavor = "current_thread")]
async fn expert_add_global_refused_off_the_web() {
    let (d, session) = world("expert-add-cli").await;
    let h = human(&d, &session);
    let add = json!({"kind": "add-expert", "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA.", "git": true});
    let e = err(
        &idem(&d.cli(), "c1")
            .post_json("/api/experts/commands", &add)
            .await,
        409,
    );
    assert_eq!(e["detail"]["expert-save"]["code"], "no-new-global", "{e}");
    let v = ok(&h.get("/api/experts?scope=global").await);
    assert_eq!(v, json!([]), "{v}");
    ok(&idem(&h, "c2")
        .post_json("/api/experts/commands", &add)
        .await);
    let v = ok(&h.get("/api/experts?scope=global").await);
    assert_eq!(v[0]["name"], "PostgreSQL DBA", "{v}");
}

/// `POST /api/experts/save` with `key`; the body as sent.
async fn save_as(c: &Client, key: &str, body: &Value) -> Reply {
    idem(c, key).post_json("/api/experts/save", body).await
}

/// expert-projects D5, D6: one table of saves over the listener. Each row is a save and its
/// answer: the code of each project, `did`, and the refusal code when refused.
#[tokio::test(flavor = "current_thread")]
async fn expert_save_table() {
    let (d, session) = world("expert-save").await;
    let h = human(&d, &session);
    let add = json!({"kind": "save", "expert": null, "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA.", "reason": null,
        "projects": [{"op": "add", "project": KEY, "git": true}]});
    let r = ok(&save_as(&h, "s1", &add).await);
    let x = r["expert"].clone();
    assert_eq!(
        (r["complete"].clone(), r["projects"][0]["code"].clone()),
        (json!(true), json!("done")),
        "{r}"
    );
    assert_eq!(
        (
            r["projects"][0]["did"].clone(),
            r["projects"][0]["git"].clone()
        ),
        (json!("added"), json!(true)),
        "{r}"
    );
    // The same key again: the same answer, nothing new.
    assert_eq!(ok(&save_as(&h, "s1", &add).await), r);

    // A git choice that the project has already: unchanged, no text about git.
    let git = json!({"kind": "save", "expert": x, "projects": [
        {"op": "git", "project": KEY, "git": true}]});
    let v = ok(&save_as(&h, "s2", &git).await);
    assert_eq!(
        (v["projects"][0]["did"].clone(), v["editSaved"].clone()),
        (json!("unchanged"), Value::Null),
        "{v}"
    );

    // An edit reaches every copy: the answer says the edit was saved.
    let edit = json!({"kind": "save", "expert": x,
        "instructions": "You are a senior DBA.", "projects": []});
    let v = ok(&save_as(&h, "s3", &edit).await);
    assert_eq!(
        (v["complete"].clone(), v["editSaved"].clone()),
        (json!(true), json!(true)),
        "{v}"
    );

    // A field the save does not know is refused.
    let bad = json!({"kind": "save", "expert": x, "projects": [], "bogus": 1});
    err(&save_as(&h, "s4", &bad).await, 400);

    // A second expert with the same name: refused, nothing written, the name in the detail.
    let same = json!({"kind": "save", "expert": null, "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "Other.", "reason": null,
        "projects": [{"op": "add", "project": KEY, "git": true}]});
    let e = err(&save_as(&h, "s5", &same).await, 409);
    assert_eq!(e["kind"], "expert-save", "{e}");
    assert_eq!(e["detail"]["expert-save"]["code"], "name-taken", "{e}");

    // A project with no repo: its add is not writable, refused before any write (503).
    let far = json!({"kind": "save", "expert": null, "name": "Other",
        "description": "Indexes", "instructions": "Other.", "reason": null,
        "projects": [{"op": "add", "project": SLASHED, "git": true}]});
    let e = err(&save_as(&h, "s6", &far).await, 503);
    assert_eq!(e["detail"]["expert-save"]["code"], "not-writable", "{e}");
    let all = ok(&h.get("/api/experts/all").await);
    assert_eq!(all["experts"].as_array().map(Vec::len), Some(1), "{all}");

    // Removal from the project: removed, the expert is gone from its last project.
    let rm = json!({"kind": "remove", "expert": x, "project": KEY, "reason": null});
    let v = ok(&save_as(&h, "s7", &rm).await);
    assert_eq!(
        (v["complete"].clone(), v["projects"][0]["did"].clone()),
        (json!(true), json!("removed")),
        "{v}"
    );
}

/// expert-projects D9, R14.3: `GET /api/experts/all` shows instructions to the human only.
#[tokio::test(flavor = "current_thread")]
async fn expert_all_instructions_for_human_only() {
    let (d, session) = world("expert-all").await;
    let h = human(&d, &session);
    let add = json!({"kind": "save", "expert": null, "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA.", "reason": null,
        "projects": [{"op": "add", "project": KEY, "git": true}]});
    ok(&save_as(&h, "a1", &add).await);
    let v = ok(&h.get("/api/experts/all").await);
    assert_eq!(v["experts"][0]["instructions"], "You are a DBA.", "{v}");
    assert_eq!(v["experts"][0]["instructionsHidden"], false, "{v}");
    let a = ok(&agent(&d, "a1").get("/api/experts/all").await);
    assert_eq!(
        (
            a["experts"][0]["instructions"].clone(),
            a["experts"][0]["instructionsHidden"].clone()
        ),
        (Value::Null, json!(true)),
        "{a}"
    );
    assert_eq!(a["experts"][0]["name"], "PostgreSQL DBA", "{a}");
}

/// Whether a file under `dir` (not `.git`) holds `text`.
fn repo_has(dir: &std::path::Path, text: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let p = e.path();
        if p.file_name().is_some_and(|n| n == ".git") {
            false
        } else if p.is_dir() {
            repo_has(&p, text)
        } else {
            std::fs::read_to_string(&p).is_ok_and(|t| t.contains(text))
        }
    })
}

/// M3 (review), D11: an edit through the old route of an expert with a local copy writes no
/// new text into a repo; the local copy has it.
#[tokio::test(flavor = "current_thread")]
async fn old_edit_of_local_copy_writes_no_text_to_repo() {
    let (d, session, main) = world_at("expert-m3").await;
    let h = human(&d, &session);
    // No git choice: the project gets a local copy only.
    let add = json!({"kind": "add-expert", "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "persona v1"});
    let x = ok(&idem(&h, "m1").post_json(&commands(KEY), &add).await)["id"].clone();
    let edit = json!({"kind": "edit-expert", "expert": x, "instructions": "persona v2"});
    ok(&idem(&h, "m2").post_json(&commands(KEY), &edit).await);
    assert!(!repo_has(&main, "persona v2"), "the edit reached a repo");
    let v = ok(&h.get("/api/experts/all").await);
    assert_eq!(v["experts"][0]["instructions"], "persona v2", "{v}");
}

/// expert-projects D11, R2.9 (task 13): the old route `POST /api/project/commands` answers an
/// expert refusal as `origin/main` did. Each body is what `origin/main` (aef9a6a56) answers for
/// the same request, taken from a scratch copy of that tree with the same world (task 13 notes).
#[tokio::test(flavor = "current_thread")]
async fn old_route_refusals_are_todays() {
    let (d, session) = world("old-refusals").await;
    let h = human(&d, &session);
    let add = |name: &str| {
        json!({"kind": "add-expert", "name": name, "description": "Indexes",
            "instructions": "You are a DBA."})
    };
    idem(&h, "d1")
        .post_json(&commands(KEY), &add("PostgreSQL DBA"))
        .await;
    // A name taken in the project: on add, and on an edit that renames.
    let r = idem(&h, "d2")
        .post_json(&commands(KEY), &add("PostgreSQL DBA"))
        .await;
    assert_eq!(r.status, 400, "{}", text(&r));
    assert_eq!(
        r.json(),
        json!({"kind": "bad-request", "detail": {"bad-request": {"field": "name",
            "reason": "Another expert already has this name."}},
            "message": "Another expert already has this name."}),
        "{}",
        text(&r)
    );
    let second = ok(&idem(&h, "d3")
        .post_json(&commands(KEY), &add("Cursor helper"))
        .await)["id"]
        .clone();
    let edit = json!({"kind": "edit-expert", "expert": second, "name": "PostgreSQL DBA"});
    let r = idem(&h, "d4").post_json(&commands(KEY), &edit).await;
    assert_eq!(r.status, 400, "{}", text(&r));
    assert_eq!(
        r.json(),
        json!({"kind": "bad-request", "detail": {"bad-request": {"field": "name",
            "reason": "Another expert already has this name."}},
            "message": "Another expert already has this name."}),
        "{}",
        text(&r)
    );
    // A project with no repo that can be written: today's repo error, 503.
    let r = idem(&h, "d5")
        .post_json(&commands(SLASHED), &add("Other"))
        .await;
    assert_eq!(r.status, 503, "{}", text(&r));
    assert_eq!(
        r.json(),
        json!({"kind": "unavailable", "detail": {"unavailable": {"reason": "project repo"}},
            "message": "unavailable"}),
        "{}",
        text(&r)
    );
    // An edit and a removal of an expert that is not there: not found, as today.
    let edit = json!({"kind": "edit-expert", "expert": "pe_0102030405", "instructions": "p2"});
    let r = idem(&h, "d6").post_json(&commands(KEY), &edit).await;
    assert_eq!(r.status, 404, "{}", text(&r));
    assert_eq!(
        r.json(),
        json!({"kind": "not-found", "detail": {"not-found": {"id": "expert"}},
            "message": "not found"}),
        "{}",
        text(&r)
    );
    let rm = json!({"kind": "rm-expert", "expert": "pe_0102030405"});
    let r = idem(&h, "d7").post_json(&commands(KEY), &rm).await;
    assert_eq!(r.status, 404, "{}", text(&r));
    assert_eq!(
        r.json(),
        json!({"kind": "not-found", "detail": {"not-found": {"id": "expert"}},
            "message": "not found"}),
        "{}",
        text(&r)
    );
    // An expert removed from this project is not there any more: not found, as today.
    let rm = json!({"kind": "rm-expert", "expert": second});
    ok(&idem(&h, "d8").post_json(&commands(KEY), &rm).await);
    let edit = json!({"kind": "edit-expert", "expert": second, "instructions": "p3"});
    let r = idem(&h, "d9").post_json(&commands(KEY), &edit).await;
    assert_eq!(r.status, 404, "{}", text(&r));
    assert_eq!(
        r.json(),
        json!({"kind": "not-found", "detail": {"not-found": {"id": "expert"}},
            "message": "not found"}),
        "{}",
        text(&r)
    );
    let rm = json!({"kind": "rm-expert", "expert": second});
    let r = idem(&h, "d10").post_json(&commands(KEY), &rm).await;
    assert_eq!(r.status, 404, "{}", text(&r));
    assert_eq!(
        r.json(),
        json!({"kind": "not-found", "detail": {"not-found": {"id": "expert"}},
            "message": "not found"}),
        "{}",
        text(&r)
    );
}

/// expert-projects D5, R12.8 (task 13): an agent that is no foreman is refused on the save
/// route with 403, and nothing is written.
#[tokio::test(flavor = "current_thread")]
async fn expert_save_refuses_agent_and_writes_nothing() {
    let (d, session) = world("save-agent").await;
    let h = human(&d, &session);
    let body = json!({"kind": "save", "expert": null, "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA.", "reason": null,
        "projects": [{"op": "add", "project": KEY, "git": true}]});
    let e = err(&save_as(&agent(&d, "a1"), "g1", &body).await, 403);
    assert_eq!(e["detail"]["rule"], "experts-who", "{e}");
    let v = ok(&h.get("/api/experts/all").await);
    assert_eq!(v["experts"], json!([]), "{v}");
}

/// Writes the names of an expert line file found under `root`, for the other-computer test.
fn experts_file(root: &std::path::Path) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        if p.file_name().is_some_and(|n| n == ".git") {
            continue;
        }
        if p.is_dir() {
            if let Some(f) = experts_file(&p) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == "experts.jsonl") {
            return Some(p);
        }
    }
    None
}

/// expert-projects D5 (task 13): a git choice for a copy that only another computer has is
/// `not-in-project`, and nothing is written, for git on and for git off.
#[tokio::test(flavor = "current_thread")]
async fn git_choice_for_another_computers_copy_is_not_in_project() {
    let (mut d, session, main) = world_at("save-other-git").await;
    let h = human(&d, &session);
    let add = json!({"kind": "save", "expert": null, "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA.", "reason": null,
        "projects": [{"op": "add", "project": KEY, "git": true}]});
    let x = ok(&save_as(&h, "o1", &add).await)["expert"].clone();
    // Another computer switches git off for the project: its line is in the repo.
    d.stop();
    let file = experts_file(&main).expect("experts.jsonl");
    let text_before = std::fs::read_to_string(&file).expect("experts.jsonl");
    let off = json!({"id": "pe_00000ff001", "k": "k-off", "at": "2100-01-01T00:00:01.000Z",
        "by": "human", "project": KEY, "op": "expert", "expert": x,
        "origin": json!({"place": "off", "machine": "mac-7f3a"}).to_string()});
    std::fs::write(&file, format!("{text_before}{off}\n")).expect("experts.jsonl");
    let dir = file.parent().expect("project dir");
    d.scratch.ok(dir, &["add", "-A", "."]);
    d.scratch.ok(
        dir,
        &[
            "-c",
            "user.name=Scratch",
            "-c",
            "user.email=scratch@example.invalid",
            "commit",
            "-q",
            "-m",
            "git off on another computer",
        ],
    );
    d.start();
    served(&d, &session).await;
    let h = human(&d, &session);
    let before = std::fs::read_to_string(&file).expect("experts.jsonl");
    for (k, git) in [("o2", true), ("o3", false)] {
        let body = json!({"kind": "save", "expert": x, "projects": [
            {"op": "git", "project": KEY, "git": git}]});
        let e = err(&save_as(&h, k, &body).await, 409);
        assert_eq!(e["detail"]["expert-save"]["code"], "not-in-project", "{e}");
    }
    assert_eq!(
        std::fs::read_to_string(&file).expect("experts.jsonl"),
        before
    );
}

/// Waits until `KEY` is served.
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

/// Second repo of [`world_two`]; project `BETA` has it.
const REPO2: &str = "r2";
/// Second project of [`world_two`]: its repo is [`REPO2`], its copies are local or in that repo.
const BETA: &str = "beta";

/// [`world`] with a second project `BETA` on its own git repo `REPO2`; returns once both are served.
async fn world_two(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    let bare2 = d.scratch.bare("remote2.git");
    let second = d.scratch.clone(&bare2, "second");
    d.scratch
        .ok(&second, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&second);
    orca_world(
        &d,
        &["a1"],
        &[
            RepoRow {
                id: REPO,
                path: &main,
                kind: "git",
            },
            RepoRow {
                id: REPO2,
                path: &second,
                kind: "git",
            },
        ],
    );
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    p["projects"][1]["displayName"] = json!(BETA);
    p["projects"][1]["sourceRepoIds"] = json!([REPO2]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    for _ in 0..100 {
        let a = h.get(&format!("/api/project?project={KEY}")).await.status;
        let b = h.get(&format!("/api/project?project={BETA}")).await.status;
        if a == 200 && b == 200 {
            return (d, session);
        }
        h.post_json("/api/orca/read-now", &json!({})).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("projects never served");
}

/// expert-projects D9, R14.7 (task 13): a save over two projects sends `event: project` for each
/// of them. One is in its repo, the other is a local copy only.
#[tokio::test(flavor = "current_thread")]
async fn save_sends_project_frame_for_each_project() {
    let (d, session) = world_two("save-frames").await;
    let h = human(&d, &session);
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    let body = json!({"kind": "save", "expert": null, "name": "PostgreSQL DBA",
        "description": "Indexes", "instructions": "You are a DBA.", "reason": null,
        "projects": [{"op": "add", "project": KEY, "git": true},
            {"op": "add", "project": BETA, "git": false}]});
    let r = ok(&save_as(&h, "fr1", &body).await);
    assert_eq!(r["complete"], true, "{r}");
    let mut seen = Vec::new();
    while seen.len() < 2 {
        let f = sse
            .next(Duration::from_secs(5))
            .await
            .expect("project frame");
        if f.contains("event: project") {
            let (_, data) = parse_frame(&f);
            seen.push(data["project"].as_str().expect("key").to_owned());
        }
    }
    seen.sort();
    assert_eq!(seen, vec![BETA.to_owned(), KEY.to_owned()]);
}

/// Makes the expert lines under `root` read-only with `on`.
#[cfg(unix)]
fn deny_experts(root: &std::path::Path, on: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let f = experts_file(root).expect("experts.jsonl");
    let set = |p: &std::path::Path, mode| {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).expect("chmod");
    };
    set(&f, if on { 0o400 } else { 0o644 });
    set(
        f.parent().expect("project dir"),
        if on { 0o500 } else { 0o755 },
    );
}

/// expert-projects R10.5, R10.6: a global expert goes into two projects, one denied. It stays
/// global until the same key finishes. Its id, its chat and its assignment stay. An item of a
/// project that was not chosen shows it as removed from this computer.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn global_expert_into_two_projects_finishes_with_the_same_key() {
    let (d, session) = world_two("global-into").await;
    let h = human(&d, &session);
    let second = d.scratch.root.join("second");
    let seed = json!({"kind": "save", "expert": null, "name": "Seed", "description": "Seed",
        "instructions": "Seed.", "projects": [{"op": "add", "project": BETA, "git": true}]});
    ok(&save_as(&h, "gs", &seed).await);
    let mut ids = Vec::new();
    for (k, name) in [("g1", "Mongo DBA"), ("g2", "Release helper")] {
        let add = json!({"kind": "add-expert", "name": name, "description": "Documents",
            "instructions": "persona v1"});
        let r = idem(&h, k).post_json("/api/experts/commands", &add).await;
        ids.push(ok(&r)["id"].clone());
    }
    let (x, other) = (&ids[0], &ids[1]);
    let mut item = new_item("spec", "Plan");
    item["project"] = json!(KEY);
    let id = ok(&idem(&h, "i1").post_json("/api/items", &item).await)["item"].clone();
    let id = id.as_str().expect("item id");
    let experts = format!("/api/items/{id}/experts");
    for (k, e) in [("a1", x), ("a2", other)] {
        let body = json!({"op": "assign", "expert": e, "part": "whole"});
        ok(&idem(&h, k).post_json(&experts, &body).await);
    }
    let chat = format!("/api/items/{id}/consultations");
    let turn = |n: u32, expert: Value, rev: Value| {
        json!({"line": "started", "id": "cs_3f9a12bc04", "turn": n,
            "at": 1_767_225_600_000u64 + u64::from(n) * 1000, "terminal": handle("07"),
            "q": "Which index?", "files": [], "expert": expert, "rev": rev})
    };
    let first = turn(1, json!("global"), x.clone());
    ok(&idem(&d.cli(), "c1").post_json(&chat, &first).await);
    let ended = json!({"line": "ended", "id": "cs_3f9a12bc04", "turn": 1,
        "at": 1_767_225_601_500u64,
        "outcome": {"answered": {"a": "Use a partial index.", "cut": false}},
        "ms": 700, "changedWhileWorking": null, "wholeWait": true});
    ok(&idem(&d.cli(), "c2").post_json(&chat, &ended).await);

    let global = async || {
        let v = ok(&h.get("/api/experts/all").await);
        let all = v["experts"].as_array().expect("experts").clone();
        let row = all.into_iter().find(|e| e["id"] == *x).expect("expert");
        (row["global"].clone(), row["instructions"].clone())
    };
    let into = json!({"kind": "save", "expert": x, "instructions": "persona v2", "projects": [
        {"op": "add", "project": KEY}, {"op": "add", "project": BETA, "git": true}]});
    deny_experts(&second, true);
    let r = save_as(&h, "s1", &into).await;
    deny_experts(&second, false);
    let r = ok(&r);
    assert_eq!(
        (
            r["complete"].clone(),
            r["projects"][0]["code"].clone(),
            r["projects"][1]["code"].clone()
        ),
        (json!(false), json!("done"), json!("failed")),
        "{r}"
    );
    assert_eq!(global().await, (json!(true), json!("persona v2")));

    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    let r = ok(&save_as(&h, "s1", &into).await);
    assert_eq!(
        (r["complete"].clone(), r["expert"].clone()),
        (json!(true), x.clone()),
        "{r}"
    );
    assert_eq!(global().await, (json!(false), json!("persona v2")));
    let (mut project, mut resync) = (false, false);
    while !(project && resync) {
        let f = sse.next(Duration::from_secs(5)).await.expect("frame");
        project |= f.contains("event: project") && f.contains(BETA);
        resync |= f.contains("event: resync");
    }

    // The other one goes only into a project this item is not in.
    let away = json!({"kind": "save", "expert": other, "projects": [
        {"op": "add", "project": BETA}]});
    assert_eq!(ok(&save_as(&h, "s2", &away).await)["complete"], true);
    let v = ok(&h.get(&experts).await);
    let rows = v["assigned"].as_array().expect("assigned");
    let state = |e: &Value| {
        let row = rows.iter().find(|r| r["expert"] == *e).expect("row");
        (row["state"].clone(), row["asked"]["count"].clone())
    };
    assert_eq!(state(x), (json!("here"), json!(1)), "{v}");
    assert_eq!(state(other), (json!("removed-computer"), json!(0)), "{v}");

    // The chat goes on, now with the project expert of the same id.
    let next = turn(2, json!({"project": x}), Value::Null);
    ok(&idem(&d.cli(), "c3").post_json(&chat, &next).await);
}
