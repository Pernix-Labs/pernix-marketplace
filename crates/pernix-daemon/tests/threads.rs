//! Thread titles over HTTP (api-gaps-2 R1): stored in the open line (F4), served on
//! `ThreadView.title`, refused with 422 when malformed or on a reply; refusals change nothing.

mod support;

use std::path::Path;

use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

fn open(title: Option<&str>) -> Value {
    let mut v =
        json!({"kind": "open-thread", "body": "q", "needsReply": false, "images": [], "cites": []});
    if let Some(t) = title {
        v["title"] = json!(t);
    }
    v
}

/// Every file under `dir` with its bytes, sorted by path.
fn bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("read dir") {
            let p = e.expect("entry").path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.display().to_string(), std::fs::read(&p).expect("read")));
            }
        }
    }
    out.sort();
    out
}

fn thread_file(main: &Path, id: &str, th: &str) -> String {
    let p = find_dir(main, id)
        .expect("item dir")
        .join(format!("threads/{th}.jsonl"));
    std::fs::read_to_string(p).expect("thread file")
}

fn start(name: &str) -> (Daemon, std::path::PathBuf, String) {
    let mut d = Daemon::new(name);
    let main = one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    (d, main, session)
}

/// R1.1: trimmed title in the open line and on `ThreadView.title`.
#[tokio::test(flavor = "current_thread")]
async fn open_thread_title_stored_and_served() {
    let (mut d, main, session) = start("th-title");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let v = ok(&cmd(&h, &id, "o1", &open(Some("  Retry budget for flaky CI "))).await);
    let t = &v["itemView"]["threads"][0];
    assert_eq!(t["title"], "Retry budget for flaky CI", "{v}");
    let th = t["id"].as_str().expect("thread id");
    assert_eq!(
        item(&h, &id).await["threads"][0]["title"],
        "Retry budget for flaky CI"
    );
    let first = thread_file(&main, &id, th);
    let first = first.lines().next().expect("open line");
    assert!(
        first.starts_with(r#"{"t":"open","by":"human","at":""#)
            && first.ends_with(r#"","title":"Retry budget for flaky CI"}"#),
        "{first}"
    );
    d.stop();
}

/// R1.2: empty, blank, over 120 chars, control char -> 422; item bytes and history unchanged.
#[tokio::test(flavor = "current_thread")]
async fn open_thread_bad_title_is_422_and_changes_nothing() {
    let (mut d, main, session) = start("th-bad");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let dir = find_dir(&main, &id).expect("item dir");
    let before = (bytes(&dir), item(&h, &id).await["history"].clone());
    let long = "x".repeat(121);
    for (i, bad) in ["", "   ", long.as_str(), "a\u{7}b"]
        .into_iter()
        .enumerate()
    {
        let e = err(&cmd(&h, &id, &format!("b{i}"), &open(Some(bad))).await, 422);
        assert_eq!(e["kind"], "rule", "{bad:?}: {e}");
        assert!(e.to_string().contains("title"), "{bad:?}: {e}");
        assert_eq!(
            (bytes(&dir), item(&h, &id).await["history"].clone()),
            before,
            "{bad:?}"
        );
    }
    d.stop();
}

/// R1.3: no title -> `null` on the view, no `title` key in the open line.
#[tokio::test(flavor = "current_thread")]
async fn open_thread_without_title_is_null() {
    let (mut d, main, session) = start("th-null");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let v = ok(&cmd(&h, &id, "o1", &open(None)).await);
    let t = &v["itemView"]["threads"][0];
    assert_eq!(t.get("title"), Some(&Value::Null), "{v}");
    let th = t["id"].as_str().expect("thread id");
    let file = thread_file(&main, &id, th);
    let first = file.lines().next().expect("open line");
    assert!(!first.contains("title"), "{first}");
    assert!(first.ends_with(r#"Z"}"#), "{first}");
    d.stop();
}

/// R1.5: a reply carrying a title is refused 422; nothing changes.
#[tokio::test(flavor = "current_thread")]
async fn reply_with_title_is_422() {
    let (mut d, main, session) = start("th-reply");
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "T").await;
    let v = ok(&cmd(&h, &id, "o1", &open(None)).await);
    let th = v["itemView"]["threads"][0]["id"]
        .as_str()
        .expect("thread id")
        .to_owned();
    let dir = find_dir(&main, &id).expect("item dir");
    let before = (bytes(&dir), item(&h, &id).await["history"].clone());
    let post = json!({"body": "a", "needsReply": false, "images": [], "cites": [], "title": "x"});
    let r = cmd(
        &h,
        &id,
        "r1",
        &json!({"kind": "reply", "thread": th, "post": post}),
    )
    .await;
    let e = err(&r, 422);
    assert_eq!(e["kind"], "rule", "{e}");
    assert!(e.to_string().contains("title"), "{e}");
    assert_eq!(
        (bytes(&dir), item(&h, &id).await["history"].clone()),
        before
    );
    d.stop();
}
