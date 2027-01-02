//! First fetch off the core lock (spec 2026-12-02-fetch-off-core-lock, R6): T0 fake smoke, T1-T4
//! daemon answers while first fetches hang on `HeldRemote`; results land after release.

mod support;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pernix_engine::Clock as _;
use serde_json::{Value, json};
use support::held::{HeldRemote, uploadpack};
use support::world::*;
use support::{Client, Daemon, PROC_WAIT, Scratch, SeqEntropy, TestClock};

const REFSPEC: &str = "+refs/heads/pernix:refs/remotes/origin/pernix";

/// `git fetch origin <REFSPEC>` in `dir` on the blocking pool, so the test can await the fake.
fn fetch(s: &Arc<Scratch>, dir: &Path) -> tokio::task::JoinHandle<Output> {
    let (s, dir) = (Arc::clone(s), dir.to_path_buf());
    tokio::task::spawn_blocking(move || s.git(&dir, &["fetch", "-q", "origin", REFSPEC]))
}

/// T0 (RK1): plain git through the fake, no daemon. Pass-through, held then released, failed.
#[tokio::test(flavor = "current_thread")]
async fn held_remote_smoke() {
    let s = Arc::new(Scratch::new("held_remote_smoke"));
    let bare = s.bare("remote.git");
    let seed = Scratch::clone(&s, &bare, "seed");
    s.ok(&seed, &["push", "-q", "origin", "main:pernix"]);
    let tip = s.ok(&bare, &["rev-parse", "refs/heads/pernix"]);
    let clone = s.root.join("clone");
    let (src, dst) = (bare.to_string_lossy(), clone.to_string_lossy());
    s.ok(&s.root, &["clone", "-q", &src, &dst]);
    uploadpack(&clone);

    // (a) No port file: pass-through.
    let out = fetch(&s, &clone).await.expect("join");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // (b) Held until released, then the fetch lands the remote tip.
    s.ok(&clone, &["update-ref", "-d", "refs/remotes/origin/pernix"]);
    let remote = HeldRemote::new(&bare).await;
    let job = fetch(&s, &clone);
    remote.started().await.release();
    let out = job.await.expect("join");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        s.ok(&clone, &["rev-parse", "refs/remotes/origin/pernix"]),
        tip
    );

    // (c) `fail`: git exits non-zero with the fake's message.
    let job = fetch(&s, &clone);
    remote.started().await.fail();
    let out = job.await.expect("join");
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("fake remote refused"), "{err}");
    assert_eq!(remote.accepted(), 2);
}

/// Answers a daemon request or panics: `PROC_WAIT` is a failure ceiling only.
async fn within<T>(f: impl Future<Output = T>) -> T {
    tokio::time::timeout(PROC_WAIT, f)
        .await
        .expect("no answer within PROC_WAIT")
}

/// Bare `<id>.git` whose `pernix` holds one item titled `seed <id>`: a scratch seed clone opened
/// by an in-process `Core`, one item committed, `pernix` pushed. Returns (bare, remote tip).
fn seeded_remote(d: &Daemon, id: &str) -> (PathBuf, String) {
    use pernix_engine::model::text::{parse_idem_key, parse_project_key, parse_repo_key};
    use pernix_engine::model::{Actor, Channel, CreateItem, ItemType, Status};
    use pernix_engine::pernix_orca::{CliEnv, Timeouts};
    use pernix_engine::roots::Root;
    use pernix_engine::{Clock, Config, Core, DataDir, Entropy};

    let s = &d.scratch;
    let bare = s.bare(&format!("{id}.git"));
    let seed = s.clone(&bare, &format!("seed-{id}"));
    s.ok(&seed, &["config", "--local", "pernix.user", "alice"]);
    let data = s.root.join(format!("seed-data-{id}"));
    std::fs::create_dir_all(&data).expect("seed data dir");
    let clock = Arc::new(TestClock::new());
    let cfg = Config {
        data: DataDir(data),
        cap: 2,
        git: s.git_env(),
        orca: pernix_orca::Config {
            user_data_dir: Some(s.root.join("no-orca")),
            orca_cli: None,
            cli_env: CliEnv(Box::new([])),
            timeouts: Timeouts::default(),
        },
        orca_install_dir: None,
        clock: Arc::clone(&clock) as Arc<dyn Clock>,
        // Per-remote seed: item ids must not collide across repos or with the daemon's.
        entropy: Arc::new(SeqEntropy::new(
            id.bytes().fold(0x5eed_0000, |a, b| a * 31 + u64::from(b)),
        )) as Arc<dyn Entropy>,
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
    };
    let root = Root {
        orca_id: id.into(),
        name: "".into(),
        path: seed.clone(),
        folder: false,
        remote: None,
    };
    let mut core = Core::open(cfg, &[root], 7);
    let now = clock.now();
    for (job, key) in core.first_jobs() {
        core.fold_first(&key, job.run(), now);
    }
    let html: Arc<str> = Arc::from("<p>x</p>");
    let mut render = move |_: &str, _| Arc::clone(&html);
    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        status: Status::Draft,
        title: format!("seed {id}").into(),
        description: "d".into(),
        project: parse_project_key("proj").expect("project"),
        repo: parse_repo_key(id).expect("repo"),
        agent: None,
        model: None,
        effort: None,
        auto_approve: None,
        auto_merge: None,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
        needs_qa: None,
    };
    let key = parse_idem_key("seed").expect("key");
    core.create(
        c,
        key,
        &Actor::Human,
        Channel::Ui,
        &mut render,
        &mut Vec::new(),
    )
    .expect("seed item");
    core.commit_due(clock.now(), true);
    drop(core);
    s.ok(&seed, &["push", "-q", "origin", "pernix"]);
    let tip = s.ok(&bare, &["rev-parse", "refs/heads/pernix"]);
    (bare, tip.trim().to_owned())
}

/// Clone `<root>/<name>` of `bare` wired to the fake, no `refs/remotes/origin/pernix`, so only a
/// fetch through the fake can bring the remote `pernix`; `pernix.user` = `login` when given.
fn held_clone(d: &Daemon, bare: &Path, name: &str, login: Option<&str>) -> PathBuf {
    let s = &d.scratch;
    let dir = s.root.join(name);
    let (src, dst) = (bare.to_string_lossy(), dir.to_string_lossy());
    s.ok(&s.root, &["clone", "-q", &src, &dst]);
    s.ok(&dir, &["config", "--local", "user.name", "Scratch"]);
    s.ok(
        &dir,
        &["config", "--local", "user.email", "scratch@example.invalid"],
    );
    if let Some(l) = login {
        s.ok(&dir, &["config", "--local", "pernix.user", l]);
    }
    s.ok(&dir, &["update-ref", "-d", "refs/remotes/origin/pernix"]);
    uploadpack(&dir);
    dir
}

/// Fake Orca lists exactly `repos` (id, path), all `git`, terminal `a1`.
fn orca(d: &Daemon, repos: &[(&str, &Path)]) {
    let rows: Vec<RepoRow<'_>> = repos
        .iter()
        .map(|(id, path)| RepoRow {
            id,
            path,
            kind: "git",
        })
        .collect();
    orca_world(d, &["a1"], &rows);
}

/// Polls `GET /api/system` until `f` holds; returns that status. `PROC_WAIT` is a failure
/// ceiling only.
async fn until_system(h: &Client, what: &str, f: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + PROC_WAIT;
    loop {
        let s = ok(&within(h.get("/api/system")).await);
        if f(&s) {
            return s;
        }
        assert!(Instant::now() < end, "timed out: {what}: {s}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Fake Orca lists `repos` from the next read: the clock moves past the 2 s read-now spacing
/// (far below `FETCH_DELAY`, so no fetch falls due), then one read-now.
async fn orca_read(d: &Daemon, h: &Client, repos: &[(&str, &Path)]) {
    orca(d, repos);
    d.clock.advance(2_000);
    let r = within(h.post_json("/api/orca/read-now", &json!({}))).await;
    assert_eq!(r.status, 202, "{}", text(&r));
}

fn row<'a>(s: &'a Value, repo: &str) -> Option<&'a Value> {
    s["repos"].as_array()?.iter().find(|r| r["repo"] == repo)
}

/// `refs/heads/pernix` of `dir`, if any.
fn local_pernix(d: &Daemon, dir: &Path) -> Option<String> {
    let out = d
        .scratch
        .git(dir, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn board_has(b: &Value, title: &str) -> bool {
    b["entries"]
        .as_array()
        .is_some_and(|e| e.iter().any(|x| x["title"] == title))
}

/// In-process `pernix --data-dir <data> system` on a blocking thread: (exit code, stderr).
async fn pernix_system(d: &Daemon) -> (u8, String) {
    let home = d.scratch.root.join("home");
    let data = d.data.clone();
    let job = tokio::task::spawn_blocking(move || {
        let env = pernix_cli::Env {
            home: Some(home.clone().into()),
            userprofile: Some(home.into()),
            path: Some(support::child_path()),
            ..pernix_cli::Env::default()
        };
        let argv: Vec<OsString> = vec![
            "pernix".into(),
            "--data-dir".into(),
            data.into(),
            "system".into(),
        ];
        let mut err = Vec::new();
        let code = pernix_cli::run(argv, &env, &mut std::io::sink(), &mut err);
        (code, String::from_utf8_lossy(&err).into_owned())
    });
    within(job).await.expect("join pernix system")
}

/// T1 (R6.2, R6.4, R1.4, R1.5, R3.1, R3.2, R5.1): a bind and an Orca add whose first fetches are
/// pending leave every request answering; the results land after release, one fetch each.
#[tokio::test(flavor = "current_thread")]
async fn bind_and_add_hang_daemon_answers() {
    let mut d = Daemon::new("ff-bind-add");
    let main = one_repo(&d, "alice", &["a1"]);
    let (b2, tip2) = seeded_remote(&d, "r2");
    let (b3, tip3) = seeded_remote(&d, "r3");
    let c2 = held_clone(&d, &b2, "r2", None);
    let c3 = held_clone(&d, &b3, "r3", Some("carol"));
    orca(&d, &[(REPO, &main), ("r2", &c2)]);
    let session = seed_session(&d);
    // The in-process `pernix` is a `Human` peer wherever the suite runs.
    d.procs = Some(support::outside_peer());
    d.start();
    // Declared after `d`: dropped first, so every held fake exits before teardown (R6.7).
    let (h2, h3) = (HeldRemote::new(&b2).await, HeldRemote::new(&b3).await);
    let h = human(&d, &session);
    let x = within(create(&h, "c1", "task", "On r1")).await;

    // Bind answers before the fetch is released (R1.4, R5.1).
    let r = ok(&within(h.post_json(
        "/api/repos/login",
        &json!({"repo": "r2", "login": "bob", "machine": "box-2"}),
    ))
    .await);
    assert_eq!(
        (
            r["repo"].as_str(),
            r["login"].as_str(),
            r["machine"].as_str()
        ),
        (Some("r2"), Some("bob"), Some("box-2")),
        "{r}"
    );
    let first2 = h2.started().await;

    // Orca adds `r3`. `pernix-net` is FIFO (design "Net FIFO bound"), so its first fetch queues
    // behind `r2`'s held one: both repos are pending from here until `first2` is released.
    orca_read(&d, &h, &[(REPO, &main), ("r2", &c2), ("r3", &c3)]).await;
    let s = until_system(&h, "r3 listed", |s| row(s, "r3").is_some()).await;
    for (repo, login) in [("r2", "bob"), ("r3", "carol")] {
        let r = row(&s, repo).expect("row");
        assert_eq!(r["state"], "local-commits-only", "{s}");
        assert_eq!(r["items"], 0, "{s}");
        assert_eq!(r["lastFetch"], Value::Null, "{s}");
        assert_eq!(r["login"], login, "{s}");
    }

    // Reads, a command, own logins and the CLI all answer while both are pending (R3.1).
    ok(&within(h.get("/api/board")).await);
    ok(&within(h.get(&format!("/api/items/{x}"))).await);
    ok(&within(cmd(
        &h,
        &x,
        "t1",
        &json!({"kind": "edit-title", "title": "On r1 (2)"}),
    ))
    .await);
    ok(&within(h.put_json("/api/logins", &json!({"logins": ["dave"]}))).await);
    let (code, stderr) = pernix_system(&d).await;
    assert_eq!(code, 0, "{stderr}");

    // A write to a pending repo is refused at once (R3.2).
    let mut body = new_item("task", "To r2");
    body["repo"] = json!("r2");
    let r = within(idem(&h, "c2").post_json("/api/items", &body)).await;
    let e = err(&r, 503);
    assert_eq!(e["kind"], "unavailable", "{e}");
    let reason = e.to_string();
    assert!(
        reason.contains("r2") && reason.contains("first fetch pending"),
        "{e}"
    );

    // Release: `r2`'s first fetch, then `r3`'s; then the one scheduled fetch each repo makes at
    // `due.fetch = now`, answered in whatever order the FIFO runs them.
    first2.release();
    h3.started().await.release();
    tokio::join!(async { h2.started().await.release() }, async {
        h3.started().await.release()
    });
    let s = until_system(&h, "r2 and r3 fetched", |s| {
        ["r2", "r3"].iter().all(|r| {
            row(s, r).is_some_and(|r| r["state"] == "in-sync" && r["lastFetch"].is_number())
        })
    })
    .await;
    let b = ok(&within(h.get("/api/board")).await);
    for repo in ["r2", "r3"] {
        assert_eq!(row(&s, repo).expect("row")["items"], 1, "{s}");
    }
    assert!(board_has(&b, "seed r2") && board_has(&b, "seed r3"), "{b}");
    for (clone, bare, tip) in [(&c2, &b2, &tip2), (&c3, &b3, &tip3)] {
        assert_eq!(local_pernix(&d, clone).as_ref(), Some(tip));
        assert_eq!(local_pernix(&d, bare).as_ref(), Some(tip));
    }
    // The machine bound while pending survives the fold.
    let cfg = d.scratch.ok(&c2, &["config", "pernix.machine"]);
    assert_eq!(cfg.trim(), "box-2");
    // Single flight (R1.5): a duplicate first-fetch job queued while pending would have run
    // before the scheduled fetch's fold. The clock never moves, so no further fetch is due.
    assert_eq!((h2.accepted(), h3.accepted()), (2, 2));
}

/// T2 (R6.5, R1.3): startup with a bound clone whose first fetch hangs is ready and answers.
#[tokio::test(flavor = "current_thread")]
async fn startup_fetch_hang_daemon_ready() {
    let mut d = Daemon::new("ff-startup");
    let (bare, tip) = seeded_remote(&d, REPO);
    let clone = held_clone(&d, &bare, "main", Some("alice"));
    orca(&d, &[(REPO, &clone)]);
    let session = seed_session(&d);
    let remote = HeldRemote::new(&bare).await;
    let opts = d.opts();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(pernix_api::start(opts));
    });
    let running = rx
        .recv_timeout(PROC_WAIT)
        .expect("start waited on the first fetch")
        .expect("start daemon");
    d.running = Some(running);
    let held = remote.started().await;
    let h = human(&d, &session);
    ok(&within(h.get("/api/board")).await);

    held.release();
    remote.started().await.release();
    until_system(&h, "adopted", |s| {
        row(s, REPO).is_some_and(|r| r["items"] == 1 && r["lastFetch"].is_number())
    })
    .await;
    assert!(board_has(
        &ok(&within(h.get("/api/board")).await),
        "seed r1"
    ));
    assert_eq!(local_pernix(&d, &clone), Some(tip));
}

/// T3 (R6.6, R4.1): a failed first fetch opens the repo `fetch-failing` and writable.
#[tokio::test(flavor = "current_thread")]
async fn failed_first_fetch_is_fetch_failing() {
    let mut d = Daemon::new("ff-fail");
    let (bare, _) = seeded_remote(&d, REPO);
    let clone = held_clone(&d, &bare, "main", None);
    orca(&d, &[(REPO, &clone)]);
    let session = seed_session(&d);
    d.start();
    let remote = HeldRemote::new(&bare).await;
    let h = human(&d, &session);
    ok(&within(h.post_json("/api/repos/login", &json!({"repo": REPO, "login": "alice"}))).await);
    remote.started().await.fail();
    until_system(&h, "fetch-failing", |s| {
        row(s, REPO).is_some_and(|r| r["state"]["fetch-failing"]["reason"].is_string())
    })
    .await;
    within(create(&h, "c1", "task", "Offline")).await;
}

/// T4 (R3.4): a repo removed from Orca while its first fetch is pending drops the fold.
#[tokio::test(flavor = "current_thread")]
async fn removed_while_pending_drops_fold() {
    let mut d = Daemon::new("ff-removed");
    let main = one_repo(&d, "alice", &["a1"]);
    let (b3, _) = seeded_remote(&d, "r3");
    let c3 = held_clone(&d, &b3, "r3", Some("carol"));
    orca(&d, &[(REPO, &main)]);
    let session = seed_session(&d);
    d.start();
    let remote = HeldRemote::new(&b3).await;
    let h = human(&d, &session);
    let last = |s: &Value| row(s, REPO).map(|r| r["lastFetch"].clone());
    // `r1`'s startup fetch has folded: the net queue is empty.
    let s = until_system(&h, "r1 fetched", |s| last(s).is_some_and(|f| f.is_number())).await;
    let before = last(&s);

    orca_read(&d, &h, &[(REPO, &main), ("r3", &c3)]).await;
    until_system(&h, "r3 listed", |s| row(s, "r3").is_some()).await;
    let held = remote.started().await;
    orca_read(&d, &h, &[(REPO, &main)]).await;
    until_system(&h, "r3 removed", |s| row(s, "r3").is_none()).await;
    held.release();

    // A sync of `r1` runs after `r3`'s job on the FIFO net thread, and its fold arrives after
    // `r3`'s: once `r1`'s `lastFetch` moves, `r3`'s fold has been handled.
    d.clock.advance(1);
    let r = within(h.post_json("/api/repos/sync", &json!({"repo": REPO}))).await;
    assert_eq!(r.status, 202, "{}", text(&r));
    let s = until_system(&h, "r1 synced", |s| last(s) != before).await;
    assert!(row(&s, "r3").is_none(), "{s}");
    assert_eq!(local_pernix(&d, &c3), None);
}

/// it_432d0be173: a repo whose open failed on a busy git opens again by itself, and while that
/// try hangs every request and the other repo's sync go on.
#[tokio::test(flavor = "current_thread")]
async fn busy_open_is_tried_again_off_the_lock() {
    let mut d = Daemon::new("ff-busy");
    let main = one_repo(&d, "alice", &["a1"]);
    let (b2, tip) = seeded_remote(&d, "r2");
    let c2 = held_clone(&d, &b2, "r2", Some("alice"));
    let lock = c2.join(".git/refs/heads/pernix.lock");
    let f = std::fs::File::create(&lock).expect("lock");
    // Never old enough for the store to delete it as stale.
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(86_400))
        .expect("mtime");
    orca(&d, &[(REPO, &main), ("r2", &c2)]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let s = until_system(&h, "r2 closed", |s| {
        row(s, "r2").is_some_and(|r| r["state"]["unreadable"].is_object())
    })
    .await;
    let reason = row(&s, "r2").expect("row")["state"]["unreadable"]["reason"].to_string();

    std::fs::remove_file(&lock).expect("unlock");
    // Holds every fetch of `r2` from here on.
    let remote = HeldRemote::new(&b2).await;
    d.clock.advance(5_000);
    // Any scheduler wake sees the new time; this one asks for `r1` only.
    let sync = json!({"repo": REPO});
    assert_eq!(
        within(h.post_json("/api/repos/sync", &sync)).await.status,
        202
    );
    let held = within(remote.started()).await;
    d.clock.advance(1);
    let before = d.clock.now().0;
    assert_eq!(
        within(h.post_json("/api/repos/sync", &sync)).await.status,
        202
    );
    until_system(&h, "r1 synced", |s| {
        row(s, REPO).is_some_and(|r| r["lastFetch"] == before)
    })
    .await;
    held.release();
    until_system(&h, "r2 open", |s| {
        row(s, "r2").is_some_and(|r| r["items"] == 1 && r["login"] == "alice")
    })
    .await;
    let b = ok(&within(h.get("/api/board")).await);
    assert!(board_has(&b, "seed r2"), "{b}");
    assert_eq!(local_pernix(&d, &c2), Some(tip));
    assert!(
        reason.contains("Pernix tries again by itself") && !reason.contains("repo login"),
        "{reason}"
    );
}
