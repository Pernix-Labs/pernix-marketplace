//! PR data (R3): `record-ci` checks and run URL kept and read back, `prUrl` from the Orca remote
//! (R3.1-3), and no `gh` run while serving PR data or on a client `record-ci` (R3.7, amended
//! by ci-recorder R6.3). `record-ci` is `System`-only, so only the in-process `Core` records
//! checks; over HTTP it is refused.

mod support;

use serde_json::{Value, json};
use support::world::*;
use support::{Daemon, Scratch};

const HEAD: &str = "0404040404040404040404040404040404040404";
/// Child-mode switch for `http_pr_data_runs_no_gh`: the marker the `gh` stub writes.
const MARKER_ENV: &str = "PNX_TEST_GH_MARKER";

const A: &str = "a1"; // implementer

/// Commands (by agent `A` when `true`, else Human) that take a Task to PR #7 on `HEAD`.
fn to_pr() -> Vec<(bool, Value)> {
    let mut pr = mv("pr");
    pr["pr"] = json!(7);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": actor(A)}}});
    vec![
        (
            false,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (false, json!({"kind": "declare-qa", "needs": false})),
        (
            false,
            json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        ),
        (false, mv("planned")),
        (false, start),
        (
            true,
            json!({"kind": "record-branch", "branch": "feat/pr-data"}),
        ),
        (true, json!({"kind": "record-push", "sha": HEAD})),
        (true, pr),
    ]
}

fn record_ci() -> Value {
    json!({"kind": "record-ci", "head": HEAD, "ci": {"red": "own"},
        "checks": [
            {"name": "build · linux", "state": "fail", "url": "https://ci.example/j/1", "at": 5},
            {"name": "lint", "state": "pass", "at": 6}],
        "runUrl": "https://github.com/o/r/actions/runs/7"})
}

#[test]
fn system_record_ci_checks_run_url_and_pr_url() {
    use pernix_engine::model::text::parse_idem_key;
    use pernix_engine::model::{Actor, Channel, Command};
    use pernix_engine::roots::Root;

    let s = Scratch::new("pr-data-core");
    let (mut core, _clock, ids) = store_core(&s, 1, 0, |_| {});
    let id = ids[0];
    let html: std::sync::Arc<str> = std::sync::Arc::from("<p>x</p>");
    let mut render = move |_: &str, _| std::sync::Arc::clone(&html);
    let mut out = Vec::new();
    let mut run = |core: &mut pernix_engine::Core, n: usize, kind: Value, actor: &Actor| {
        let cmd = Command {
            key: parse_idem_key(&format!("p{n}")).expect("key"),
            kind: serde_json::from_value(kind).expect("command kind"),
        };
        let ch = match actor {
            Actor::System => Channel::System,
            Actor::Agent(_) => Channel::CliTerminal,
            Actor::Human => Channel::Ui,
        };
        core.command(id, cmd, actor, ch, &mut render, &mut Vec::new())
            .unwrap_or_else(|e| panic!("command {n}: {e:?}"));
    };
    let agent = Actor::Agent(serde_json::from_value(actor(A)).expect("agent actor"));
    for (n, (by_a, kind)) in to_pr().into_iter().enumerate() {
        run(
            &mut core,
            n,
            kind,
            if by_a { &agent } else { &Actor::Human },
        );
    }
    run(&mut core, 99, record_ci(), &Actor::System);

    let mut read = |core: &mut pernix_engine::Core| -> Value {
        out.clear();
        let html: std::sync::Arc<str> = std::sync::Arc::from("<p>x</p>");
        let mut r = move |_: &str, _| std::sync::Arc::clone(&html);
        core.item(id, &Actor::Human, Channel::CliHuman, &mut r, &mut out)
            .expect("item read");
        serde_json::from_slice(&out).expect("item json")
    };
    let v = read(&mut core);
    let pr = &v["pr"];
    assert_eq!(pr["ci"], json!({"red": "own"}));
    assert_eq!(pr["checks"], record_ci()["checks"], "{pr}");
    assert_eq!(pr["runUrl"], "https://github.com/o/r/actions/runs/7");
    assert!(v.get("prUrl").is_none(), "no Orca remote -> no prUrl: {v}");

    let (orca_id, path) = (
        core.slots()[0].orca_id.clone(),
        core.slots()[0].path.clone(),
    );
    let root = |remote: &str| Root {
        orca_id: orca_id.clone(),
        name: "".into(),
        path: path.clone(),
        folder: false,
        remote: Some(remote.into()),
    };
    core.set_roots(&[root("github.com/o/r")]);
    assert_eq!(
        read(&mut core)["prUrl"],
        "https://github.com/o/r/pull/7",
        "R3.1"
    );
    for other in [
        "gitlab.com/o/r",
        "github.com/o/r/x",
        "github.com/o",
        "github.com/o w/r",
    ] {
        core.set_roots(&[root(other)]);
        assert!(read(&mut core).get("prUrl").is_none(), "{other}");
    }
}

/// Re-runs `http_pr_data_child` and the successful `System` record-ci leg in child test
/// processes whose `PATH` starts with a `gh` stub dir (the workspace denies `unsafe`, so the own
/// env stays untouched); the stub never runs. The recorder's `gh` is the injected `fake-gh`
/// (R6.4), so its round cannot trip the stub's marker.
#[cfg(unix)]
#[test]
fn http_pr_data_runs_no_gh() {
    use std::os::unix::fs::PermissionsExt;

    let s = Scratch::new("pr-data-gh");
    let bin = s.root.join("gh-stub");
    std::fs::create_dir_all(&bin).expect("stub dir");
    let marker = s.root.join("gh-ran");
    let stub = bin.join("gh");
    // Absolute marker path baked in: daemon child spawns clear the env, so an env var would vanish.
    let target = marker.to_str().expect("utf-8 marker path");
    assert!(
        !target.contains('\''),
        "marker path must not contain a single quote"
    );
    std::fs::write(&stub, format!("#!/bin/sh\necho ran > '{target}'\nexit 1\n")).expect("stub");
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    // The stub works: run directly, it writes the marker.
    let _ =
        support::exe::run_fresh(std::process::Command::new(&stub).env_clear()).expect("run stub");
    assert!(marker.exists(), "stub must write its marker");
    std::fs::remove_file(&marker).expect("reset marker");

    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .expect("PATH");
    for test in [
        "http_pr_data_child",
        "system_record_ci_checks_run_url_and_pr_url",
    ] {
        let mut child = std::process::Command::new(std::env::current_exe().expect("test exe"));
        child
            .args([test, "--exact", "--test-threads=1"])
            .env("PATH", &path)
            .env(MARKER_ENV, &marker)
            .env_remove("CLAUDE_CONFIG_DIR");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("ORCA_") {
                child.env_remove(k);
            }
        }
        let o = child.output().expect("child test");
        let log = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.status.success(), "{test}: {log}");
        assert!(
            log.contains("1 passed"),
            "child test {test} did not run: {log}"
        );
    }
    assert!(!marker.exists(), "gh ran (R3.7)");
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Child half of `http_pr_data_runs_no_gh`; a no-op unless that test started it.
#[tokio::test(flavor = "current_thread")]
async fn http_pr_data_child() {
    if std::env::var_os(MARKER_ENV).is_none() {
        return;
    }
    let mut d = Daemon::new("pr-data-http");
    one_repo(&d, "alice", &[A]);
    let mut rl = fixture_at(&d, "repo.list.json");
    rl["repos"][0]["gitRemoteIdentity"]["canonicalKey"] = json!("github.com/o/r");
    std::fs::write(d.fixtures.join("repo.list.json"), rl.to_string()).expect("repos");
    let session = seed_session(&d);
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, A));
    let x = create(&h, "c1", "task", "PR data").await;
    for (n, (by_a, body)) in to_pr().iter().enumerate() {
        ok(&cmd(if *by_a { &a } else { &h }, &x, &format!("p{n}"), body).await);
    }
    let before = item(&h, &x).await;
    assert_eq!(before["prUrl"], "https://github.com/o/r/pull/7", "R3.1");
    assert!(before["pr"].get("checks").is_none());

    // No client acts as `System`: record-ci with checks and run URL is refused, nothing changes.
    for c in [&h, &a] {
        let e = err(&cmd(c, &x, "ci", &record_ci()).await, 403);
        assert!(e["detail"]["rule"]["actor-not-allowed"].is_object(), "{e}");
    }
    assert_eq!(item(&h, &x).await, before);
    assert_eq!(
        d.gh_calls(),
        Vec::<String>::new(),
        "serving PR data ran gh (R6.1)"
    );

    // R6.4: the eligible item's recorder round runs the injected fake-gh (fail mode), never `PATH`.
    d.allow_gh();
    d.ci_advance(&h, support::CI_FIRST).await;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while d.gh_calls().is_empty() {
        assert!(
            std::time::Instant::now() < end,
            "recorder never ran fake-gh"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    for c in d.gh_calls() {
        assert!(
            c.starts_with("auth token --hostname github.com --user ")
                || c == "api graphql --hostname github.com --input -",
            "not a recorder call: {c}"
        );
    }
}

fn fixture_at(d: &Daemon, name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(d.fixtures.join(name)).expect("fixture")).expect("json")
}
