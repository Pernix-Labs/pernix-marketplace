//! Login bind through the binary with fake `gh` and `git` on a scratch `PATH` (R12, design
//! "Login resolution"): s2, s3, s4, `--login`, `gh` missing, bound repo, `logins set`.

mod common;

use std::path::{Path, PathBuf};

use common::support::world::{REPO, RepoRow, orca_world};
use common::support::{Daemon, outside_peer};
use common::{calls, expect, pernix, world};
use serde_json::Value;

const STATUS: &str = "auth status --hostname github.com --json hosts";
const API: &str = "api repos/acme/widget --jq .permissions.push";

/// `gh auth status` JSON: `(login, active)` in gh order.
fn hosts(accts: &[(&str, bool)]) -> String {
    let rows: Vec<Value> = accts
        .iter()
        .map(|(l, a)| serde_json::json!({"state": "success", "active": a, "host": "github.com", "login": l}))
        .collect();
    serde_json::json!({ "hosts": { "github.com": rows } }).to_string()
}

/// Writes `<fakes>/<prog>.script`: `<args>\t<exit>\t<stdout>` per rule.
fn script(fakes: &Path, prog: &str, rules: &[(String, i32, String)]) {
    let text = rules
        .iter()
        .map(|(a, c, o)| format!("{a}\t{c}\t{o}\n"))
        .collect::<Vec<_>>()
        .concat();
    std::fs::write(fakes.join(format!("{prog}.script")), text).unwrap();
}

fn git_get(clone: &Path, key: &str) -> String {
    format!("-C {} config --local --get {key}", clone.display())
}

/// A `calls.jsonl` line as `<prog> <args joined by spaces>`.
fn line(l: &Value) -> String {
    let args: Vec<&str> = l["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    format!("{} {}", l["prog"].as_str().unwrap(), args.join(" "))
}

fn token(login: &str) -> String {
    format!("fake-token-{login}")
}

/// Daemon over one unbound clone `r1` (`needs-login`); fakes dir with `gh` and `git`.
fn unbound(tag: &str) -> (Daemon, PathBuf, PathBuf) {
    let mut d = Daemon::new(tag);
    d.procs = Some(outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    orca_world(
        &d,
        &["a1"],
        &[RepoRow {
            id: REPO,
            path: &main,
            kind: "git",
        }],
    );
    d.start();
    let fakes = d.scratch.root.join("fakes");
    common::fakes(&fakes, &["gh", "git"]);
    (d, fakes, main)
}

fn row(d: &Daemon, fakes: &Path) -> Value {
    let v: Value = serde_json::from_str(&expect(d, fakes, &[], &["--json", "system"], 0)).unwrap();
    v["repos"][0].clone()
}

fn create(d: &Daemon, fakes: &Path, code: i32) {
    expect(
        d,
        fakes,
        &[],
        &[
            "item",
            "create",
            "--type",
            "one-off",
            "--title",
            "Joined",
            "--project",
            "proj",
            "--repo",
            REPO,
        ],
        code,
    );
}

/// Binds via `repo login r1`, asserts the printed login and that the repo joined the board.
fn bind_and_join(d: &Daemon, fakes: &Path, want: &str) {
    assert_eq!(row(d, fakes)["state"], "needs-login");
    let before = calls(fakes).len();
    let out = expect(d, fakes, &[], &["repo", "login", REPO], 0);
    assert_eq!(
        out,
        format!("{REPO}: bound to {want} (own logins: {want})\n")
    );
    assert!(calls(fakes).len() > before);
    let r = row(d, fakes);
    assert_eq!(r["login"], want, "{r}");
    assert_ne!(r["state"], "needs-login", "{r}");
    create(d, fakes, 0);
    let board: Value =
        serde_json::from_str(&expect(d, fakes, &[], &["--json", "item", "list"], 0)).unwrap();
    assert_eq!(board["entries"][0]["title"], "Joined", "{board}");
}

#[test]
fn s2_user_name_binds_and_repo_joins_board() {
    let (d, fakes, main) = unbound("cli-login-s2");
    script(
        &fakes,
        "gh",
        &[(STATUS.into(), 0, hosts(&[("alpha", true), ("beta", false)]))],
    );
    script(
        &fakes,
        "git",
        &[(git_get(&main, "user.name"), 0, "BETA".into())],
    );
    bind_and_join(&d, &fakes, "beta");
    let c = calls(&fakes);
    assert_eq!(line(&c[0]), format!("gh {STATUS}"));
    assert!(
        c.iter()
            .all(|l| l["prog"] != "gh" || l["args"][0] == "auth"),
        "no s3 after an s2 hit: {c:?}"
    );
    assert!(c.iter().all(|l| l["env"].get("GH_TOKEN").is_none()));
    assert!(
        c.iter()
            .filter(|l| l["prog"] == "gh")
            .all(|l| l["env"]["GH_PROMPT_DISABLED"] == "1")
    );
}

#[test]
fn s3_push_access_binds_token_only_on_gh_api() {
    let (d, fakes, main) = unbound("cli-login-s3");
    let user = |l: &str| format!("auth token --hostname github.com --user {l}");
    // Active alpha has no token, so s4 would pick alpha: beta proves s3 (first pusher).
    script(
        &fakes,
        "gh",
        &[
            (
                STATUS.into(),
                0,
                hosts(&[("alpha", true), ("beta", false), ("gamma", false)]),
            ),
            (user("alpha"), 1, String::new()),
            (user("beta"), 0, token("beta")),
            (user("gamma"), 0, token("gamma")),
            (API.into(), 0, "true".into()),
        ],
    );
    script(
        &fakes,
        "git",
        &[(
            git_get(&main, "remote.origin.url"),
            0,
            "git@github.com:acme/widget.git".into(),
        )],
    );
    let o = pernix(&d, &fakes, &["repo", "login", REPO], &[]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        format!("{REPO}: bound to beta (own logins: beta)\n")
    );
    let log = std::fs::read_to_string(fakes.join("calls.jsonl")).unwrap();
    for t in [token("beta"), token("gamma")] {
        for (name, bytes) in [("stdout", &o.stdout), ("stderr", &o.stderr)] {
            assert!(
                !String::from_utf8_lossy(bytes).contains(&t),
                "{t} on {name}"
            );
        }
        assert!(!log.contains(&t), "{t} in calls.jsonl");
    }
    let c = calls(&fakes);
    let api = c.iter().filter(|l| l["args"][0] == "api").count();
    assert_eq!(api, 2, "{c:?}");
    for l in &c {
        let is_api = l["prog"] == "gh" && l["args"][0] == "api";
        assert_eq!(l["env"].get("GH_TOKEN").is_some(), is_api, "{l}");
    }
    assert_eq!(row(&d, &fakes)["login"], "beta");
}

#[test]
fn s4_active_account_when_git_has_nothing() {
    let (d, fakes, _) = unbound("cli-login-s4");
    // No git rules: both reads exit 2 (unset). The active account is not first.
    script(
        &fakes,
        "gh",
        &[(STATUS.into(), 0, hosts(&[("beta", false), ("alpha", true)]))],
    );
    bind_and_join(&d, &fakes, "alpha");
    let lines: Vec<String> = calls(&fakes).iter().take(3).map(line).collect();
    assert_eq!(lines[0], format!("gh {STATUS}"));
    assert!(
        lines[1].ends_with(" config --local --get user.name"),
        "{lines:?}"
    );
    assert!(
        lines[2].ends_with(" config --local --get remote.origin.url"),
        "{lines:?}"
    );
}

/// `--timeout` covers daemon I/O only: gh calls slower than it still bind (DC6).
#[test]
fn slow_gh_outlasts_the_request_timeout() {
    let (d, fakes, _) = unbound("cli-login-slow");
    let accts = hosts(&[("alpha", true)]);
    script(
        &fakes,
        "gh",
        &[(STATUS.into(), 0, format!("{accts}\t1500"))],
    );
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--timeout", "1", "repo", "login", REPO],
        0,
    );
    assert_eq!(out, format!("{REPO}: bound to alpha (own logins: alpha)\n"));
    let out = expect(&d, &fakes, &[], &["--timeout", "1", "logins", "set"], 0);
    assert_eq!(out, "own logins: alpha\n");
}

#[test]
fn explicit_login_spawns_nothing() {
    let (d, fakes, _) = unbound("cli-login-explicit");
    let out = expect(
        &d,
        &fakes,
        &[],
        &["repo", "login", REPO, "--login", "Delta"],
        0,
    );
    assert_eq!(out, format!("{REPO}: bound to delta (own logins: delta)\n"));
    assert!(!fakes.join("calls.jsonl").exists());
    assert_eq!(row(&d, &fakes)["login"], "delta");
}

#[test]
fn gh_missing_exits_local_and_sends_nothing() {
    let (d, fakes, _) = unbound("cli-login-nogh");
    let only_git = d.scratch.root.join("only-git");
    common::fakes(&only_git, &["git"]);
    let o = pernix(&d, &only_git, &["repo", "login", REPO], &[]);
    assert_eq!(o.status.code(), Some(5));
    assert!(o.stdout.is_empty());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("--login"), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
    let o = pernix(&d, &only_git, &["logins", "set"], &[]);
    assert_eq!(o.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&o.stderr).contains("pernix logins set <login>"));
    // Daemon unchanged: still unbound, no own logins, the repo is off the board.
    let r = row(&d, &fakes);
    assert_eq!(r["state"], "needs-login", "{r}");
    assert!(r["login"].is_null(), "{r}");
    let v: Value =
        serde_json::from_str(&expect(&d, &fakes, &[], &["--json", "system"], 0)).unwrap();
    assert_eq!(v["sync"]["ownLogins"], serde_json::json!([]), "{v}");
    assert!(calls(&fakes).is_empty());
}

#[test]
fn bound_repo_prints_login_without_spawning() {
    let (d, fakes) = world("cli-login-bound", &["a1"]);
    common::fakes(&fakes, &["gh", "git"]);
    assert_eq!(
        expect(&d, &fakes, &[], &["repo", "login", REPO], 0),
        "bound: alice\n"
    );
    assert!(!fakes.join("calls.jsonl").exists());
}

#[test]
fn logins_set_with_and_without_args() {
    let (d, fakes) = world("cli-logins-set", &["a1"]);
    common::fakes(&fakes, &["gh", "git"]);
    assert_eq!(
        expect(&d, &fakes, &[], &["logins", "set", "Carol"], 0),
        "own logins: alice, carol\n"
    );
    assert!(!fakes.join("calls.jsonl").exists());

    script(
        &fakes,
        "gh",
        &[(STATUS.into(), 0, hosts(&[("delta", true), ("beta", false)]))],
    );
    assert_eq!(
        expect(&d, &fakes, &[], &["logins", "set"], 0),
        "own logins: alice, beta, delta\n"
    );
    let c = calls(&fakes);
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(line(&c[0]), format!("gh {STATUS}"));
}
