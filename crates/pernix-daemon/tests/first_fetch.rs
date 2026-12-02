//! First fetch off the core lock (spec 2026-12-02-fetch-off-core-lock, R6).

mod support;

use std::path::Path;
use std::process::Output;
use std::sync::Arc;

use support::Scratch;
use support::held::{HeldRemote, uploadpack};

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
