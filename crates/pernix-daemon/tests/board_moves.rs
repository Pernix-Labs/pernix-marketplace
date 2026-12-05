//! Board moves (R6, R7.3, R8.1, DS13): every readable board entry carries the viewer's moves,
//! equal to the item read's; unreadable entries carry none; start moves carry `assignee`; an
//! agent viewer's read is sliced, so a command issued mid-read completes before it ends; the
//! item read carries `locks`.

mod support;

use std::time::{Duration, Instant};

use pernix_engine::model::text::{parse_agent_name, parse_handle, parse_model_name};
use pernix_engine::model::wire::BoardQuery;
use pernix_engine::model::{Actor, AgentActor};
use pernix_engine::roots::Root;
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Scratch};

const A: &str = "a1";
const B: &str = "b2";

/// Board entries as `c` sees them.
async fn entries(c: &Client) -> Vec<Value> {
    ok(&c.get("/api/board").await)["entries"]
        .as_array()
        .expect("entries")
        .clone()
}

/// Every readable entry's `moves` equals the item read's for the same viewer; unreadable none.
async fn same_moves(c: &Client, step: &str) {
    for e in entries(c).await {
        if e["error"].is_null() {
            let id = e["id"].as_str().expect("id");
            assert_eq!(e["moves"], item(c, id).await["moves"], "{step}: {id}");
        } else {
            assert!(e.get("moves").is_none(), "{step}: {e}");
        }
    }
}

async fn both(h: &Client, a: &Client, step: &str) {
    same_moves(h, step).await;
    same_moves(a, step).await;
}

async fn step(c: &Client, id: &str, key: &str, body: Value) -> Value {
    ok(&cmd(c, id, key, &body).await)
}

fn start(n: &str, k: &str) -> Value {
    json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": format!("ctx_00000000000{k}"), "task": format!("task_00000000000{k}"),
        "worktree": format!("/wt/{n}"), "actor": actor(n)}}})
}

/// Draft one-off with agent and model, moved to Planned.
async fn planned(h: &Client, key: &str, title: &str) -> String {
    let id = create(h, key, "one-off", title).await;
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    step(h, &id, &format!("{key}-am"), am).await;
    step(h, &id, &format!("{key}-pl"), mv("planned")).await;
    id
}

/// `needs` of the move to `to` in `moves`.
fn needs<'a>(moves: &'a Value, to: &str) -> &'a Value {
    let m = moves
        .as_array()
        .expect("moves")
        .iter()
        .find(|m| m["to"] == to)
        .expect("move");
    let v = &m["verdict"];
    v.get("allowed")
        .or_else(|| v.get("rejected"))
        .map_or(&Value::Null, |x| &x["needs"])
}

#[tokio::test(flavor = "current_thread")]
async fn board_moves_equal_item_moves_per_viewer() {
    let mut d = Daemon::new("board-moves");
    one_repo(&d, "alice", &[A, B]);
    let session = seed_session(&d);
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, A));

    // Create.
    let x = planned(&h, "cx", "Blocked one").await;
    let y = planned(&h, "cy", "Dependency").await;
    let s = create(&h, "cs", "spec", "Spec").await;
    both(&h, &a, "create").await;

    // Dependency, then its target Done (all stages skipped, cleanup recorded).
    let dep = json!({"kind": "add-dependency", "target": y, "until": "merge"});
    step(&h, &x, "dep", dep).await;
    both(&h, &a, "dep").await;
    let skips =
        json!({"kind": "set-skips", "skips": ["code-review", "qa", "pr"], "reason": "tiny"});
    step(&h, &y, "y-skip", skips).await;
    for c in [&h, &a] {
        let board = entries(c).await;
        let skips_of =
            |id: &str| board.iter().find(|e| e["id"] == id).expect("entry")["skips"].clone();
        assert_eq!(skips_of(&y), json!(["code-review", "qa", "pr"]));
        assert_eq!(skips_of(&x), json!([]));
    }
    step(&h, &y, "y-start", start(B, "b")).await;
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    step(&h, &y, "y-end", end).await;
    let fates = json!({"kind": "record-cleanup", "fates": ["removed"]});
    step(&h, &y, "y-clean", fates).await;
    let v = step(&h, &y, "y-done", mv("done")).await;
    assert_eq!(v["itemView"]["status"], "done");
    both(&h, &a, "dep target done").await;

    // Capacity fill: two agent-run items reach the cap of 2.
    for (k, n) in [("p1", "1"), ("p2", "2")] {
        let p = planned(&h, k, k).await;
        step(&h, &p, &format!("{k}-start"), start(A, n)).await;
    }
    both(&h, &a, "capacity full").await;
    let board = entries(&h).await;
    let ex = board.iter().find(|e| e["id"] == x).expect("x");
    assert_eq!(needs(&ex["moves"], "in-progress")["override"], true, "{ex}");

    // Doc approval on the Spec.
    let req = md(&h, &s, "requirements.md", "r\n").await;
    let hash = req["hash"].clone();
    let up = json!({"kind": "upload-doc", "doc": "requirements", "file": req});
    step(&h, &s, "s-up", up).await;
    step(
        &h,
        &s,
        "s-sub",
        json!({"kind": "submit-doc", "doc": "requirements"}),
    )
    .await;
    let approve = json!({"kind": "approve-doc", "doc": "requirements", "hash": hash, "via": "ui", "quote": null});
    step(&h, &s, "s-ok", approve).await;
    both(&h, &a, "doc approval").await;

    // T4/T5 carry `assignee` on the board for both viewers (R7.3); no other move does.
    for c in [&h, &a] {
        let board = entries(c).await;
        let ex = board.iter().find(|e| e["id"] == x).expect("x");
        assert_eq!(needs(&ex["moves"], "in-progress")["assignee"], true, "{ex}");
        assert!(
            needs(&ex["moves"], "draft").get("assignee").is_none(),
            "{ex}"
        );
    }

    // Item read carries `locks` (R8.1): started items lock agent and model; Done locks all 17;
    // an approved doc locks its auto-approve; a fresh draft locks nothing.
    let p = &entries(&h).await;
    let started = p.iter().find(|e| e["title"] == "p1").expect("p1");
    let locks = item(&h, started["id"].as_str().expect("id")).await["locks"].clone();
    assert!(locks.as_array().is_some_and(|l| !l.is_empty()), "{locks}");
    let locks = item(&h, &y).await["locks"].clone();
    assert_eq!(locks.as_array().map(Vec::len), Some(17), "{locks}");
    let locks = item(&h, &s).await["locks"].clone();
    assert_eq!(locks, json!([{"auto-approve": "requirements"}]));
    let fresh = create(&h, "cf", "one-off", "Fresh").await;
    assert_eq!(item(&h, &fresh).await["locks"], json!([]));
}

/// An unreadable entry carries no moves for either viewer; readable ones do (R6.3).
#[test]
fn unreadable_entry_has_no_moves() {
    let s = Scratch::new("board-unreadable");
    let (mut core, _clock, ids) = store_core(&s, 3, 0, |_| {});
    let bad = ids[1].to_string();
    let dir = find_dir(&s.root, &bad).expect("item dir");
    std::fs::write(dir.join("item.md"), "not an item\n").expect("corrupt");
    let roots: Vec<Root> = core
        .slots()
        .iter()
        .map(|sl| Root {
            orca_id: sl.orca_id.clone(),
            name: "".into(),
            path: sl.path.clone(),
            folder: sl.folder,
            remote: sl.remote.clone(),
        })
        .collect();
    core.set_roots(&roots);
    let q = BoardQuery::default();
    let mut human = Vec::new();
    core.board(&q, &Actor::Human, &mut human).expect("board");
    let mut read = core.board_begin(&q, &agent_actor());
    while core.board_load(&mut read, pernix_engine::watch::SLICE) {
        read.compute();
    }
    for body in [human, read.finish()] {
        let v: Value = serde_json::from_slice(&body).expect("json");
        let all = v["entries"].as_array().expect("entries");
        assert_eq!(all.len(), 3);
        for e in all {
            assert_eq!(e["error"].is_null(), e["id"] != bad.as_str(), "{e}");
            assert_eq!(e["moves"].is_array(), e["id"] != bad.as_str(), "{e}");
        }
    }
}

fn agent_actor() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(&handle(A)).expect("handle"),
        agent: parse_agent_name("claude").expect("agent"),
        model: Some(parse_model_name("opus-5").expect("model")),
        foreman: false,
    })
}

/// The agent board read takes the sliced path: a Human command issued while it runs completes
/// before it ends (DS13, RK2).
#[tokio::test(flavor = "current_thread")]
async fn command_mid_agent_board_read_completes_first() {
    let mut d = Daemon::new("board-slices");
    let (mut core, clock, ids) = store_core(&d.scratch, 300, 0, |_| {});
    core.commit_due(pernix_engine::Clock::now(&*clock), true);
    drop(core);
    orca_world(
        &d,
        &[A],
        &[RepoRow {
            id: REPO,
            path: &d.scratch.root.join("main"),
            kind: "git",
        }],
    );
    let session = seed_session(&d);
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, A));
    let id = ids[0].to_string();
    assert_eq!(entries(&a).await.len(), 300);

    let t0 = Instant::now();
    let read = tokio::spawn(async move {
        let b = ok(&a.get("/api/board").await);
        (Instant::now(), b)
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    let title = json!({"kind": "edit-title", "title": "Mid read"});
    ok(&cmd(&h, &id, "mid", &title).await);
    let cmd_done = Instant::now();
    let (read_done, b) = read.await.expect("read");
    eprintln!(
        "agent board read {:?}, command done at {:?}",
        read_done - t0,
        cmd_done - t0
    );
    assert!(cmd_done < read_done, "command waited for the whole read");
    let all = b["entries"].as_array().expect("entries");
    assert_eq!(all.len(), 300);
    assert!(all.iter().all(|e| e["moves"].is_array()));
}
