//! Annotation notes and Request Changes over HTTP (R10, K25), draft-note audience (R3.9).

mod support;

use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

const A: &str = "a1";
const B: &str = "b2";

fn note(target: &str, start: u32, end: u32, body: &str) -> Value {
    json!({"kind": "add-note", "target": target, "lines": {"start": start, "end": end}, "body": body})
}

fn notes_path(id: &str, at: &str) -> String {
    format!("/api/items/{id}/attachments/{at}/notes")
}

#[tokio::test(flavor = "current_thread")]
async fn notes_request_changes_and_versions() {
    let mut d = Daemon::new("notes");
    one_repo(&d, "alice", &[A, B]);
    let session = seed_session(&d);
    d.start();
    let (h, a, b) = (human(&d, &session), agent(&d, A), agent(&d, B));
    let mut sse = Sse::open(&d, &session, None).await;
    assert_eq!(sse.event(SHORT).await.expect("resync").0, "resync");

    let id = create(&h, "c1", "spec", "Spec").await;
    let file = md(&h, &id, "requirements.md", "l1\nl2\nl3\nl4\n").await;
    let up = json!({"kind": "upload-doc", "doc": "requirements", "file": file});
    let v1 = attachment_id(&ok(&cmd(&h, &id, "u1", &up).await), "requirements.md");
    ok(&cmd(
        &h,
        &id,
        "s1",
        &json!({"kind": "submit-doc", "doc": "requirements"}),
    )
    .await);
    sse.drain(SHORT).await;

    // Add, edit, delete through the command route (R10.1).
    ok(&cmd(&h, &id, "n1", &note(&v1, 2, 3, "fix")).await);
    let mine = ok(&h.get(&notes_path(&id, &v1)).await);
    assert_eq!(mine["file"], "requirements.md");
    let n = &mine["notes"][0];
    assert_eq!(mine["notes"].as_array().expect("notes").len(), 1);
    assert_eq!(n["number"], 1);
    assert_eq!(n["lines"], json!({"start": 2, "end": 3}));
    assert_eq!(n["excerpt"], "l2\nl3");
    assert_eq!(n["author"], "human");
    assert_eq!(n["state"], "draft");
    assert_eq!(n["submission"], Value::Null);
    assert!(n["bodyHtml"].as_str().expect("html").contains("fix"), "{n}");
    let nid = n["id"].as_str().expect("note id").to_owned();
    let edit = json!({"kind": "edit-note", "note": nid, "body": "fix more"});
    ok(&cmd(&h, &id, "e1", &edit).await);
    assert_eq!(
        ok(&h.get(&notes_path(&id, &v1)).await)["notes"][0]["body"],
        "fix more"
    );
    // A human draft reaches the UI stream.
    let evs = sse.drain(SHORT).await;
    let note_evs = evs.iter().filter(|(_, e)| e["kind"] == "note").count();
    assert_eq!(note_evs, 2, "{evs:?}");

    // Drafts are invisible to another actor.
    let theirs = ok(&a.get(&notes_path(&id, &v1)).await);
    assert_eq!(theirs["notes"], json!([]));

    // Agent drafts: author sees them, the UI stream never does (R3.9).
    ok(&cmd(&a, &id, "n2", &note(&v1, 1, 1, "agent")).await);
    let an = ok(&a.get(&notes_path(&id, &v1)).await)["notes"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    ok(&cmd(
        &a,
        &id,
        "e2",
        &json!({"kind": "edit-note", "note": an, "body": "agent 2"}),
    )
    .await);
    assert_eq!(ok(&b.get(&notes_path(&id, &v1)).await)["notes"], json!([]));
    assert_eq!(
        ok(&h.get(&notes_path(&id, &v1)).await)["notes"]
            .as_array()
            .expect("notes")
            .len(),
        1
    );
    ok(&cmd(&a, &id, "d2", &json!({"kind": "delete-note", "note": an})).await);
    assert!(
        sse.drain(SHORT).await.is_empty(),
        "agent drafts on a UI stream"
    );
    assert_eq!(ok(&a.get(&notes_path(&id, &v1)).await)["notes"], json!([]));

    // Delete a human draft, then add the one to send.
    ok(&cmd(&h, &id, "d1", &json!({"kind": "delete-note", "note": nid})).await);
    ok(&cmd(&h, &id, "n3", &note(&v1, 2, 3, "fix")).await);
    sse.drain(SHORT).await;

    // Request Changes on a Spec doc: gate change in the response and one event (R10.3, R10.4).
    let r = ok(&cmd(
        &h,
        &id,
        "r1",
        &json!({"kind": "request-changes", "target": v1}),
    )
    .await);
    assert_eq!(r["itemView"]["docs"][0]["gate"], "changes-requested");
    let cr: Vec<&Value> = r["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|e| e["kind"] == "changes-requested")
        .collect();
    assert_eq!(cr.len(), 1, "{r}");
    let evs = sse.drain(SHORT).await;
    let live: Vec<&Value> = evs
        .iter()
        .map(|(_, e)| e)
        .filter(|e| e["kind"] == "changes-requested")
        .collect();
    assert_eq!(live.len(), 1, "{evs:?}");
    for e in [cr[0], live[0]] {
        assert_eq!(e["id"]["item"], id);
        let dt = &e["detail"]["changes-requested"];
        assert_eq!(dt["attachment"], v1);
        assert_eq!(dt["file"], "requirements.md");
        assert_eq!(dt["notes"], 1);
        assert!(dt["submission"].is_string(), "{dt}");
        assert_eq!(
            dt["read"],
            format!("pernix item notes {id} requirements.md")
        );
    }
    // Sent notes are visible to everyone.
    let sent = ok(&b.get(&notes_path(&id, &v1)).await);
    assert_eq!(sent["notes"][0]["state"], "sent");
    assert!(sent["notes"][0]["submission"].is_string());

    // Custom file: notes sent, no gate change (R10.4).
    let f = md(&h, &id, "notes.md", "a\nb\n").await;
    let mut add = f.clone();
    add["kind"] = json!("add-attachment");
    let custom = attachment_id(&ok(&cmd(&h, &id, "f1", &add).await), "notes.md");
    let gate_before = item(&h, &id).await["docs"].clone();
    ok(&cmd(&h, &id, "n4", &note(&custom, 1, 2, "both")).await);
    let r = ok(&cmd(
        &h,
        &id,
        "r2",
        &json!({"kind": "request-changes", "target": custom}),
    )
    .await);
    assert_eq!(kinds(&r), ["changes-requested"]);
    assert_eq!(r["itemView"]["docs"], gate_before);
    assert_eq!(
        ok(&b.get(&notes_path(&id, &custom)).await)["notes"][0]["state"],
        "sent"
    );

    // New version keeps old notes readable by the old id (R10.5).
    let file = md(&h, &id, "requirements.md", "new\n").await;
    let up = json!({"kind": "upload-doc", "doc": "requirements", "file": file});
    let v2 = attachment_id(&ok(&cmd(&h, &id, "u2", &up).await), "requirements.md");
    assert_ne!(v1, v2);
    let old = ok(&h.get(&notes_path(&id, &v1)).await);
    assert_eq!(old["notes"][0]["excerpt"], "l2\nl3");
    assert_eq!(ok(&h.get(&notes_path(&id, &v2)).await)["notes"], json!([]));
    d.stop();
}

/// Done item: note and Request Changes routes return `ItemTerminal`, reads work (R10.6).
#[tokio::test(flavor = "current_thread")]
async fn done_item_refuses_notes_reads_work() {
    let mut d = Daemon::new("notes-done");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "one-off", "Report").await;
    let mut add = md(&h, &id, "report.md", "x\ny\n").await;
    add["kind"] = json!("add-attachment");
    let at = attachment_id(&ok(&cmd(&h, &id, "f1", &add).await), "report.md");
    ok(&cmd(&h, &id, "n1", &note(&at, 1, 1, "keep")).await);
    ok(&cmd(
        &h,
        &id,
        "r1",
        &json!({"kind": "request-changes", "target": at}),
    )
    .await);
    let skips =
        json!({"kind": "set-skips", "skips": ["code-review", "qa", "pr"], "reason": "report only"});
    ok(&cmd(&h, &id, "k1", &skips).await);
    let am = json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"});
    ok(&cmd(&h, &id, "m0", &am).await);
    ok(&cmd(&h, &id, "m1", &mv("planned")).await);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_000000000001", "task": "task_000000000001", "worktree": "/wt/a1",
        "actor": actor(A)}}});
    ok(&cmd(&h, &id, "m2", &start).await);
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    ok(&cmd(&h, &id, "m3", &end).await);
    let clean = json!({"kind": "record-cleanup", "fates": ["removed"]});
    ok(&cmd(&h, &id, "m4", &clean).await);
    let done = ok(&cmd(&h, &id, "m5", &mv("done")).await);
    assert_eq!(done["itemView"]["status"], "done");

    for (k, body) in [
        ("n2", note(&at, 1, 1, "late")),
        ("r2", json!({"kind": "request-changes", "target": at})),
    ] {
        let e = err(&cmd(&h, &id, k, &body).await, 409);
        assert_eq!(e["kind"], "rule");
        assert_eq!(e["detail"]["rule"], "item-terminal", "{e}");
    }
    let n = ok(&h.get(&notes_path(&id, &at)).await);
    assert_eq!(n["notes"][0]["body"], "keep");
    assert_eq!(item(&h, &id).await["status"], "done");
    d.stop();
}
