//! Two clones, two daemons (scratch HOMEs) on one bare remote (R12, R2.4, R6.3, R6.4, R6.7):
//! writes on A arrive on B with one event per merged history event, `needs-login` then bind,
//! own-login route, push-policy route, retry route; System status rows and states without
//! secrets (R15).

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon};

const MIN: u64 = 60_000;

/// Orca fixtures for `repos`, with `REPO` in the first project.
fn world(d: &Daemon, repos: &[RepoRow<'_>]) {
    orca_world(d, &["a1"], repos);
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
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

async fn system(c: &Client) -> Value {
    ok(&c.get("/api/system").await)
}

/// Row of the first Orca repo (`REPO`); rows name the Orca repo, in Orca order.
fn main_row(s: &Value) -> &Value {
    &s["repos"][0]
}

/// Moves the clock past every due time and asks for a sync now (R6.4).
async fn sync_now(d: &Daemon, c: &Client) {
    d.clock.advance(30 * MIN);
    let r = c.post_json("/api/repos/sync", &json!({"repo": REPO})).await;
    assert_eq!(r.status, 202, "{}", text(&r));
}

/// Polls `f` 40 times, 50 ms apart.
async fn until<F: AsyncFnMut() -> bool>(what: &str, mut f: F) {
    for _ in 0..40 {
        if f().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out: {what}");
}

fn remote_has_pernix(d: &Daemon, bare: &Path) -> Option<String> {
    let out = d
        .scratch
        .git(bare, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[tokio::test(flavor = "current_thread")]
async fn two_daemons_one_remote() {
    let mut da = Daemon::new("sync-a");
    let bare = da.scratch.bare("remote.git");
    let ma = da.scratch.clone(&bare, "main");
    da.scratch
        .ok(&ma, &["config", "--local", "pernix.user", "alice"]);
    let mut db = Daemon::new("sync-b");
    let mb = clone_unbound(&db, &bare, "main");
    let folder = db.scratch.root.join("plain-folder");
    std::fs::create_dir_all(&folder).expect("folder");
    world(
        &da,
        &[RepoRow {
            id: REPO,
            path: &ma,
            kind: "git",
        }],
    );
    world(
        &db,
        &[
            RepoRow {
                id: REPO,
                path: &mb,
                kind: "git",
            },
            RepoRow {
                id: "f1",
                path: &folder,
                kind: "folder",
            },
        ],
    );
    let (sa, sb) = (seed_session(&da), seed_session(&db));
    da.start();
    db.start();
    let (ha, hb) = (human(&da, &sa), human(&db, &sb));
    // A's clone has no local `pernix`: it opens once its first fetch folds (fetch-off-core-lock).
    until_opened(&ha, REPO).await;

    // Push policy is Human only (R6.3).
    let r = agent(&da, "a1")
        .post_json("/api/repos/push-policy", &json!({"repo": REPO, "on": true}))
        .await;
    let e = err(&r, 403);
    assert_eq!(e["kind"], "rule");
    assert_eq!(
        e["detail"]["rule"]["human-only"]["action"],
        "set-push-policy"
    );
    let r = ok(&ha
        .post_json("/api/repos/push-policy", &json!({"repo": REPO, "on": true}))
        .await);
    assert_eq!(r, json!({"repo": REPO, "push": true}));

    // B: unbound clone is `needs-login` and off the board; the folder repo is skipped (R2.4, R12.1).
    let s = system(&hb).await;
    assert_eq!(main_row(&s)["state"], "needs-login", "{s}");
    // Routes take the Orca id as `repo`; `name` is for display.
    assert_eq!(main_row(&s)["repo"], REPO, "{s}");
    assert_eq!(main_row(&s)["name"], "repo-1", "{s}");
    assert_eq!(main_row(&s)["path"], mb.to_str().expect("utf-8"), "{s}");
    assert_eq!(s["repos"][1]["state"], "skipped-not-git", "{s}");
    assert_eq!(ok(&hb.get("/api/board").await)["entries"], json!([]));

    // B binds a login (lowercased); the repo opens (items found at open are
    // not merge events, like a start).
    let mut sse = Sse::open(&db, &sb, None).await;
    sse.drain(SHORT).await;
    let r = ok(&hb
        .post_json("/api/repos/login", &json!({"repo": REPO, "login": "Bob"}))
        .await);
    assert_eq!(
        (r["repo"].as_str(), r["login"].as_str()),
        (Some(REPO), Some("bob"))
    );
    assert_eq!(r["ownLogins"], json!(["bob"]));
    until_opened(&hb, REPO).await;
    // A writes and pushes.
    let x = create(&ha, "c1", "spec", "Shared").await;
    ok(&cmd(
        &ha,
        &x,
        "t1",
        &json!({"kind": "edit-title", "title": "Shared 2"}),
    )
    .await);
    // The push is due `PUSH_DELAY` after the commit: move the clock again and nudge.
    until("A pushed", async || {
        sync_now(&da, &ha).await;
        remote_has_pernix(&da, &bare).is_some()
    })
    .await;
    let first = remote_has_pernix(&da, &bare).expect("pushed");

    // B fetches A's items with one event per history event.
    sync_now(&db, &hb).await;
    let mut got = Vec::new();
    until("B merged", async || {
        got.extend(sse.drain(SHORT).await);
        // The login and the open each sent a resync, which is no history event.
        got.retain(|(id, _)| id != "resync");
        got.len() >= 2
    })
    .await;
    got.extend(sse.drain(SHORT).await);
    let keys: Vec<&Value> = got.iter().map(|(_, e)| &e["id"]["key"]).collect();
    assert_eq!(keys, [&json!("c1"), &json!("t1")], "{got:?}");
    let board = ok(&hb.get("/api/board").await);
    let e = &board["entries"][0];
    assert_eq!(e["title"], "Shared 2");
    assert_eq!(
        (e["login"].as_str(), &e["writable"]),
        (Some("alice"), &json!(false))
    );

    // Own-login route replaces the extra logins; alice's items become writable on B (R2.2).
    let r = ok(&hb
        .put_json("/api/logins", &json!({"logins": ["Alice"]}))
        .await);
    assert_eq!(r["ownLogins"], json!(["alice", "bob"]));
    assert_eq!(
        ok(&hb.get("/api/board").await)["entries"][0]["writable"],
        true
    );
    let r = agent(&db, "a1")
        .put_json("/api/logins", &json!({"logins": []}))
        .await;
    let e = err(&r, 403);
    assert_eq!(e["kind"], "rule");
    assert_eq!(e["detail"]["rule"]["human-only"]["action"], "set-logins");
    let r = agent(&db, "a1")
        .post_json("/api/repos/login", &json!({"repo": REPO, "login": "bob"}))
        .await;
    let e = err(&r, 403);
    assert_eq!(e["detail"]["rule"]["human-only"]["action"], "bind-login");

    // A bound clone keeps its `pernix.user` (P3 R7.1).
    let r = ok(&ha
        .post_json("/api/repos/login", &json!({"repo": REPO, "login": "carol"}))
        .await);
    assert_eq!(r["login"], "alice");

    // A fast-forward shift appends one event; nothing new appends none.
    ok(&cmd(
        &ha,
        &x,
        "t2",
        &json!({"kind": "edit-title", "title": "Shared 3"}),
    )
    .await);
    until("A pushed again", async || {
        sync_now(&da, &ha).await;
        remote_has_pernix(&da, &bare).is_some_and(|s| s != first)
    })
    .await;
    sync_now(&db, &hb).await;
    let mut got = Vec::new();
    until("B merged again", async || {
        got.extend(sse.drain(SHORT).await);
        !got.is_empty()
    })
    .await;
    sync_now(&db, &hb).await;
    got.extend(sse.drain(Duration::from_secs(1)).await);
    let keys: Vec<&Value> = got.iter().map(|(_, e)| &e["id"]["key"]).collect();
    assert_eq!(keys, [&json!("t2")], "{got:?}");

    // System status (R15.1, R15.2): rows and states, no secret anywhere (R15.3).
    let s = system(&ha).await;
    let r = main_row(&s);
    assert_eq!(r["state"], "in-sync", "{s}");
    assert_eq!(r["login"], "alice");
    assert_eq!(r["items"], 1);
    assert_eq!(r["project"], "project-1");
    assert!(
        r["lastPush"].is_number() && r["lastFetch"].is_number(),
        "{r}"
    );
    assert_eq!(s["sync"]["reposScanned"], 1);
    assert!(s["sync"]["lastFetch"].is_number(), "{s}");
    assert_eq!(s["sync"]["commitsWaiting"], 0, "{s}");
    assert_eq!(s["sync"]["ownLogins"], json!(["alice"]));
    assert!(s["sync"]["lastPush"].is_number());
    let d = &s["daemon"];
    assert_eq!(d["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(d["startsAtLogin"], Value::Null);
    assert_eq!(
        d["uiAddr"],
        da.running.as_ref().expect("up").ui_addr.to_string()
    );
    assert!(d["cliSocket"].is_string() && d["uptimeMs"].is_number());
    let sb_status = system(&hb).await;
    let rb = main_row(&sb_status);
    assert_eq!(
        (rb["login"].as_str(), &rb["items"]),
        (Some("bob"), &json!(1))
    );
    assert_eq!(sb_status["repos"][1]["state"], "skipped-not-git");
    let open = da.running.as_ref().expect("up").issue_open_token();
    for (dm, sess, body) in [(&da, &sa, s.to_string()), (&db, &sb, sb_status.to_string())] {
        let token = std::fs::read_to_string(dm.data.join("cli.token")).expect("token");
        assert!(!body.contains(token.trim()), "cli token in status");
        assert!(!body.contains(sess.as_str()), "session id in status");
        assert!(!body.contains("pernix_session"), "cookie in status");
        for secret in ["session.key", "sessions"] {
            let v = std::fs::read_to_string(dm.data.join(secret)).expect("secret");
            for line in v.lines().filter(|l| l.len() >= 32) {
                assert!(!body.contains(&line[..32]), "{secret} in status");
            }
        }
    }
    assert!(!s.to_string().contains(&*open), "open token in status");

    // B commits its own write but policy forbids the push: `local-commits-only`.
    create(&hb, "b1", "task", "Bob's").await;
    sync_now(&db, &hb).await;
    let mut state = Value::Null;
    until("B committed", async || {
        state = main_row(&system(&hb).await)["state"].clone();
        state == "local-commits-only"
    })
    .await;
    let waiting = system(&hb).await["sync"]["commitsWaiting"].as_u64();
    assert!(waiting.is_some_and(|n| n >= 1), "{waiting:?}");

    // Retry route: unknown repo is `not-found`; Orca retry answers 202 (R6.4).
    let r = hb
        .post_json("/api/repos/sync", &json!({"repo": "nope"}))
        .await;
    assert_eq!(err(&r, 404)["detail"]["not-found"]["id"], "nope");
    let r = hb
        .send("POST", "/api/orca/read-now", bytes::Bytes::new())
        .await;
    assert_eq!(r.status, 202);
    da.stop();
    db.stop();
}

/// R12.1: an Orca repo of kind `folder` is `skipped-not-git` without `Repo::open`, also when its
/// path is a git checkout.
#[tokio::test(flavor = "current_thread")]
async fn folder_kind_on_git_checkout_is_skipped() {
    let mut d = Daemon::new("sync-folder");
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    world(
        &d,
        &[RepoRow {
            id: REPO,
            path: &main,
            kind: "folder",
        }],
    );
    let session = seed_session(&d);
    d.start();
    let s = system(&human(&d, &session)).await;
    assert_eq!(main_row(&s)["state"], "skipped-not-git", "{s}");
    assert_eq!(main_row(&s)["login"], Value::Null, "{s}");
    d.stop();
}

/// R15.2 failure states from scratch-only means: a bare remote whose pre-receive hook exits 1
/// (`push-failing`), a removed bare remote (`fetch-failing`), a corrupt clone (`unreadable`).
#[tokio::test(flavor = "current_thread")]
async fn push_fetch_and_open_failures() {
    let mut d = Daemon::new("sync-fail");
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    let hook = bare.join("hooks").join("pre-receive");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").expect("hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let gone_bare = d.scratch.bare("gone.git");
    let gone = d.scratch.clone(&gone_bare, "gone");
    std::fs::remove_dir_all(&gone_bare).expect("remove remote");
    let bad = d.scratch.clone(&d.scratch.bare("bad.git"), "bad");
    for dir in [&main, &gone, &bad] {
        d.scratch
            .ok(dir, &["config", "--local", "pernix.user", "alice"]);
    }
    std::fs::write(bad.join(".git").join("config"), "[[[ not git config\n").expect("corrupt");
    world(
        &d,
        &[
            RepoRow {
                id: REPO,
                path: &main,
                kind: "git",
            },
            RepoRow {
                id: "r-gone",
                path: &gone,
                kind: "git",
            },
            RepoRow {
                id: "r-bad",
                path: &bad,
                kind: "git",
            },
        ],
    );
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    // First fetches fold off the lock: `r-gone`'s fails, so it opens `fetch-failing` (R4.1).
    until_opened(&h, REPO).await;
    until_opened(&h, "r-gone").await;
    ok(&h
        .post_json("/api/repos/push-policy", &json!({"repo": REPO, "on": true}))
        .await);
    create(&h, "c1", "task", "Refused").await;
    let mut s = Value::Null;
    until("failure states", async || {
        sync_now(&d, &h).await;
        let r = h
            .post_json("/api/repos/sync", &json!({"repo": "r-gone"}))
            .await;
        assert_eq!(r.status, 202, "{}", text(&r));
        s = system(&h).await;
        s["repos"][0]["state"]["push-failing"]["reason"].is_string()
            && s["repos"][1]["state"]["fetch-failing"]["reason"].is_string()
    })
    .await;
    assert!(
        s["repos"][2]["state"]["unreadable"]["reason"].is_string(),
        "{s}"
    );
    assert_eq!(s["repos"][0]["lastPush"], Value::Null, "{s}");
    assert!(
        s["sync"]["commitsWaiting"].as_u64().is_some_and(|n| n >= 1),
        "{s}"
    );
    d.stop();
}
