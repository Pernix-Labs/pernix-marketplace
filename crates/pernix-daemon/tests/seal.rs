//! R4 over HTTP: a sealed item tampered by a foreign commit on a scratch remote shows its
//! `tampered` list and changes; agents may not restore (Q-D1); an unclean item dir is refused
//! with item-relative paths; the human restore re-seals to `Match`, clears the flag and reports
//! `seal-restored` on SSE; the item path route (R4.10).

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

const A: &str = "a1";
const MIN: u64 = 60_000;
const SHORT: Duration = Duration::from_millis(300);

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

async fn sync_now(d: &Daemon, c: &support::Client) {
    d.clock.advance(30 * MIN);
    let r = c.post_json("/api/repos/sync", &json!({"repo": REPO})).await;
    assert_eq!(r.status, 202, "{}", text(&r));
}

fn remote_pernix(d: &Daemon, bare: &Path) -> Option<String> {
    let out = d
        .scratch
        .git(bare, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Drives a new item to Done: the store seals it (P3 R12.3).
async fn sealed_item(h: &support::Client) -> String {
    let id = create(h, "c1", "one-off", "Sealed").await;
    for (k, body) in [
        (
            "s1",
            json!({"kind": "set-skips", "skips": ["code-review", "qa", "pr"], "reason": "r"}),
        ),
        (
            "s2",
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        ("s3", mv("planned")),
        (
            "s4",
            json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
            "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": "/wt/b",
            "actor": actor(A)}}}),
        ),
        (
            "s5",
            json!({"kind": "end-assignment", "reason": "done", "cause": null}),
        ),
        (
            "s6",
            json!({"kind": "record-cleanup", "fates": ["removed"]}),
        ),
        ("s7", mv("done")),
    ] {
        ok(&cmd(h, &id, k, &body).await);
    }
    id
}

/// A second clone of `bare` commits `item.md` changed (title `Hacked`) and `extra.txt` added in
/// the item dir on the `pernix` branch and pushes it.
fn foreign_commit(d: &Daemon, bare: &Path, id: &str) {
    let dir: PathBuf = d.scratch.root.join("foreign");
    let (src, dst) = (bare.to_string_lossy(), dir.to_string_lossy());
    d.scratch.ok(
        &d.scratch.root,
        &["clone", "-q", "-b", "pernix", &src, &dst],
    );
    d.scratch
        .ok(&dir, &["config", "--local", "user.name", "Scratch"]);
    d.scratch.ok(
        &dir,
        &["config", "--local", "user.email", "scratch@example.invalid"],
    );
    let item = find_dir(&dir, id).expect("item dir in foreign clone");
    let md = std::fs::read_to_string(item.join("item.md")).expect("item.md");
    assert!(md.contains("\ntitle: Sealed\n"), "{md}");
    let mut md = md.replace("\ntitle: Sealed\n", "\ntitle: Hacked\n");
    md.push_str("\nhand edit\n");
    std::fs::write(item.join("item.md"), md).expect("write item.md");
    std::fs::write(item.join("extra.txt"), "extra\n").expect("write extra");
    d.scratch.ok(&dir, &["add", "-A"]);
    d.scratch.ok(&dir, &["commit", "-q", "-m", "hand edit"]);
    d.scratch.ok(&dir, &["push", "-q", "origin", "pernix"]);
}

/// Board title of `id`.
async fn board_title(h: &support::Client, id: &str) -> Value {
    let b = ok(&h.get("/api/board").await);
    let e = b["entries"].as_array().expect("entries");
    e.iter().find(|e| e["id"] == id).expect("board entry")["title"].clone()
}

async fn path_of(h: &support::Client, id: &str) -> PathBuf {
    let v = ok(&h.get(&format!("/api/items/{id}/path")).await);
    PathBuf::from(v["path"].as_str().expect("path"))
}

#[tokio::test(flavor = "current_thread")]
async fn tampered_show_restore_and_path() {
    let mut d = Daemon::new("seal");
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    orca_world(
        &d,
        &[A],
        &[RepoRow {
            id: REPO,
            path: &main,
            kind: "git",
        }],
    );
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    ok(&h
        .post_json("/api/repos/push-policy", &json!({"repo": REPO, "on": true}))
        .await);
    let id = sealed_item(&h).await;

    // Item path: absolute item dir holding `item.md` and `seal` (R4.10).
    let dir = path_of(&h, &id).await;
    assert!(
        dir.is_absolute() && dir.ends_with(Path::new("items").join(&id)),
        "{dir:?}"
    );
    assert!(dir.join("item.md").is_file() && dir.join("seal").is_file());
    let r = h.get("/api/items/it_0000000000/path").await;
    assert_eq!(err(&r, 404)["kind"], "not-found");
    // Not `Mismatch` (a fresh seal is unchecked until the next check): `[]` (R4.1).
    assert_eq!(item(&h, &id).await["tampered"], json!([]));

    until("sealed item pushed", async || {
        sync_now(&d, &h).await;
        remote_pernix(&d, &bare).is_some()
    })
    .await;
    foreign_commit(&d, &bare, &id);
    until("foreign commit merged", async || {
        sync_now(&d, &h).await;
        dir.join("extra.txt").is_file()
    })
    .await;
    // The startup seal check (P3 NFR) finds the mismatch.
    d.stop();
    d.start();
    let h = human(&d, &session);
    let mut v = Value::Null;
    until("seal mismatch", async || {
        v = item(&h, &id).await;
        v["seal"] == "mismatch"
    })
    .await;
    assert_eq!(
        v["tampered"],
        json!([
            {"path": "extra.txt", "change": "added"},
            {"path": "item.md", "change": "changed"},
        ]),
        "{v}"
    );

    assert_eq!(board_title(&h, &id).await, "Hacked");

    // Show changes: one unified diff per text path, item-relative (R4.2).
    let c = ok(&h.get(&format!("/api/items/{id}/seal")).await);
    assert_eq!(c["item"], json!(id));
    assert!(
        c["sealedCommit"].as_str().is_some_and(|s| s.len() == 40),
        "{c}"
    );
    let paths = c["paths"].as_array().expect("paths");
    let names: Vec<_> = paths.iter().map(|p| p["path"].as_str().unwrap()).collect();
    assert_eq!(names, ["extra.txt", "item.md"], "{c}");
    let md = paths[1]["text"].as_str().expect("item.md diff");
    assert!(md.contains("+hand edit"), "{md}");
    assert!(
        paths[0]["text"]
            .as_str()
            .is_some_and(|t| t.contains("+extra")),
        "{c}"
    );
    assert!(
        !c.to_string().contains(&*main.to_string_lossy()),
        "absolute path in {c}"
    );

    // An agent may not restore: the human-only refusal (Q-D1), nothing changed.
    let r = agent(&d, A)
        .send(
            "POST",
            &format!("/api/items/{id}/seal/restore"),
            Default::default(),
        )
        .await;
    let e = err(&r, 403);
    assert_eq!(
        e["detail"]["rule"]["human-only"]["action"], "override",
        "{e}"
    );
    assert_eq!(item(&h, &id).await["seal"], "mismatch");

    // A local untracked edit makes the item dir unclean: 409 naming item-relative paths and the
    // next step (R4.6); nothing changed.
    std::fs::write(dir.join("scratch.txt"), "local\n").expect("local edit");
    let r = h
        .send(
            "POST",
            &format!("/api/items/{id}/seal/restore"),
            Default::default(),
        )
        .await;
    let e = err(&r, 409);
    assert_eq!(e["detail"]["store"]["code"], "unclean", "{e}");
    assert_eq!(e["detail"]["store"]["item"], json!(id), "{e}");
    let msg = e["message"].as_str().expect("message");
    assert!(msg.contains("scratch.txt"), "{msg}");
    assert!(
        msg.contains(
            "Commit or discard the local edit, or delete it if git ignores it, then restore."
        ),
        "{msg}"
    );
    assert!(!msg.contains(&*dir.to_string_lossy()), "{msg}");
    assert!(dir.join("extra.txt").is_file());
    std::fs::remove_file(dir.join("scratch.txt")).expect("drop local edit");

    // The human restore: sealed bytes back, `Match`, flag cleared, report on SSE (R4.4).
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    let r = ok(&h
        .send(
            "POST",
            &format!("/api/items/{id}/seal/restore"),
            Default::default(),
        )
        .await);
    assert_eq!(r["item"], json!(id));
    assert_eq!(r["paths"].as_array().map(Vec::len), Some(2), "{r}");
    assert!(!dir.join("extra.txt").exists());
    let v = item(&h, &id).await;
    assert_eq!(
        (&v["seal"], &v["tampered"]),
        (&json!("match"), &json!([])),
        "{v}"
    );
    assert!(!v["flags"].to_string().contains("tampered"), "{v}");
    // The board sees the restored title (R4.4).
    assert_eq!(board_title(&h, &id).await, "Sealed");
    let events = sse.drain(SHORT).await;
    assert!(
        events
            .iter()
            .any(|(_, e)| e["kind"] == "report" && e.to_string().contains("seal-restored")),
        "{events:?}"
    );
    // Nothing left to restore.
    let r = h
        .send(
            "POST",
            &format!("/api/items/{id}/seal/restore"),
            Default::default(),
        )
        .await;
    let e = err(&r, 409);
    assert_eq!(e["detail"]["store"]["code"], "not-tampered");
    assert_eq!(e["detail"]["store"]["item"], json!(id), "{e}");
    d.stop();
}
