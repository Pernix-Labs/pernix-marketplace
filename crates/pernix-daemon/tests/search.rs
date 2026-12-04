//! Board text search (R2): id, title and description match in any case over the board's
//! project/repo filter; unreadable items match on id only; a description changed by a command
//! or by a merge is searched at once; the board payload carries no description.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_engine::model::wire::BoardQuery;
use pernix_engine::model::{Actor, ItemId, RuleError, TextError, TextField};
use pernix_engine::{Core, CoreError};
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Scratch};

fn hits(core: &Core, q: &BoardQuery, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    core.search(q, text, &mut out).expect("search");
    let v: Value = serde_json::from_slice(&out).expect("json");
    assert!(v["at"].is_u64(), "{v}");
    v["ids"]
        .as_array()
        .expect("ids")
        .iter()
        .map(|i| i.as_str().expect("id").to_owned())
        .collect()
}

fn q(project: Option<&str>, repo: Option<&str>) -> BoardQuery {
    serde_json::from_value(json!({"project": project, "repo": repo})).expect("query")
}

fn edit_description(core: &mut Core, id: ItemId, key: &str, text: &str) {
    use pernix_engine::model::CommandKind;
    let description = text.into();
    edit(core, id, key, CommandKind::EditDescription { description });
}

fn edit(core: &mut Core, id: ItemId, key: &str, kind: pernix_engine::model::CommandKind) {
    use pernix_engine::model::text::parse_idem_key;
    use pernix_engine::model::{Actor, Channel, Command};
    let html: std::sync::Arc<str> = std::sync::Arc::from("<p>x</p>");
    let mut render = move |_: &str, _| std::sync::Arc::clone(&html);
    let cmd = Command {
        key: parse_idem_key(key).expect("key"),
        kind,
    };
    core.command(
        id,
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut render,
        &mut Vec::new(),
    )
    .expect("edit description");
}

#[test]
fn search_matches_id_title_description_any_case() {
    let s = Scratch::new("search-core");
    let (mut core, _clock, ids) = store_core(&s, 3, 0, |_| {});
    let all = q(None, None);
    let id = |i: usize| ids[i].to_string();

    // Title, any case; id text.
    assert_eq!(hits(&core, &all, "ITEM 2: Board"), [id(2)]);
    assert_eq!(hits(&core, &all, &id(1).to_uppercase()), [id(1)]);
    assert_eq!(hits(&core, &all, "board fixture").len(), 3);
    assert!(hits(&core, &all, "no such text").is_empty());

    // Description changed by a command is searched at once (R2.3), old text no longer.
    edit_description(&mut core, ids[1], "d1", "Find the Ünïcode NEEDLE here");
    assert_eq!(hits(&core, &all, "ünïcode needle"), [id(1)]);
    assert_eq!(hits(&core, &all, "LOREM IPSUM"), [id(0), id(2)]);

    // Exact all-caps Greek title ending in Σ: needle, title and description fold the same way.
    let title = "ΟΔΟΣ".into();
    let kind = pernix_engine::model::CommandKind::EditTitle { title };
    edit(&mut core, ids[0], "t0", kind);
    assert_eq!(hits(&core, &all, "ΟΔΟΣ"), [id(0)]);
    edit_description(&mut core, ids[2], "d2", "ΟΔΟΣ");
    assert_eq!(hits(&core, &all, "ΟΔΟΣ"), [id(0), id(2)]);

    // Project/repo filter = the board's.
    assert_eq!(hits(&core, &q(Some("proj"), Some(REPO)), "needle"), [id(1)]);
    assert!(hits(&core, &q(Some("other"), None), "needle").is_empty());
    assert!(hits(&core, &q(None, Some("r9")), "needle").is_empty());

    // Board payload carries no description (R2.2).
    let mut board = Vec::new();
    core.board(&all, &Actor::Human, &mut board).expect("board");
    let board = String::from_utf8(board).expect("utf-8");
    assert!(!board.contains("\"description\":"), "{board}");
    assert!(!board.to_lowercase().contains("needle"), "{board}");

    // Empty or over 200 chars: reused text refusals on `Body` (R2.4).
    let refused = |t: &str| {
        let mut out = Vec::new();
        match core.search(&all, t, &mut out) {
            Err(CoreError::Rule(RuleError::Text(e))) => e,
            other => panic!("{t:?}: {other:?}"),
        }
    };
    let field = TextField::Body;
    assert_eq!(refused(""), TextError::TooShort { field, min: 1 });
    assert_eq!(
        refused(&"é".repeat(201)),
        TextError::TooLong { field, max: 200 }
    );
    assert_eq!(hits(&core, &all, &"é".repeat(200)), Vec::<String>::new());

    // Unreadable item: id only (R2.5).
    let dir = find_dir(&s.root, &id(2)).expect("item dir");
    std::fs::write(dir.join("item.md"), "not an item\n").expect("corrupt");
    let roots: Vec<pernix_engine::roots::Root> = core
        .slots()
        .iter()
        .map(|sl| pernix_engine::roots::Root {
            orca_id: sl.orca_id.clone(),
            name: "".into(),
            path: sl.path.clone(),
            folder: sl.folder,
            remote: sl.remote.clone(),
        })
        .collect();
    core.set_roots(&roots);
    assert!(hits(&core, &all, "item 2: board").is_empty());
    assert!(!hits(&core, &all, "lorem").contains(&id(2)));
    assert_eq!(hits(&core, &all, &id(2)), [id(2)]);
}

/// Plain clone of `bare` at `<root>/<name>` with a local identity and no `pernix.user`.
fn clone_unbound(d: &Daemon, bare: &Path, name: &str) -> PathBuf {
    let dir = d.scratch.root.join(name);
    let (src, dst) = (bare.to_string_lossy(), dir.to_string_lossy());
    d.scratch.ok(&d.scratch.root, &["clone", "-q", &src, &dst]);
    d.scratch
        .ok(&dir, &["config", "--local", "user.name", "Scratch"]);
    d.scratch.ok(
        &dir,
        &["config", "--local", "user.email", "scratch@example.invalid"],
    );
    dir
}

fn world(d: &Daemon, path: &Path) {
    orca_world(
        d,
        &["a1"],
        &[RepoRow {
            id: REPO,
            path,
            kind: "git",
        }],
    );
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
}

async fn sync_now(d: &Daemon, c: &Client) {
    d.clock.advance(30 * 60_000);
    let r = c.post_json("/api/repos/sync", &json!({"repo": REPO})).await;
    assert_eq!(r.status, 202, "{}", text(&r));
}

async fn search(c: &Client, t: &str) -> Vec<Value> {
    let v = ok(&c.get(&format!("/api/board/search?text={t}")).await);
    v["ids"].as_array().expect("ids").clone()
}

/// Polls A's push and B's merge until `t` hits `x` on B.
async fn until_hit(da: &Daemon, ha: &Client, db: &Daemon, hb: &Client, t: &str, x: &str) {
    for _ in 0..40 {
        sync_now(da, ha).await;
        sync_now(db, hb).await;
        if search(hb, t).await == [json!(x)] {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out: {t} on B");
}

#[tokio::test(flavor = "current_thread")]
async fn route_search_and_merged_description() {
    let mut da = Daemon::new("search-a");
    let bare = da.scratch.bare("remote.git");
    let ma = da.scratch.clone(&bare, "main");
    da.scratch
        .ok(&ma, &["config", "--local", "pernix.user", "alice"]);
    da.scratch.seed(&ma);
    let mut db = Daemon::new("search-b");
    let mb = clone_unbound(&db, &bare, "main");
    world(&da, &ma);
    world(&db, &mb);
    let (sa, sb) = (seed_session(&da), seed_session(&db));
    da.start();
    db.start();
    let (ha, hb) = (human(&da, &sa), human(&db, &sb));
    ok(&ha
        .post_json("/api/repos/push-policy", &json!({"repo": REPO, "on": true}))
        .await);
    ok(&hb
        .post_json("/api/repos/login", &json!({"repo": REPO, "login": "bob"}))
        .await);
    support::world::until_opened(&hb, REPO).await;

    // Route: query filters, refusals, any authenticated actor.
    let x = create(&ha, "c1", "one-off", "Shared").await;
    let edit = |t: &str| json!({"kind": "edit-description", "description": t});
    ok(&cmd(&ha, &x, "d1", &edit("first BANANA text")).await);
    assert_eq!(search(&ha, "banana").await, [json!(x)]);
    let v = ok(&ha
        .get(&format!(
            "/api/board/search?text=banana&project=proj&repo={REPO}"
        ))
        .await);
    assert_eq!(v["ids"], json!([x]));
    let v = ok(&agent(&da, "a1")
        .get("/api/board/search?text=banana&repo=r9")
        .await);
    assert_eq!(v["ids"], json!([]));
    for (path, want) in [
        (
            "/api/board/search",
            json!({"too-short": {"field": "body", "min": 1}}),
        ),
        (
            "/api/board/search?text=",
            json!({"too-short": {"field": "body", "min": 1}}),
        ),
    ] {
        let e = err(&ha.get(path).await, 422);
        assert_eq!(e["detail"]["rule"]["text"], want, "{path}: {e}");
    }
    let long = "a".repeat(201);
    let e = err(
        &ha.get(&format!("/api/board/search?text={long}")).await,
        422,
    );
    assert_eq!(
        e["detail"]["rule"]["text"],
        json!({"too-long": {"field": "body", "max": 200}}),
        "{e}"
    );
    assert_eq!(
        err(
            &ha.get("/api/board/search?text=a&project=Bad%20P").await,
            400
        )["kind"],
        "bad-request"
    );

    // Merge: B searches A's description, then A's change of it (R2.3).
    until_hit(&da, &ha, &db, &hb, "banana", &x).await;
    ok(&cmd(&ha, &x, "d2", &edit("second CHERRY text")).await);
    until_hit(&da, &ha, &db, &hb, "cherry", &x).await;
    assert!(search(&hb, "banana").await.is_empty());
    db.stop();
    da.stop();
}
