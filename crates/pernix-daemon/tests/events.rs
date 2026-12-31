//! SSE over the UI listener (R3.5-R3.9): replay by `Last-Event-ID`, `resync` for another boot,
//! draft-note audience.

mod support;

use serde_json::json;
use support::Daemon;
use support::world::*;

const A: &str = "a1";

fn title(t: &str) -> serde_json::Value {
    json!({"kind": "edit-title", "title": t})
}

#[tokio::test(flavor = "current_thread")]
async fn replay_by_last_event_id_and_other_boot_resyncs() {
    let mut d = Daemon::new("ev-replay");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let boot = format!("{:016x}", d.running.as_ref().expect("up").boot);

    let mut live = Sse::open(&d, &session, None).await;
    assert_eq!(live.event(SHORT).await.expect("resync").0, "resync");
    let id = create(&h, "c1", "spec", "T0").await;
    for i in 1..=3 {
        ok(&cmd(&h, &id, &format!("t{i}"), &title(&format!("T{i}"))).await);
    }
    // `event: message` of the first Orca read has no kind and comes at any moment.
    let has_kind = |e: &(String, serde_json::Value)| e.1["kind"].is_string();
    let mut seen = live.drain(SHORT).await;
    seen.retain(has_kind);
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(seen.iter().all(|(fid, _)| fid.starts_with(&boot)));
    assert_eq!(seen[0].1["kind"], "created");
    assert_eq!(seen[0].1["channel"], "ui");
    assert_eq!(
        seen[3].1["summary"].as_str().map(|s| s.starts_with("T3")),
        Some(true)
    );

    // Resume after the second frame: exactly the later two, in order, then live.
    let mut again = Sse::open(&d, &session, Some(&seen[1].0)).await;
    let mut replay = again.drain(SHORT).await;
    replay.retain(has_kind);
    let ids: Vec<&str> = replay.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!(ids, [seen[2].0.as_str(), seen[3].0.as_str()]);
    ok(&cmd(&h, &id, "t4", &title("T4")).await);
    let next = loop {
        let e = again.event(SHORT).await.expect("live frame");
        if has_kind(&e) {
            break e;
        }
    };
    assert_eq!(next.1["id"]["key"], "t4");
    assert!(next.1["pos"].as_u64() > seen[3].1["pos"].as_u64());

    // Another boot id, or garbage: resync first.
    for cursor in ["00000000000000aa-2", "zz"] {
        let mut s = Sse::open(&d, &session, Some(cursor)).await;
        assert_eq!(s.event(SHORT).await.expect("frame").0, "resync", "{cursor}");
    }
    // After a restart the old boot's cursor resyncs (D4).
    d.stop();
    d.start();
    let mut s = Sse::open(&d, &session, Some(&seen[3].0)).await;
    assert_eq!(s.event(SHORT).await.expect("frame").0, "resync");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn draft_note_audience_on_ui_streams() {
    let mut d = Daemon::new("ev-drafts");
    one_repo(&d, "alice", &[A]);
    let session = seed_session(&d);
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, A));
    let id = create(&h, "c1", "task", "Doc").await;
    let mut add = md(&h, &id, "x.md", "1\n2\n").await;
    add["kind"] = json!("add-attachment");
    let at = attachment_id(&ok(&cmd(&h, &id, "f1", &add).await), "x.md");
    let note = |b: &str| json!({"kind": "add-note", "target": at, "lines": {"start": 1, "end": 1}, "body": b});
    let mut s = Sse::open(&d, &session, None).await;
    s.drain(SHORT).await;
    ok(&cmd(&a, &id, "n1", &note("agent draft")).await);
    assert!(
        s.drain(SHORT).await.is_empty(),
        "agent draft reached a UI stream"
    );
    ok(&cmd(&h, &id, "n2", &note("human draft")).await);
    let evs = s.drain(SHORT).await;
    assert_eq!(evs.len(), 1, "{evs:?}");
    assert_eq!(evs[0].1["kind"], "note");
    assert_eq!(evs[0].1["actor"], "human");
    d.stop();
}
