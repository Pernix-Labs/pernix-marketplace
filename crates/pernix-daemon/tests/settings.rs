//! `GET` / `PUT /api/settings/auto-merge` (auto-merge-default C5, R2.3, R2.4) and a default
//! change on a running daemon (R3.5, D10): unset items rederive, nothing is written to items,
//! UI streams get `resync`, CLI watch streams get nothing (NG5). The same for
//! `/api/settings/auto-approve` (auto-approve-default C5, R2.3, R2.4, R3.5).

mod support;

use std::sync::{Arc, Mutex};

use pernix_engine::model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key, parse_task_id,
};
use pernix_engine::model::wire::{CoordResult, DagOp, DagRecord, MaterializePlan};
use pernix_engine::model::{
    Actor, AgentActor, Channel, Command, CreateItem, DocKind, DocSet, GitSha, ItemId, ItemType,
    MediaType, Status, Via, parse_coord,
};
use pernix_engine::{Clock as _, Core};
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Reply};

const A: &str = "a1";
const FM: &str = "00";
const TASKS: &str =
    "# Tasks\n\n- [ ] 1 Only\n  - Agent: claude\n  - Verify: none\n  - Files: a.rs\n";

fn world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    (d, session)
}

async fn put(c: &Client, body: &Value) -> Reply {
    c.put_json("/api/settings/auto-merge", body).await
}

async fn get(c: &Client) -> Value {
    ok(&c.get("/api/settings/auto-merge").await)
}

/// R2.3, R2.4, D11: every actor reads; H sets from the UI and the CLI with the channel
/// stamped; an agent without a message id is refused `HumanOnly { action: SetAutoMerge }`; a body
/// other than `{"on": bool}` is `BadRequest("on")`; refusals change nothing.
#[tokio::test(flavor = "current_thread")]
async fn auto_merge_default_route_actors_and_body() {
    let (d, session) = world("amd-route");
    let (ui, cli, ag) = (human(&d, &session), d.cli(), agent(&d, A));
    for c in [&ui, &cli, &ag] {
        assert_eq!(get(c).await, json!({"on": false}));
    }
    let now = d.clock.now().0;
    let set = ok(&put(&ui, &json!({"on": true})).await);
    assert_eq!(
        set,
        json!({"on": true, "changedAt": now, "changedBy": "ui"})
    );
    let set = ok(&put(&cli, &json!({"on": false})).await);
    assert_eq!(set["changedBy"], "cli-human", "{set}");
    assert_eq!(get(&ag).await, set);

    let e = err(&put(&ag, &json!({"on": true})).await, 403);
    assert_eq!(e["kind"], "rule", "{e}");
    assert_eq!(
        e["detail"]["rule"]["human-only"]["action"], "set-auto-merge",
        "{e}"
    );
    for bad in [
        json!({"on": "yes"}),
        json!({}),
        json!({"on": true, "x": 1}),
        Value::Null,
        json!({"on": null}),
    ] {
        let e = err(&put(&ui, &bad).await, 400);
        assert_eq!(e["kind"], "bad-request", "{bad}: {e}");
        assert_eq!(e["detail"]["bad-request"]["field"], "on", "{bad}: {e}");
    }
    assert_eq!(get(&ui).await, set, "refusals changed nothing");
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn assignee() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(&handle(A)).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    })
}

fn foreman() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(&handle("f0")).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: true,
    })
}

fn run(c: &mut Core, id: ItemId, k: &str, kind: Value, actor: &Actor) {
    let ch = match actor {
        Actor::Human => Channel::Ui,
        Actor::System => Channel::System,
        Actor::Agent(_) => Channel::CliTerminal,
    };
    let cmd = Command {
        key: parse_idem_key(k).unwrap(),
        kind: serde_json::from_value(kind).unwrap(),
    };
    c.command(id, cmd, actor, ch, &mut render(), &mut Vec::new())
        .unwrap_or_else(|e| panic!("{k}: {e:?}"));
}

fn mv(to: &str, pr: Option<u32>) -> Value {
    json!({"kind": "move", "to": to, "reason": null, "quote": null, "supersededBy": null, "pr": pr})
}

/// A Spec item with own value `own` taken through real commands to PR #7: docs approved, DAG
/// complete, CI green, verdict approved, no merge grant.
fn pr_ready(c: &mut Core, k: &str, own: Option<bool>) -> ItemId {
    let new = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Spec,
        status: Status::Draft,
        title: k.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
        agent: None,
        model: None,
        effort: None,
        auto_approve: None,
        auto_merge: own,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
        needs_qa: None,
    };
    let key = |s: &str| format!("{k}-{s}");
    let id = c
        .create(
            new,
            parse_idem_key(&key("c")).unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut Vec::new(),
        )
        .unwrap();
    let h = Actor::Human;
    let steps = [
        json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        mv("planned", None),
        json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
            "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
            "actor": actor(A)}}}),
    ];
    for (n, s) in steps.into_iter().enumerate() {
        run(c, id, &key(&format!("s{n}")), s, &h);
    }
    for (n, (doc, text)) in [
        (DocKind::Requirements, "# R\n"),
        (DocKind::Design, "# D\n"),
        (DocKind::Tasks, TASKS),
    ]
    .into_iter()
    .enumerate()
    {
        let s = c.stage(id, text.as_bytes(), &MediaType::Markdown).unwrap();
        let file = json!({"name": "doc.md", "media": MediaType::Markdown, "size": s.size,
            "hash": s.hash, "lines": s.lines});
        let doc = serde_json::to_value(doc).unwrap();
        run(
            c,
            id,
            &key(&format!("u{n}")),
            json!({"kind": "upload-doc", "doc": doc, "file": file}),
            &h,
        );
        run(
            c,
            id,
            &key(&format!("b{n}")),
            json!({"kind": "submit-doc", "doc": doc}),
            &h,
        );
        let approve = json!({"kind": "approve-doc", "doc": doc, "hash": s.hash,
            "via": Via::Ui, "quote": null});
        run(c, id, &key(&format!("a{n}")), approve, &h);
    }
    run(c, id, &key("ip"), mv("in-progress", None), &h);
    let ag = assignee();
    let mut out = Vec::new();
    let op = DagOp::Materialize { dry_run: false };
    c.dag_check(
        id,
        parse_idem_key(&key("mc")).unwrap(),
        op,
        &ag,
        &mut render(),
        &mut out,
    )
    .unwrap();
    let v: Value = serde_json::from_slice(&out).unwrap();
    let plan: MaterializePlan = serde_json::from_value(v["plan"].clone()).unwrap();
    let rec = DagRecord::Materialize {
        results: plan
            .coords
            .iter()
            .map(|pc| CoordResult {
                coord: pc.coord,
                action: pernix_engine::model::wire::CoordAction::Create,
                task: Some(parse_task_id("task_000000000001").unwrap()),
                deps: Box::new([]),
                blocked: None,
            })
            .collect(),
        orphans: Vec::new(),
        failed: None,
        interrupted: false,
    };
    let lease = plan.lease.unwrap();
    let rk = parse_idem_key(&key("mr")).unwrap();
    c.dag_record(id, rk, &lease, rec, &ag, &mut render(), &mut Vec::new())
        .unwrap();
    let head = GitSha::parse(&"01".repeat(20)).unwrap();
    let op = DagOp::ImplDone {
        coord: parse_coord("1").unwrap(),
        sha: head,
        note: None,
    };
    c.dag_check(
        id,
        parse_idem_key(&key("ic")).unwrap(),
        op,
        &ag,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap();
    run(
        c,
        id,
        &key("br"),
        json!({"kind": "record-branch", "branch": "feat/x"}),
        &ag,
    );
    run(
        c,
        id,
        &key("pu"),
        json!({"kind": "record-push", "sha": head}),
        &ag,
    );
    run(c, id, &key("pr"), mv("pr", Some(7)), &ag);
    let ci = json!({"kind": "record-ci", "head": head, "ci": "green"});
    run(c, id, &key("ci"), ci, &Actor::System);
    let verdict = json!({"kind": "record-verdict", "verdict": "approved"});
    run(c, id, &key("vd"), verdict, &foreman());
    id
}

fn merge_flag(v: &Value) -> bool {
    v["flags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["reason"] == "merge-permission")
}

fn files(d: &Daemon, id: ItemId) -> Vec<(String, Vec<u8>)> {
    let dir = find_dir(&d.scratch.root, &id.to_string()).expect("item dir");
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            let b = std::fs::read(&p).unwrap_or_default();
            (p.file_name().unwrap().to_string_lossy().into_owned(), b)
        })
        .collect();
    v.sort();
    v
}

/// `GET /api/events?board=set&drain=1` as terminal `A`, acked: the item event frames.
async fn watch_drain(d: &Daemon) -> Vec<Value> {
    let r = agent(d, A).get("/api/events?board=set&drain=1").await;
    assert_eq!(r.status, 200, "{}", text(&r));
    let body = String::from_utf8(r.body.to_vec()).unwrap();
    let frames: Vec<(String, Value)> = body
        .split("\n\n")
        .filter(|f| !f.trim().is_empty() && !f.starts_with(':'))
        .map(parse_frame)
        .collect();
    let watch = frames
        .iter()
        .find(|f| f.0 == "hello")
        .map(|f| f.1["watch"].clone())
        .expect("hello");
    let events: Vec<Value> = frames
        .into_iter()
        .filter(|f| f.1.get("id").is_some_and(|i| i.get("item").is_some()))
        .map(|f| f.1)
        .collect();
    let ids: Vec<&Value> = events.iter().map(|e| &e["id"]).collect();
    let r = agent(d, A)
        .post_json(
            "/api/watch/acks",
            &json!({"watch": watch, "events": ids, "caughtUp": true}),
        )
        .await;
    assert_eq!(r.status, 204, "{}", text(&r));
    events
}

/// R3.5, D10, NG5: a default change flips `autoMerge` and the MergePermission flag of unset
/// items only, writes no item file, sends `resync` on UI streams and no CLI watch line.
#[tokio::test(flavor = "current_thread")]
async fn default_change_rederives_and_resyncs_ui_only() {
    let (d, session) = world("amd-live");
    let h = human(&d, &session);
    let core: Arc<Mutex<Core>> = d.running.as_ref().unwrap().core().unwrap();
    let (unset, off) = {
        let mut c = core.lock().unwrap();
        (
            pr_ready(&mut c, "u", None),
            pr_ready(&mut c, "o", Some(false)),
        )
    };
    for id in [unset, off] {
        let v = item(&h, &id.to_string()).await;
        assert_eq!(v["status"], "pr");
        assert_eq!(v["autoMerge"], false);
        assert!(merge_flag(&v), "{}", v["flags"]);
    }
    watch_drain(&d).await;
    let before = (files(&d, unset), files(&d, off));
    let mut ui = Sse::open(&d, &session, None).await;
    assert_eq!(ui.event(SHORT).await.expect("resync").0, "resync");
    assert!(ui.drain(SHORT).await.is_empty());
    // G3: the cursor of a UI stream that is disconnected across the flip.
    let cursor = {
        let c = core.lock().unwrap();
        let log = c.log();
        let last = match log.since(log.boot(), 0) {
            pernix_engine::events::Since::Replay(it) => it.last().map(|e| e.pos),
            pernix_engine::events::Since::Resync => None,
        };
        format!(
            "{:016x}-{}",
            log.boot(),
            last.expect("events before the flip")
        )
    };

    ok(&put(&h, &json!({"on": true})).await);
    let v = item(&h, &unset.to_string()).await;
    assert_eq!(v["autoMerge"], true);
    assert!(!merge_flag(&v), "{}", v["flags"]);
    let v = item(&h, &off.to_string()).await;
    assert_eq!(v["autoMerge"], false);
    assert!(merge_flag(&v), "own Off keeps the flag: {}", v["flags"]);
    assert_eq!((files(&d, unset), files(&d, off)), before, "no item write");
    let frames = ui.drain(SHORT).await;
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0].0, "resync");
    assert_eq!(watch_drain(&d).await, Vec::<Value>::new(), "no watch line");
    let mut back = Sse::open(&d, &session, Some(&cursor)).await;
    let frames = back.drain(SHORT).await;
    assert_eq!(frames.len(), 1, "reconnect across the flip: {frames:?}");
    assert_eq!(frames[0].0, "resync");
    assert_eq!(
        watch_drain(&d).await,
        Vec::<Value>::new(),
        "still no watch line"
    );

    ok(&put(&h, &json!({"on": false})).await);
    assert!(merge_flag(&item(&h, &unset.to_string()).await));
}

async fn put_approve(c: &Client, body: &Value) -> Reply {
    c.put_json("/api/settings/auto-approve", body).await
}

async fn get_approve(c: &Client) -> Value {
    ok(&c.get("/api/settings/auto-approve").await)
}

/// auto-approve-default R2.3, R2.4, D11: every actor reads (initial On); H sets from the UI
/// and the CLI with the channel stamped; an agent without a message id is refused
/// `HumanOnly { action: SetAutoApprove }`; a body other than `{"on": bool}` is `BadRequest("on")`.
#[tokio::test(flavor = "current_thread")]
async fn auto_approve_default_route_actors_and_body() {
    let (d, session) = world("aad-route");
    let (ui, cli, ag) = (human(&d, &session), d.cli(), agent(&d, A));
    for c in [&ui, &cli, &ag] {
        assert_eq!(get_approve(c).await, json!({"on": true}));
    }
    let now = d.clock.now().0;
    let set = ok(&put_approve(&ui, &json!({"on": false})).await);
    assert_eq!(
        set,
        json!({"on": false, "changedAt": now, "changedBy": "ui"})
    );
    let set = ok(&put_approve(&cli, &json!({"on": true})).await);
    assert_eq!(set["changedBy"], "cli-human", "{set}");
    assert_eq!(get_approve(&ag).await, set);

    let e = err(&put_approve(&ag, &json!({"on": false})).await, 403);
    assert_eq!(e["kind"], "rule", "{e}");
    assert_eq!(
        e["detail"]["rule"]["human-only"]["action"], "set-auto-approve",
        "{e}"
    );
    for bad in [
        json!({"on": "yes"}),
        json!({}),
        json!({"on": true, "x": 1}),
        Value::Null,
        json!({"on": null}),
    ] {
        let e = err(&put_approve(&ui, &bad).await, 400);
        assert_eq!(e["kind"], "bad-request", "{bad}: {e}");
        assert_eq!(e["detail"]["bad-request"]["field"], "on", "{bad}: {e}");
    }
    assert_eq!(get_approve(&ui).await, set, "refusals changed nothing");
    assert_eq!(get(&ui).await, json!({"on": false}), "Auto Merge untouched");
}

/// A Spec item with own Auto Approve `own` and its requirements pending review.
fn doc_pending(c: &mut Core, k: &str, own: Option<DocSet>) -> ItemId {
    let new = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Spec,
        status: Status::Draft,
        title: k.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
        agent: None,
        model: None,
        effort: None,
        auto_approve: own,
        auto_merge: None,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
        needs_qa: None,
    };
    let key = |s: &str| format!("{k}-{s}");
    let id = c
        .create(
            new,
            parse_idem_key(&key("c")).unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut Vec::new(),
        )
        .unwrap();
    let s = c.stage(id, b"# R\n", &MediaType::Markdown).unwrap();
    let file = json!({"name": "doc.md", "media": MediaType::Markdown, "size": s.size,
        "hash": s.hash, "lines": s.lines});
    let h = Actor::Human;
    let up = json!({"kind": "upload-doc", "doc": "requirements", "file": file});
    run(c, id, &key("u"), up, &h);
    let submit = json!({"kind": "submit-doc", "doc": "requirements"});
    run(c, id, &key("b"), submit, &h);
    id
}

/// Kind of the doc-approval flag (`waiting-foreman` | `waiting-human`).
fn doc_flag(v: &Value) -> Value {
    v["flags"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["reason"].get("doc-approval").is_some())
        .map(|f| f["kind"].clone())
        .unwrap_or(Value::Null)
}

/// auto-approve-default R3.5, D10, NG5: a default change flips `autoApprove` and the doc
/// flag of unset items only, writes no item file, sends `resync` on UI streams and no CLI
/// watch line.
#[tokio::test(flavor = "current_thread")]
async fn approve_default_change_swaps_flags_and_resyncs_ui_only() {
    let (d, session) = world("aad-live");
    let h = human(&d, &session);
    let core: Arc<Mutex<Core>> = d.running.as_ref().unwrap().core().unwrap();
    let (unset, own) = {
        let mut c = core.lock().unwrap();
        (
            doc_pending(&mut c, "u", None),
            doc_pending(&mut c, "o", Some(DocSet::NONE.with(DocKind::Requirements))),
        )
    };
    let all = json!(["requirements", "design", "test-cases", "tasks"]);
    for (id, want) in [(unset, &all), (own, &json!(["requirements"]))] {
        let v = item(&h, &id.to_string()).await;
        assert_eq!(v["autoApprove"], *want);
        assert_eq!(doc_flag(&v), "waiting-foreman", "{}", v["flags"]);
    }
    watch_drain(&d).await;
    let before = (files(&d, unset), files(&d, own));
    let mut ui = Sse::open(&d, &session, None).await;
    assert_eq!(ui.event(SHORT).await.expect("resync").0, "resync");
    assert!(ui.drain(SHORT).await.is_empty());

    ok(&put_approve(&h, &json!({"on": false})).await);
    let v = item(&h, &unset.to_string()).await;
    assert_eq!(v["autoApprove"], json!([]));
    assert_eq!(
        v["autoApproveSetting"],
        json!({"own": null, "default": false})
    );
    assert_eq!(doc_flag(&v), "waiting-human", "{}", v["flags"]);
    let v = item(&h, &own.to_string()).await;
    assert_eq!(v["autoApprove"], json!(["requirements"]));
    assert_eq!(
        doc_flag(&v),
        "waiting-foreman",
        "own set keeps it: {}",
        v["flags"]
    );
    assert_eq!((files(&d, unset), files(&d, own)), before, "no item write");
    let frames = ui.drain(SHORT).await;
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0].0, "resync");
    assert_eq!(watch_drain(&d).await, Vec::<Value>::new(), "no watch line");

    ok(&put_approve(&h, &json!({"on": true})).await);
    let v = item(&h, &unset.to_string()).await;
    assert_eq!(v["autoApprove"], all);
    assert_eq!(doc_flag(&v), "waiting-foreman");
    assert_eq!(ui.drain(SHORT).await.len(), 1, "one resync per change");
    assert_eq!(
        watch_drain(&d).await,
        Vec::<Value>::new(),
        "still no watch line"
    );
}

async fn put_cards(c: &Client, body: &Value) -> Reply {
    c.put_json("/api/settings/cards-per-column", body).await
}

async fn get_cards(c: &Client) -> Value {
    ok(&c.get("/api/settings/cards-per-column").await)
}

/// Cards per column (cards-per-column C3, R2.2, R2.3): every actor reads; H sets from the UI and
/// the CLI; an assignee and the foreman without a message id are refused `HumanOnly`; a body
/// other than `{"cardsPerColumn": n}` with n in 1..=99 is `BadRequest("cardsPerColumn")`;
/// refusals change nothing.
#[tokio::test(flavor = "current_thread")]
async fn cards_per_column_route_actors_and_body() {
    let (d, session) = world("cpc-route");
    let (ui, cli, ag) = (human(&d, &session), d.cli(), agent(&d, A));
    for c in [&ui, &cli, &ag] {
        assert_eq!(get_cards(c).await, json!({"cardsPerColumn": 7}));
    }
    let set = ok(&put_cards(&ui, &json!({"cardsPerColumn": 30})).await);
    assert_eq!(set, json!({"cardsPerColumn": 30}));
    assert_eq!(get_cards(&cli).await, set);
    ok(&cli
        .put_json(
            "/api/settings/cards-per-column",
            &json!({"cardsPerColumn": 6}),
        )
        .await);
    assert_eq!(get_cards(&ag).await, json!({"cardsPerColumn": 6}));

    let e = err(&put_cards(&ag, &json!({"cardsPerColumn": 9})).await, 403);
    assert_eq!(e["kind"], "rule", "{e}");
    assert_eq!(
        e["detail"]["rule"]["human-only"]["action"], "set-cards-per-column",
        "{e}"
    );
    for bad in [
        json!({"cardsPerColumn": 0}),
        json!({"cardsPerColumn": 100}),
        json!({"cardsPerColumn": 7.5}),
        json!({"cardsPerColumn": "7"}),
        json!({}),
        json!({"cardsPerColumn": 7, "x": 1}),
        Value::Null,
    ] {
        let e = err(&put_cards(&ui, &bad).await, 400);
        assert_eq!(e["kind"], "bad-request", "{bad}: {e}");
        assert_eq!(
            e["detail"]["bad-request"]["field"], "cardsPerColumn",
            "{bad}: {e}"
        );
    }
    assert_eq!(
        get_cards(&ui).await,
        json!({"cardsPerColumn": 6}),
        "refusals changed nothing"
    );
}

/// Frames up to and including the next item event on a live stream: the end marker of a check.
async fn until_item(s: &mut Sse) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    loop {
        let (name, data) = s.event(LONG).await.expect("an item event");
        let item = data.get("id").is_some_and(|i| i.get("item").is_some());
        out.push((name, data));
        if item {
            return out;
        }
    }
}

/// Cards per column (cards-per-column C4, R3.1): a change reaches every open board without a
/// reload. Each UI stream gets one `resync`, so the board reads again and carries the new value;
/// CLI watch streams get nothing (no item changed). Each check ends at a later item event on the
/// same stream, so no silent period decides it.
#[tokio::test(flavor = "current_thread")]
async fn cards_per_column_change_resyncs_every_ui_stream() {
    let (d, session) = world("cpc-live");
    let h = human(&d, &session);
    let mut first = Sse::open(&d, &session, None).await;
    assert_eq!(first.event(LONG).await.expect("resync").0, "resync");
    let mut second = Sse::open(&d, &session, None).await;
    assert_eq!(second.event(LONG).await.expect("resync").0, "resync");
    create(&h, "cpc-before", "spec", "Before").await;
    for s in [&mut first, &mut second] {
        let frames = until_item(s).await;
        assert_eq!(frames.len(), 1, "{frames:?}");
    }
    assert_eq!(get_cards(&h).await, json!({"cardsPerColumn": 7}));
    watch_drain(&d).await;

    ok(&put_cards(&h, &json!({"cardsPerColumn": 6})).await);
    assert_eq!(watch_drain(&d).await, Vec::<Value>::new(), "no watch line");
    create(&h, "cpc-after", "spec", "After").await;
    for s in [&mut first, &mut second] {
        let frames = until_item(s).await;
        assert_eq!(frames.len(), 2, "{frames:?}");
        assert_eq!(frames[0].0, "resync");
    }
    let board = ok(&h.get("/api/board").await);
    assert_eq!(board["cardsPerColumn"], 6, "{board}");
}

/// Foreman `00` (root run coordinator) and plain agent `a1`, as `world` of `limit.rs`.
fn foreman_world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[FM, A]);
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

async fn submit(ui: &Client, kind: &str, key: &str) -> String {
    let body = json!({ "kind": kind, "text": "Change it.", "images": [] });
    let m = ok(&idem(ui, key).post_json("/api/messages", &body).await);
    m["id"].as_str().expect("message id").to_owned()
}

/// foreman-messages C10, R7.5 to R7.8: the foreman sets each of the three settings with the id
/// of an unfinished settings message. Refused with no id, an unknown id, a finished one, a
/// `new-item` one, or by another agent: the value stays. With the open id: 200 and `GET` reads it.
#[tokio::test(flavor = "current_thread")]
async fn settings_by_foreman_message_checks_the_id() {
    const FOREIGN: &str = "ms_0123456789";
    let (d, session) = foreman_world("settings-msg");
    let (ui, fm, ag) = (human(&d, &session), agent(&d, FM), agent(&d, A));
    let open = submit(&ui, "settings", "s-open").await;
    let new = submit(&ui, "new-item", "s-new").await;
    let done = submit(&ui, "settings", "s-done").await;
    let finish = json!({ "text": "Done.", "items": [] });
    ok(&idem(&fm, "f-done")
        .post_json(&format!("/api/messages/{done}/finish"), &finish)
        .await);

    for (route, field, new_value) in [
        ("/api/settings/auto-merge", "on", json!(true)),
        ("/api/settings/auto-approve", "on", json!(false)),
        ("/api/settings/cards-per-column", "cardsPerColumn", json!(9)),
    ] {
        let before = ok(&ui.get(route).await)[field].clone();
        let with = |m: Option<&str>| {
            let mut b = json!({ field: new_value });
            if let Some(m) = m {
                b["message"] = json!(m);
            }
            b
        };
        let refused = [
            (&fm, with(None), 403),
            (&fm, with(Some(FOREIGN)), 404),
            (&fm, with(Some(&done)), 409),
            (&fm, with(Some(&new)), 403),
            (&ag, with(Some(&open)), 403),
        ];
        for (c, b, status) in refused {
            err(&c.put_json(route, &b).await, status);
            assert_eq!(ok(&ui.get(route).await)[field], before, "{route} {b}");
        }
        ok(&fm.put_json(route, &with(Some(&open))).await);
        assert_eq!(ok(&ui.get(route).await)[field], new_value, "{route}");
    }
}
