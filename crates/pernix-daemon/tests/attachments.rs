//! Uploads and attachments over HTTP (R9, K24): caps, magic bytes, post images with origin,
//! serving headers, foreign-login reads, staging expiry (23 h accepted, 25 h `upload-expired`).

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use bytes::Bytes;
use pernix_engine::model::{FILE_MAX, IMAGE_MAX};
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Reply};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF";

async fn raw_upload(c: &Client, id: &str, ct: &str, body: Vec<u8>) -> Reply {
    c.clone()
        .header("content-type", ct)
        .send(
            "POST",
            &format!("/api/items/{id}/uploads"),
            Bytes::from(body),
        )
        .await
}

fn sized(head: &[u8], len: u64) -> Vec<u8> {
    let mut v = head.to_vec();
    v.resize(usize::try_from(len).expect("len"), b'x');
    v
}

#[tokio::test(flavor = "current_thread")]
async fn caps_and_magic_bytes() {
    let mut d = Daemon::new("att-caps");
    one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "Caps").await;

    // At the cap: staged; one byte over: 413 `too-large` with the limit (R5.11, R9.1).
    for (ct, head, cap) in [
        ("image/png", PNG, IMAGE_MAX),
        ("text/plain", &b"t"[..], FILE_MAX),
    ] {
        let r = raw_upload(&h, &id, ct, sized(head, cap)).await;
        let s = ok(&r);
        assert_eq!(s["size"], cap, "{ct}");
        let r = raw_upload(&h, &id, ct, sized(head, cap + 1)).await;
        let e = err(&r, 413);
        assert_eq!(e["kind"], "too-large");
        assert_eq!(e["detail"]["too-large"]["limit"], cap, "{ct}");
    }
    // Markdown reports its line count.
    let s = ok(&raw_upload(&h, &id, "text/markdown", b"a\nb\nc\n".to_vec()).await);
    assert_eq!(
        (s["media"].as_str(), s["lines"].as_u64()),
        (Some("markdown"), Some(3))
    );

    // Declared type must match the magic bytes; SVG is never an image (R9.2).
    for (ct, body) in [
        ("image/png", JPEG.to_vec()),
        ("image/jpeg", PNG.to_vec()),
        (
            "image/svg+xml",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
        ),
    ] {
        let r = raw_upload(&h, &id, ct, body).await;
        let e = err(&r, 422);
        assert_eq!(e["kind"], "rule", "{ct}");
        assert!(
            e["detail"]["rule"]["image-rejected"].is_object(),
            "{ct}: {e}"
        );
    }
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn post_images_serving_headers_and_foreign_reads() {
    let mut d = Daemon::new("att-serve");
    let main = one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "Pics").await;

    // A post with an image: the image joins the item's one list with its origin (R9.3, R9.5).
    let img = attachment("shot.png", &upload(&h, &id, "image/png", PNG).await);
    let post = json!({"kind": "open-thread", "body": "see", "needsReply": false,
        "images": [img], "cites": []});
    let v = ok(&cmd(&h, &id, "p1", &post).await);
    let thread = &v["itemView"]["threads"][0];
    let mut add = attachment(
        "log.bin",
        &upload(&h, &id, "application/octet-stream", b"\0\x01").await,
    );
    add["kind"] = json!("add-attachment");
    ok(&cmd(&h, &id, "f1", &add).await);
    let mut add = md(&h, &id, "notes.md", "# n\n").await;
    add["kind"] = json!("add-attachment");
    let v = ok(&cmd(&h, &id, "f2", &add).await);
    let list = v["itemView"]["attachments"]
        .as_array()
        .expect("list")
        .clone();
    assert_eq!(list.len(), 3, "{list:?}");
    let shot = list.iter().find(|a| a["name"] == "shot.png").expect("shot");
    assert_eq!(shot["origin"]["post"]["thread"], thread["id"]);
    assert_eq!(shot["origin"]["post"]["post"], thread["posts"][0]["id"]);
    assert_eq!(thread["posts"][0]["images"][0], shot["id"]);
    for name in ["log.bin", "notes.md"] {
        let a = list.iter().find(|a| a["name"] == name).expect("file");
        assert_eq!(a["origin"], "item", "{name}");
    }

    let serve = async |h: &Client, name: &str| {
        let at = attachment_id(&json!({"attachments": list}), name);
        h.get(&format!("/api/items/{id}/attachments/{at}")).await
    };
    // Serving headers (R9.6).
    for (name, ct, disp, body) in [
        ("shot.png", "image/png", "inline", PNG),
        (
            "log.bin",
            "application/octet-stream",
            "attachment",
            &b"\0\x01"[..],
        ),
        (
            "notes.md",
            "text/plain; charset=utf-8",
            "inline",
            &b"# n\n"[..],
        ),
    ] {
        let r = serve(&h, name).await;
        assert_eq!(r.status, 200, "{name}");
        assert_eq!(r.headers["content-type"], ct, "{name}");
        assert_eq!(r.headers["content-disposition"], disp, "{name}");
        assert_eq!(r.headers["x-content-type-options"], "nosniff");
        assert_eq!(r.body, body, "{name}");
    }

    // Foreign login: the clone now belongs to bob; alice's attachments still serve (R9.7).
    d.stop();
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "bob"]);
    d.start();
    let h = human(&d, &session);
    let r = serve(&h, "shot.png").await;
    assert_eq!((r.status, &r.body[..]), (200, PNG));
    assert_eq!(item(&h, &id).await["writable"], false);
    d.stop();
}

/// Staged files of `hash` (`sha256:<hex>`: bytes and `.media` record) under the clone's git dir.
fn staged_files(main: &Path, hash: &Value) -> Vec<PathBuf> {
    let hex = hash.as_str().expect("hash").trim_start_matches("sha256:");
    let dir = main.join(".git").join("pernix").join("staging");
    let files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("staging dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains(hex))
        })
        .collect();
    assert!(!files.is_empty(), "staged file");
    files
}

/// Uploads stay usable for 24 h: the hourly sweep keeps a 23 h old file and removes a 25 h one,
/// and a command naming the removed hash is `bad-request: upload-expired` (design pernix-store).
#[tokio::test(flavor = "current_thread")]
async fn staging_expiry_23h_kept_25h_expired() {
    let mut d = Daemon::new("att-sweep");
    let main = one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "Old uploads").await;
    let young = md(&h, &id, "young.md", "23\n").await;
    let old = md(&h, &id, "old.md", "25\n").await;

    // Two hours on: the next sweep is due. File mtimes are set relative to the injected clock,
    // before it moves: the scheduler wakes on its own (commit timer, fetch fold), and a sweep at
    // the advanced clock over unset mtimes would keep the old file and push the next sweep an hour out.
    let now = UNIX_EPOCH
        + Duration::from_millis(u64::try_from(pernix_engine::Clock::now(&*d.clock).0).expect("ms"))
        + Duration::from_secs(2 * 3_600);
    for (f, hours) in [(&young, 23), (&old, 25)] {
        for path in staged_files(&main, &f["hash"]) {
            let file = std::fs::File::options()
                .write(true)
                .open(path)
                .expect("staged");
            file.set_modified(now - Duration::from_secs(hours * 3_600))
                .expect("mtime");
        }
    }
    d.clock.advance(2 * 3_600_000);
    // Any write wakes the scheduler, which runs the due sweep.
    ok(&cmd(
        &h,
        &id,
        "w1",
        &json!({"kind": "edit-title", "title": "Old uploads 2"}),
    )
    .await);
    let gone = staged_file_gone(&main, &old["hash"]).await;
    assert!(gone, "25 h old upload not swept");

    let mut add = young;
    add["kind"] = json!("add-attachment");
    ok(&cmd(&h, &id, "a1", &add).await);
    let mut add = old;
    add["kind"] = json!("add-attachment");
    let e = err(&cmd(&h, &id, "a2", &add).await, 400);
    assert_eq!(e["detail"]["bad-request"]["field"], "upload-expired", "{e}");
    d.stop();
}

async fn staged_file_gone(main: &Path, hash: &Value) -> bool {
    let hex = hash
        .as_str()
        .expect("hash")
        .trim_start_matches("sha256:")
        .to_owned();
    let dir = main.join(".git").join("pernix").join("staging");
    for _ in 0..100 {
        let present = std::fs::read_dir(&dir).expect("staging dir").any(|e| {
            e.expect("entry")
                .file_name()
                .to_string_lossy()
                .contains(&hex)
        });
        if !present {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}
