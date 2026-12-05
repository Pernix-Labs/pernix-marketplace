//! Terminal claim from `ORCA_*` env, agent/model from `PERNIX_*` (R2, D7), verified by the
//! daemon against the fake runtime; claim-less callers classified by the injected peer table.

mod common;

use common::support::Daemon;
use common::support::world::handle;
use common::{claim_env, env_ref, expect, pernix, world};
use serde_json::Value;

const A: &str = "a1";

fn last_history(d: &Daemon, fakes: &std::path::Path, id: &str) -> Value {
    let v: Value =
        serde_json::from_str(&expect(d, fakes, &[], &["--json", "item", "show", id], 0)).unwrap();
    v["history"].as_array().unwrap().last().unwrap().clone()
}

#[test]
fn claim_agent_model_and_partial_env() {
    let (d, fakes) = world("cli-claims", &[A]);
    let out = expect(
        &d,
        &fakes,
        &[],
        &[
            "item",
            "create",
            "--type",
            "one-off",
            "--title",
            "Claims",
            "--project",
            "proj",
            "--repo",
            "r1",
        ],
        0,
    );
    let id = out.lines().next().unwrap().to_owned();
    assert!(id.starts_with("it_"), "{out}");
    let open = ["thread", "open", id.as_str(), "--body", "hi"];

    // Full claim + agent/model: `cli-terminal`, the terminal's handle, the model recorded.
    let full = claim_env(A);
    expect(&d, &fakes, &env_ref(&full), &open, 0);
    let h = last_history(&d, &fakes, &id);
    assert_eq!(h["channel"], "cli-terminal", "{h}");
    assert_eq!(h["actor"]["agent"]["handle"], handle(A));
    assert_eq!(h["actor"]["agent"]["model"], "opus-5");

    // Claim without `PERNIX_*`: no `X-Pernix-Agent`, no model recorded (E2), not `unknown`.
    expect(&d, &fakes, &env_ref(&full[..3]), &open, 0);
    let h = last_history(&d, &fakes, &id);
    assert_eq!(h["channel"], "cli-terminal", "{h}");
    assert!(h["actor"]["agent"]["model"].is_null(), "{h}");

    // Partial claim: none sent, the injected table classifies the peer `Human` on `cli-human`.
    let partial: Vec<_> = full
        .iter()
        .filter(|(k, _)| *k != "ORCA_PANE_KEY")
        .cloned()
        .collect();
    expect(&d, &fakes, &env_ref(&partial), &open, 0);
    let h = last_history(&d, &fakes, &id);
    assert_eq!(h["channel"], "cli-human", "{h}");
    assert_eq!(h["actor"], "human", "{h}");
    let mut blank = full.clone();
    blank[2].1.clear();
    expect(&d, &fakes, &env_ref(&blank), &open, 0);
    assert_eq!(last_history(&d, &fakes, &id)["channel"], "cli-human");

    // Unknown handle: `not-verified` with reason and data age, exit 13.
    let mut unknown = full.clone();
    unknown[0].1 = handle("99");
    unknown[1].1 = "tab-99:leaf-99".into();
    unknown[2].1 = "wt-99".into();
    let o = pernix(&d, &fakes, &open, &env_ref(&unknown));
    assert_eq!(o.status.code(), Some(13));
    assert!(o.stdout.is_empty());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.starts_with("not-verified: "), "{err}");
    assert!(err.contains("  reason: no-row"), "{err}");
    assert!(err.contains("  data age "), "{err}");
    let o = pernix(
        &d,
        &fakes,
        &[&["--json"][..], &open].concat(),
        &env_ref(&unknown),
    );
    assert_eq!(o.status.code(), Some(13));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["detail"]["not-verified"]["dataAgeMs"].is_number(), "{v}");

    // Same refusal with a >1 MiB `--image`: the daemon answers before reading the body, the
    // CLI's write fails, and the answer still wins over "not reachable" (exit 13, not 3).
    let shot = d.scratch.root.join("shot.png");
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.resize(2 << 20, 0);
    std::fs::write(&shot, &png).unwrap();
    let shot = shot.to_str().unwrap();
    let o = pernix(
        &d,
        &fakes,
        &[&open[..], &["--image", shot]].concat(),
        &env_ref(&unknown),
    );
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(13), "{err}");
    assert!(err.contains("  reason: no-row"), "{err}");
    assert!(common::calls(&fakes).is_empty());
}

#[test]
fn unreadable_peer_is_peer_unknown() {
    let mut d = Daemon::new("cli-eperm");
    d.procs = Some(common::support::unreadable_peer());
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).unwrap();
    let o = pernix(&d, &fakes, &["item", "list"], &[]);
    assert_eq!(o.status.code(), Some(13));
    assert!(o.stdout.is_empty());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("reason: peer-unknown"), "{err}");
}
