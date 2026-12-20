//! Foreman messages over HTTP (foreman-messages IT1, R3.6, R6.6): the web app alone submits and
//! answers, the foreman alone asks and finishes, and an image path names the stored bytes.

mod support;

use std::path::Path;

use bytes::Bytes;
use serde_json::{Value, json};
use support::world::*;
use support::{Client, Daemon, Reply};

const FM: &str = "00";
const AG: &str = "01";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR message image";

/// Foreman `00` (root run coordinator, as in `limit.rs`), plain agent `01`.
fn world(tag: &str) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    one_repo(&d, "alice", &[FM, AG]);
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

async fn upload(c: &Client, bytes: &'static [u8]) -> Reply {
    c.clone()
        .header("content-type", "image/png")
        .send("POST", "/api/messages/uploads", Bytes::from_static(bytes))
        .await
}

fn ask(text: &str) -> Value {
    json!({ "text": text })
}

#[tokio::test(flavor = "current_thread")]
async fn messages_senders_and_image_paths() {
    let (d, session) = world("messages-senders");
    let (ui, cli, fm, ag) = (human(&d, &session), d.cli(), agent(&d, FM), agent(&d, AG));

    // Submit and answer: the web app only. The CLI listener has no route for them.
    let staged = ok(&upload(&ui, PNG).await);
    let body = json!({
        "kind": "new-item",
        "text": "Board jumps when I drag",
        "images": [attachment("login.png", &staged)],
    });
    for c in [&cli, &ag, &fm] {
        let e = err(
            &idem(c, "m-cli").post_json("/api/messages", &body).await,
            404,
        );
        assert_eq!(e["detail"]["not-found"]["id"], "route", "{e}");
    }
    let m = ok(&idem(&ui, "m-1").post_json("/api/messages", &body).await);
    let id = m["id"].as_str().expect("message id").to_owned();
    assert_eq!(m["state"], "waiting", "{m}");
    assert!(m["images"][0].get("path").is_none(), "{m}");
    // The same key returns the stored message: no second one.
    assert_eq!(
        ok(&idem(&ui, "m-1").post_json("/api/messages", &body).await),
        m
    );
    let open = ok(&ui.get("/api/messages").await);
    assert_eq!(open["messages"].as_array().map(Vec::len), Some(1), "{open}");

    // Image bytes: the web app by route, the foreman by the path that `show` names.
    let bytes = ui.get(&format!("/api/messages/{id}/images/1")).await;
    assert_eq!(bytes.status, 200);
    assert_eq!(bytes.body.as_ref(), PNG);
    let shown = ok(&fm.get(&format!("/api/messages/{id}")).await);
    let path = shown["images"][0]["path"].as_str().expect("image path");
    assert!(Path::new(path).is_absolute(), "{path}");
    assert_eq!(std::fs::read(path).unwrap(), PNG);
    assert_eq!(
        err(&cli.get(&format!("/api/messages/{id}/images/1")).await, 404)["detail"]["not-found"]["id"],
        "route"
    );

    // Ask and finish: the foreman only, on the CLI listener only.
    let question = format!("/api/messages/{id}/ask");
    assert_eq!(
        err(
            &idem(&ui, "q-ui")
                .post_json(&question, &ask("Which page?"))
                .await,
            404
        )["detail"]["not-found"]["id"],
        "route"
    );
    for c in [&cli, &ag] {
        let e = err(
            &idem(c, "q-no")
                .post_json(&question, &ask("Which page?"))
                .await,
            403,
        );
        assert_eq!(e["kind"], "rule", "{e}");
    }
    let q = ok(&idem(&fm, "q-1")
        .post_json(&question, &ask("Which page?"))
        .await);
    assert_eq!(q["state"], "question", "{q}");
    let e = err(
        &idem(&fm, "q-2")
            .post_json(&question, &ask("Which colour?"))
            .await,
        409,
    );
    assert_eq!(e["kind"], "rule", "{e}");

    // The answer goes to the open question; the message waits for the foreman again.
    let answer = format!("/api/messages/{id}/answer");
    let reply = json!({ "ask": 1, "text": "Only on the phone." });
    assert_eq!(
        err(&idem(&fm, "a-cli").post_json(&answer, &reply).await, 404)["detail"]["not-found"]["id"],
        "route"
    );
    let a = ok(&idem(&ui, "a-1").post_json(&answer, &reply).await);
    assert_eq!(a["state"], "waiting", "{a}");
    assert_eq!(a["asks"][0]["answer"]["text"], "Only on the phone.", "{a}");

    // Finish: the foreman only, and once.
    let finish = format!("/api/messages/{id}/finish");
    let result = json!({ "text": "Done.", "items": [] });
    let e = err(&idem(&ag, "f-no").post_json(&finish, &result).await, 403);
    assert_eq!(e["kind"], "rule", "{e}");
    assert_eq!(
        err(&idem(&ui, "f-ui").post_json(&finish, &result).await, 404)["detail"]["not-found"]["id"],
        "route"
    );
    let f = ok(&idem(&fm, "f-1").post_json(&finish, &result).await);
    assert_eq!(f["state"], "done", "{f}");
    assert_eq!(f["result"]["text"], "Done.", "{f}");
    let e = err(
        &idem(&fm, "q-3").post_json(&question, &ask("Late?")).await,
        409,
    );
    assert_eq!(e["kind"], "rule", "{e}");
    assert_eq!(
        ok(&fm.get("/api/messages?open=1").await)["messages"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );
    assert_eq!(
        ok(&fm.get("/api/messages").await)["messages"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}
