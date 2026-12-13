//! System status and its actions through the binary (R11, design 12 "the CLI reports the
//! same"): every block, per-section read path and age, repo path; push, sync, read-now, health.

mod common;

use std::time::{Duration, Instant};

use common::support::Daemon;
use common::support::world::{FIXTURES, one_repo};
use common::{expect, world};
use pernix_model::wire::SystemStatus;
use serde_json::Value;

#[test]
fn system_blocks_and_actions() {
    let (d, fakes) = world("cli-system", &["a1"]);
    let run = |args: &[&str]| expect(&d, &fakes, &[], args, 0);

    let v = roundtrip!(SystemStatus<'_>, run(&["--json", "system"]));
    let text = run(&["system"]);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("daemon  "), "{text}");
    assert!(
        lines[0].contains(v["daemon"]["cliSocket"].as_str().unwrap()),
        "{text}"
    );
    assert!(lines.iter().any(|l| l.starts_with("orca  ")), "{text}");
    assert!(
        lines.iter().any(|l| l.starts_with("  last good read ")),
        "{text}"
    );
    for s in v["orca"]["sections"].as_array().unwrap() {
        let want = format!(
            "  section {}  {}  ",
            s["section"].as_str().unwrap(),
            s["path"].as_str().unwrap()
        );
        assert!(lines.iter().any(|l| l.starts_with(&want)), "{want}: {text}");
    }
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("sync  ") && l.contains("  repos ")),
        "{text}"
    );
    let main = d.scratch.root.join("main");
    let repo = format!(
        "repo r1  {}  {}  ",
        v["repos"][0]["name"].as_str().unwrap(),
        main.display()
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with(&repo) && l.contains("login alice")),
        "{repo}: {text}"
    );
    assert_eq!(v["repos"][0]["path"], main.to_str().unwrap());
    // R1.4, R5.7: Orca projects (key, name) and the clone's machine name.
    let projects = v["projects"].as_array().expect("projects");
    assert!(!projects.is_empty(), "{text}");
    for p in projects {
        let want = format!(
            "  project {}  {}",
            p["key"].as_str().unwrap(),
            p["name"].as_str().unwrap()
        );
        assert!(lines.contains(&want.as_str()), "{want}: {text}");
    }
    let machine = v["repos"][0]["machine"].as_str().expect("machine");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with(&repo) && l.contains(&format!("  machine {machine}  "))),
        "{text}"
    );

    // Actions.
    assert_eq!(run(&["repo", "push", "r1", "off"]), "r1: push off\n");
    let v: Value = serde_json::from_str(&run(&["--json", "repo", "push", "r1", "on"])).unwrap();
    assert_eq!(v["push"], true);
    assert_eq!(
        run(&["repo", "sync", "r1"]),
        "r1: fetch queued; no open PR to read\n"
    );
    assert_eq!(run(&["orca", "read-now"]), "queued\n");
    let status = run(&["daemon", "status"]);
    let health = status.lines().next().unwrap_or_default();
    let pid = std::process::id();
    assert!(
        health.starts_with("pernixd   ")
            && health.contains(&format!(
                " · protocol {} · pid {pid} · boot ",
                pernix_api::PROTOCOL
            )),
        "{status}"
    );
    assert!(health.ends_with(" · ui ok"), "{status}");
    assert!(status.contains("\nservice   not installed\n"), "{status}");
    assert!(common::calls(&fakes).is_empty());
}

/// Socket shape drift routes `terminal.list` to the CLI: the state block lists it with floor.
#[test]
fn degraded_orca_lists_cli_routed_methods() {
    let mut d = Daemon::new("cli-degraded");
    d.procs = Some(common::support::outside_peer());
    one_repo(&d, "alice", &["a1"]);
    std::fs::write(d.fixtures.join("terminal.list.json"), r#"{"terminals":{}}"#).unwrap();
    let cli_fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join("cli/terminal.list.json");
    std::fs::write(
        d.orca_cli.with_file_name("fake-orca.cfg"),
        format!("terminal list --json\t{}\t0\n", cli_fixture.display()),
    )
    .unwrap();
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let v = loop {
        let v: Value =
            serde_json::from_str(&expect(&d, &fakes, &[], &["--json", "system"], 0)).unwrap();
        if v["orca"]["state"]["degraded"].is_object() {
            break v;
        }
        assert!(Instant::now() < deadline, "never degraded: {v}");
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = expect(&d, &fakes, &[], &["system"], 0);
    for c in v["orca"]["state"]["degraded"]["cli"].as_array().unwrap() {
        let want = format!(
            "  cli-routed {} ({}, floor {}s)",
            c["method"].as_str().unwrap(),
            c["reason"].as_str().unwrap(),
            c["floorS"]
        );
        assert!(text.contains(&want), "{want}: {text}");
    }
    assert!(text.contains("orca  degraded  "), "{text}");
}

/// R5.3: recorder status on the repo line (`ci ...` suffix, then the command to run) and in
/// `--json` exactly as the wire. The sign-in command shows once the token read keeps failing.
#[tokio::test(flavor = "current_thread")]
async fn system_ci_suffix_and_json() {
    use common::support::world::{agent, human};
    use common::support::{CI_FIRST, GH_NO_LOGIN, ci_item};
    let mut d = Daemon::new("cli-ci");
    d.procs = Some(common::support::outside_peer());
    let session = d.ci_world();
    d.gh(GH_NO_LOGIN);
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    ci_item(&h, &a).await;
    for calls in 1..=3 {
        d.ci_advance(&h, CI_FIRST.max(60_000)).await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while d.gh_calls().len() < calls {
            assert!(Instant::now() < deadline, "gh call {calls} never ran");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let v = loop {
        let v = roundtrip!(
            SystemStatus<'_>,
            expect(&d, &fakes, &[], &["--json", "system"], 0)
        );
        if v["repos"][0]["ci"]["command"].is_string() {
            break v;
        }
        assert!(Instant::now() < deadline, "never told to sign in: {v}");
        std::thread::sleep(Duration::from_millis(100));
    };
    let ci = &v["repos"][0]["ci"];
    assert_eq!(ci["state"], "auth-failed", "{ci}");
    assert_eq!(ci["items"], 1, "{ci}");
    assert_eq!(ci["command"], "gh auth login --hostname github.com", "{ci}");
    let text = expect(&d, &fakes, &[], &["system"], 0);
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("repo r1  "))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        lines[at].contains("  ci auth-failed items 1 last never next "),
        "{text}"
    );
    assert_eq!(
        lines.get(at + 1),
        Some(&"  run: gh auth login --hostname github.com"),
        "{text}"
    );

    // R5.3: the human line also shows head mismatch and the rate-limit end.
    let json_ci = |d: &Daemon, want: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let v = roundtrip!(
                SystemStatus<'_>,
                expect(d, &fakes, &[], &["--json", "system"], 0)
            );
            let ci = v["repos"][0]["ci"].clone();
            if ci["state"] == want {
                break ci;
            }
            assert!(Instant::now() < deadline, "never {want}: {v}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let bodies = d.scratch.root.join("bodies");
    std::fs::create_dir_all(&bodies).unwrap();
    let green = std::fs::read_to_string(common::support::gh_fixture("green.json")).unwrap();
    let other = bodies.join("other-head.json");
    std::fs::write(
        &other,
        green.replace(common::support::CI_HEAD, &"1".repeat(40)),
    )
    .unwrap();
    let rate = bodies.join("rate.json");
    let limited = r#"{"errors":[{"type":"RATE_LIMITED","message":"limit"}],
        "data":{"rateLimit":{"limit":5000,"remaining":0,"resetAt":"2026-01-01T02:00:00Z"}}}"#;
    std::fs::write(&rate, limited).unwrap();
    let gh_ok = |p: &std::path::Path| common::support::gh_ok(p.to_str().unwrap(), 0);
    d.gh(&gh_ok(&other));
    d.ci_advance(&h, 31 * 60_000).await;
    assert_eq!(json_ci(&d, "polling")["headMismatch"], 1);
    d.gh(&gh_ok(&rate));
    d.ci_advance(&h, 61_000).await;
    let ci = json_ci(&d, "rate-limited");
    assert!(ci["until"].is_number(), "{ci}");
    let text = expect(&d, &fakes, &[], &["system"], 0);
    let line = text
        .lines()
        .find(|l| l.starts_with("repo r1  "))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("  ci rate-limited items 1 "), "{text}");
    assert!(line.contains(" mismatch 1"), "{text}");
    assert!(line.contains(" until "), "{text}");
    let text = expect(&d, &fakes, &[], &["repo", "sync", "r1"], 0);
    assert!(text.ends_with(": GitHub rate limit\n"), "{text}");
}

#[test]
fn system_plain_shows_matrix_mode() {
    let (d, fakes) = world("cli-system-matrix", &[]);
    common::agents_until(&d, &fakes, "orca");
    let v = roundtrip!(
        SystemStatus<'_>,
        expect(&d, &fakes, &[], &["--json", "system"], 0)
    );
    assert_eq!(v["agents"]["source"], "orca", "{v}");
    assert!(
        v["agents"]["reason"].is_null() && v["agents"]["readAt"].is_i64(),
        "{v}"
    );
    let text = expect(&d, &fakes, &[], &["system"], 0);
    let line = text
        .lines()
        .find(|l| l.starts_with("agents  "))
        .expect(&text);
    assert!(
        line.starts_with("agents  orca  read ") && line.ends_with(" ago"),
        "{line}"
    );

    let (d, fakes) = common::world_with("cli-system-fallback", &[], common::refuse_catalog);
    common::agents_until(&d, &fakes, "agents-only");
    let v = roundtrip!(
        SystemStatus<'_>,
        expect(&d, &fakes, &[], &["--json", "system"], 0)
    );
    let a = &v["agents"];
    assert_eq!(a["source"], "agents-only", "{v}");
    assert_eq!(
        a["reason"],
        common::refused_reason("claude").as_str(),
        "{v}"
    );
    let text = expect(&d, &fakes, &[], &["system"], 0);
    let line = text
        .lines()
        .find(|l| l.starts_with("agents  "))
        .expect(&text);
    assert!(line.starts_with("agents  agents-only  read "), "{line}");
    assert!(
        line.ends_with(&format!(" ago  {}", common::refused_reason("claude"))),
        "{line}"
    );
}

/// project-store R11.4, D12: `--json system` carries the host, the Orca socket and the count of
/// terminals holding an open assignment.
#[test]
fn system_json_new_fields() {
    let mut d = Daemon::new("cli-system-host");
    d.procs = Some(common::support::outside_peer());
    one_repo(&d, "alice", &["a1"]);
    d.host = Some("mac-studio".into());
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    // The fake's endpoint: `o.sock` in its user-data dir (unix), a pipe named after that dir (Windows).
    #[cfg(unix)]
    let want = d.fake.user_data_dir().join("o.sock");
    #[cfg(windows)]
    let want = std::path::PathBuf::from(format!(
        r"\\.\pipe\{}",
        d.fake
            .user_data_dir()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
    ));
    let t0 = Instant::now();
    let v = loop {
        let v = roundtrip!(
            SystemStatus<'_>,
            expect(&d, &fakes, &[], &["--json", "system"], 0)
        );
        if v["orca"]["socket"] == want.to_str().unwrap() || t0.elapsed() > Duration::from_secs(10) {
            break v;
        }
        expect(&d, &fakes, &[], &["orca", "read-now"], 0);
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(v["daemon"]["host"], "mac-studio", "{v}");
    assert_eq!(v["orca"]["socket"], want.to_str().unwrap(), "{v}");
    assert_eq!(v["orca"]["terminalsWithItems"], 0, "{v}");
}

/// footprint-soak R5.3: `--json system` passes `footprint` through unchanged (roundtrip).
#[test]
fn system_json_footprint() {
    let (d, fakes) = world("cli-system-footprint", &["a1"]);
    let t0 = Instant::now();
    let v = loop {
        let v = roundtrip!(
            SystemStatus<'_>,
            expect(&d, &fakes, &[], &["--json", "system"], 0)
        );
        if v["footprint"]["rssBytes"].is_u64() || t0.elapsed() > Duration::from_secs(10) {
            break v;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let f = &v["footprint"];
    assert!(f["rssBytes"].is_u64(), "{v}");
    assert_eq!(f["limits"]["cpuPpm"], 2000, "{f}");
    assert!(f["items"].is_u64() && f["coldScanMs"].is_u64(), "{f}");
}

/// R2-12 (PR #81 review F3): CI recorded green by the recorder (`System`, through `fake-gh`)
/// lets the human run `pr grant-merge` and `pr verdict approved` through the binary.
#[tokio::test(flavor = "current_thread")]
async fn grant_merge_and_approve_after_recorded_green() {
    use common::support::world::{agent, human, item};
    use common::support::{CI_FIRST, ci_item, gh_ok};
    let mut d = Daemon::new("cli-grant");
    d.procs = Some(common::support::outside_peer());
    let session = d.ci_world();
    d.gh(&gh_ok("green.json", 0));
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    d.ci_advance(&h, CI_FIRST).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while item(&h, &id).await["pr"]["ci"] != "green" {
        assert!(Instant::now() < deadline, "CI never recorded green");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).unwrap();
    expect(&d, &fakes, &[], &["pr", "grant-merge", &id], 0);
    expect(&d, &fakes, &[], &["pr", "verdict", &id, "approved"], 0);
    let pr = item(&h, &id).await["pr"].clone();
    assert_eq!(pr["verdict"], "approved", "{pr}");
    assert!(pr["permission"].is_number(), "{pr}");
}
