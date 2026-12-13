//! Login bind through the binary with fake `gh` and `git` on a scratch `PATH` (R12, design
//! "Login resolution"): s2, s3, s4, `--login`, `gh` missing, bound repo, `logins set`.

mod common;

use std::path::{Path, PathBuf};

use common::support::held::{HeldRemote, uploadpack};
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
    unbound_with(tag, |_, _| {})
}

/// [`unbound`] with `prep` on the clone before the daemon starts.
fn unbound_with(tag: &str, prep: impl FnOnce(&Daemon, &Path)) -> (Daemon, PathBuf, PathBuf) {
    let mut d = Daemon::new(tag);
    d.procs = Some(outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    prep(&d, &main);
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
    common::wait_repo(&d, &fakes, REPO);
    (d, fakes, main)
}

fn row(d: &Daemon, fakes: &Path) -> Value {
    let v: Value = serde_json::from_str(&expect(d, fakes, &[], &["--json", "system"], 0)).unwrap();
    v["repos"][0].clone()
}

/// `repo login` text: the bound login, then the clone's machine and the command that changes it (R5.6).
fn bound(d: &Daemon, fakes: &Path, login: &str) -> String {
    let m = row(d, fakes)["machine"].as_str().unwrap().to_owned();
    format!(
        "{REPO}: bound to {login} (own logins: {login})\nmachine {m} (change: pernix repo login {REPO} --login {login} --machine <name>)\n"
    )
}

/// Binds via `repo login r1`, asserts the printed login and that the repo joined the board.
fn bind_and_join(d: &Daemon, fakes: &Path, want: &str) {
    assert_eq!(row(d, fakes)["state"], "needs-login");
    let before = calls(fakes).len();
    let out = expect(d, fakes, &[], &["repo", "login", REPO], 0);
    assert_eq!(out, bound(d, fakes, want));
    assert!(calls(fakes).len() > before);
    let r = row(d, fakes);
    assert_eq!(r["login"], want, "{r}");
    assert_ne!(r["state"], "needs-login", "{r}");
    common::expect_fetched(
        d,
        fakes,
        &[
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "Joined",
            "--project",
            "proj",
            "--repo",
            REPO,
        ],
    );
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

/// The repo's Orca name works like its id (2026-12-04 ruling); the answer names the id.
#[test]
fn repo_name_binds_like_the_id() {
    let (d, fakes, main) = unbound("cli-login-name");
    script(
        &fakes,
        "gh",
        &[(STATUS.into(), 0, hosts(&[("alpha", true)]))],
    );
    script(
        &fakes,
        "git",
        &[(git_get(&main, "user.name"), 0, "alpha".into())],
    );
    let o = pernix(&d, &fakes, &["repo", "login", "nope"], &[]);
    assert_eq!(o.status.code(), Some(16), "{o:?}");
    let out = expect(&d, &fakes, &[], &["repo", "login", "repo-1"], 0);
    assert_eq!(out, bound(&d, &fakes, "alpha"));
    assert_eq!(row(&d, &fakes)["login"], "alpha");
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
        bound(&d, &fakes, "beta")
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
    // The budget still holds real daemon work (first-bind git bootstrap, repo reopen), which took
    // over 1 s on loaded CI. Only gh > budget matters, so gh's delay follows the budget.
    const SECS: u64 = 5;
    let t = SECS.to_string();
    let (d, fakes, _) = unbound("cli-login-slow");
    let accts = hosts(&[("alpha", true)]);
    script(
        &fakes,
        "gh",
        &[(STATUS.into(), 0, format!("{accts}\t{}", SECS * 1000 + 500))],
    );
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--timeout", &t, "repo", "login", REPO],
        0,
    );
    assert_eq!(out, bound(&d, &fakes, "alpha"));
    let out = expect(&d, &fakes, &[], &["--timeout", &t, "logins", "set"], 0);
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
    assert_eq!(out, bound(&d, &fakes, "delta"));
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
        bound(&d, &fakes, "alice")
    );
    assert!(!fakes.join("calls.jsonl").exists());
    // `--json`: the daemon's `LoginBound` body, never text (R14.1).
    let out = expect(&d, &fakes, &[], &["--json", "repo", "login", REPO], 0);
    let v = roundtrip!(pernix_model::wire::LoginBound<'_>, out);
    assert_eq!(v["login"], "alice", "{v}");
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

/// One `--timeout` budget for daemon I/O before and after a gh call (DC6 re-arm with the
/// remaining budget): healthz and the command each take 0.7 s against `--timeout 1`, so only the
/// sum is over. Exit 3, stdout empty, gh still ran. Stub listener: unix only.
#[cfg(unix)]
#[test]
fn daemon_io_around_gh_shares_one_timeout() {
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::time::Duration;

    let s = common::support::Scratch::new("cli-login-rearm");
    let data = s.root.join("data");
    std::fs::create_dir_all(data.join("run")).unwrap();
    std::fs::write(data.join("cli.token"), "a".repeat(64)).unwrap();
    let l = std::os::unix::net::UnixListener::bind(data.join("run").join("pernixd.sock")).unwrap();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = std::sync::Arc::clone(&seen);
    std::thread::spawn(move || {
        let (c, _) = l.accept().unwrap();
        let mut w = c.try_clone().unwrap();
        let mut r = BufReader::new(c);
        loop {
            let mut first = String::new();
            if r.read_line(&mut first).unwrap_or(0) == 0 {
                return;
            }
            let mut len = 0;
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                if h == "\r\n" {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            r.read_exact(&mut vec![0; len]).unwrap();
            log.lock().unwrap().push(first.trim_end().to_owned());
            std::thread::sleep(Duration::from_millis(700));
            let body = if first.starts_with("GET /healthz ") {
                serde_json::to_vec(&pernix_model::wire::Health {
                    app: "pernix",
                    version: "0.0.0",
                    protocol: pernix_api::PROTOCOL,
                    pid: 1,
                    boot: 7,
                    ui: pernix_model::wire::UiState::Ok,
                })
                .unwrap()
            } else {
                b"{}".to_vec()
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
                body.len()
            );
            if w.write_all(&[head.into_bytes(), body].concat()).is_err() {
                return;
            }
        }
    });
    let fakes = s.root.join("fakes");
    common::fakes(&fakes, &["gh", "git"]);
    script(
        &fakes,
        "gh",
        &[(STATUS.into(), 0, hosts(&[("alpha", true)]))],
    );
    let o = common::run_pernix(
        &data,
        &s.root.join("home"),
        &fakes,
        &["--timeout", "1", "logins", "set"],
        &[],
        b"",
    );
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(3), "{err}");
    assert!(o.stdout.is_empty());
    assert!(err.contains("no answer within 1s"), "{err}");
    assert_eq!(line(&calls(&fakes)[0]), format!("gh {STATUS}"));
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen[1].starts_with("PUT /api/logins "), "{seen:?}");
}

/// R5.6, R5.12: bind prints the default name; `--machine` sets it on an unbound and on a bound
/// clone; an invalid name is a 400 (exit 15) and leaves `pernix.machine` untouched.
#[test]
fn machine_default_set_and_refused() {
    let (d, fakes, main) = unbound("cli-login-machine");
    let cfg = |clone: &Path| {
        d.scratch
            .ok(clone, &["config", "--local", "pernix.machine"])
            .trim()
            .to_owned()
    };
    let out = expect(
        &d,
        &fakes,
        &[],
        &["repo", "login", REPO, "--login", "delta"],
        0,
    );
    let default = cfg(&main);
    assert!(
        out.contains(&format!("\nmachine {default} (change: pernix repo login {REPO} --login delta --machine <name>)\n")),
        "{out}"
    );
    for bad in ["has space", "a/b", "a\\b", "", ".lead", "é"] {
        let o = pernix(
            &d,
            &fakes,
            &["repo", "login", REPO, "--login", "delta", "--machine", bad],
            &[],
        );
        assert_eq!(o.status.code(), Some(15), "{bad:?}");
        assert!(
            String::from_utf8_lossy(&o.stderr).starts_with("bad-request"),
            "{bad:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert_eq!(cfg(&main), default, "{bad:?}");
    }
    // Bound clone: later writes carry the new name.
    let out = expect(
        &d,
        &fakes,
        &[],
        &[
            "repo",
            "login",
            REPO,
            "--login",
            "delta",
            "--machine",
            "linux-09bc",
        ],
        0,
    );
    assert!(out.contains("\nmachine linux-09bc "), "{out}");
    assert_eq!(cfg(&main), "linux-09bc");
    assert_eq!(row(&d, &fakes)["machine"], "linux-09bc");
    assert!(!fakes.join("calls.jsonl").exists());

    // Unbound clone: `--machine` applies at bind, the default never shows.
    let (d, fakes, main) = unbound("cli-login-machine-first");
    let out = expect(
        &d,
        &fakes,
        &[],
        &[
            "repo",
            "login",
            REPO,
            "--login",
            "delta",
            "--machine",
            "mac-7f3a",
        ],
        0,
    );
    assert!(out.contains("\nmachine mac-7f3a "), "{out}");
    assert_eq!(
        d.scratch
            .ok(&main, &["config", "--local", "pernix.machine"])
            .trim(),
        "mac-7f3a"
    );
}

/// it_3dbec91758: `repo login` answers while the first fetch runs; the next commands on that repo
/// say it is still opening (exit 18), and work once the fetch folded.
#[tokio::test(flavor = "current_thread")]
async fn commands_right_after_login_say_the_repo_is_opening() {
    let mut d = Daemon::new("login-opening");
    d.procs = Some(outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    let docs = common::migrate_fixtures().join("beta/docs");
    common::copy_tree(&docs, &main.join("docs"), &d.scratch.root);
    uploadpack(&main);
    let row = RepoRow {
        id: REPO,
        path: &main,
        kind: "git",
    };
    orca_world(&d, &[], &[row]);
    let remote = HeldRemote::new(&bare).await;
    d.start();
    let fakes = d.scratch.root.join("fakes");
    common::fakes(&fakes, &["gh", "git"]);
    common::wait_repo(&d, &fakes, REPO);
    expect(
        &d,
        &fakes,
        &[],
        &["repo", "login", REPO, "--login", "alice"],
        0,
    );
    let held = remote.started().await;

    let push = ["repo", "push", REPO, "off"];
    let migrate = ["migrate", main.to_str().unwrap(), "--dry-run"];
    for args in [&push[..], &migrate, &["repo", "sync", REPO]] {
        let o = pernix(&d, &fakes, args, &[]);
        assert_eq!(o.status.code(), Some(18), "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&o.stderr),
            format!(
                "unavailable: repo {REPO}: first fetch pending (still opening, retry in a moment)\n"
            ),
            "{args:?}"
        );
    }

    held.release();
    common::expect_fetched(&d, &fakes, &push);
    expect(&d, &fakes, &[], &migrate, 0);
}

/// it_dd45ee26dc: a repo closed for another reason names it and the next step, not
/// `unavailable: unavailable`; the exit code stays 18.
#[test]
fn closed_repo_names_why_and_the_next_step() {
    let (d, fakes, _main) = unbound("cli-closed-reason");
    let o = pernix(&d, &fakes, &["repo", "push", REPO, "off"], &[]);
    assert_eq!(o.status.code(), Some(18));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        format!(
            "unavailable: repo {REPO}: needs a login: run `pernix repo login {REPO} --login <login>`\n"
        )
    );
}

/// it_dd45ee26dc: `migrate` on a repo that needs a login names why and the next step; exit 18.
#[test]
fn migrate_on_a_closed_repo_names_why_and_the_next_step() {
    // `migrate` reads `docs/specs` before it asks the daemon; git keeps no empty dir, so `prep` makes it.
    let (d, fakes, main) = unbound_with("cli-closed-migrate", |_, main| {
        std::fs::create_dir_all(main.join("docs/specs")).unwrap();
    });
    let p = main.display().to_string();
    let o = pernix(&d, &fakes, &["migrate", &p, "--dry-run"], &[]);
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        format!(
            "unavailable: repo {p}: needs a login: run `pernix repo login {REPO} --login <login>`\n"
        )
    );
    assert_eq!(o.status.code(), Some(18));
}

/// it_dd45ee26dc: a repo that cannot be read names the store error and what to do; exit 18.
/// A `pernix` branch without `pernix.toml` at its root is refused at open (`ForeignBranch`).
#[test]
fn unreadable_repo_names_why_and_the_next_step() {
    let (d, fakes, main) = unbound_with("cli-unreadable", |d, main| {
        d.scratch
            .ok(main, &["config", "--local", "pernix.user", "alice"]);
        d.scratch.ok(main, &["branch", "pernix"]);
        std::fs::create_dir_all(main.join("docs/specs")).unwrap();
    });
    let why = format!(
        "cannot be read: branch pernix has no pernix.toml at its root — if it holds a board, restore pernix.toml from its history and commit it there, else rename that branch, then run `pernix repo login {REPO} --login <login>`"
    );
    let o = pernix(&d, &fakes, &["repo", "push", REPO, "off"], &[]);
    assert_eq!(o.status.code(), Some(18));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        format!("unavailable: repo {REPO}: {why}\n")
    );
    let p = main.display().to_string();
    let o = pernix(&d, &fakes, &["migrate", &p, "--dry-run"], &[]);
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        format!("unavailable: repo {p}: {why}\n")
    );
    assert_eq!(o.status.code(), Some(18));
    // The login is the step that reopens it: it answers with the same text while the branch is
    // still foreign, and the rename alone leaves the repo closed.
    let o = pernix(
        &d,
        &fakes,
        &["repo", "login", REPO, "--login", "alice"],
        &[],
    );
    assert_eq!(o.status.code(), Some(11));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        format!("store: repo {REPO}: {why}\n")
    );
    d.scratch.ok(&main, &["branch", "-m", "pernix", "moved"]);
    let o = pernix(&d, &fakes, &["repo", "push", REPO, "off"], &[]);
    assert_eq!(o.status.code(), Some(18));
    // Following the advice: the login reopens the repo, and the push then works.
    expect(
        &d,
        &fakes,
        &[],
        &["repo", "login", REPO, "--login", "alice"],
        0,
    );
    common::expect_fetched(&d, &fakes, &["repo", "push", REPO, "off"]);
}

/// it_dd45ee26dc: a bad `pernix.user` in the clone outlives any `repo login`, so the text names
/// the git config step first; following it opens the repo.
#[test]
fn bad_pernix_user_names_the_config_step() {
    let (d, fakes, main) = unbound_with("cli-bad-user", |d, main| {
        d.scratch
            .ok(main, &["config", "--local", "pernix.user", "bad user"]);
    });
    let why = format!(
        "repo {REPO}: cannot be read: invalid GitHub login \"bad user\" — run `git config --local --replace-all pernix.user <login>` in this repo, then run `pernix repo login {REPO} --login <login>`\n"
    );
    let push = ["repo", "push", REPO, "off"];
    let login = ["repo", "login", REPO, "--login", "alice"];
    for (args, code, kind) in [(&push[..], 18, "unavailable"), (&login, 11, "store")] {
        let o = pernix(&d, &fakes, args, &[]);
        assert_eq!(o.status.code(), Some(code));
        assert_eq!(String::from_utf8_lossy(&o.stderr), format!("{kind}: {why}"));
    }
    let fix = ["config", "--local", "--replace-all", "pernix.user", "alice"];
    d.scratch.ok(&main, &fix);
    expect(&d, &fakes, &[], &login, 0);
    common::expect_fetched(&d, &fakes, &push);
}

/// The data worktree of the clone at `main`: the checkout of branch `pernix`.
fn data_worktree(d: &Daemon, main: &Path) -> PathBuf {
    let list = d.scratch.ok(main, &["worktree", "list", "--porcelain"]);
    let mut path = None;
    for line in list.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            path = Some(PathBuf::from(p));
        } else if line == "branch refs/heads/pernix" {
            return path.expect("worktree line before branch");
        }
    }
    panic!("no data worktree in {list}");
}

/// it_dd45ee26dc: a repo whose data is written by a newer pernix (schema 2) is named as such:
/// `migrate` refuses it with the upgrade, exit 11 as before.
#[test]
fn newer_schema_repo_names_the_upgrade() {
    let (mut d, fakes, main) = unbound_with("cli-newer-schema", |d, main| {
        d.scratch
            .ok(main, &["config", "--local", "pernix.user", "alice"]);
        common::copy_tree(
            &common::migrate_fixtures().join("alpha/docs"),
            &main.join("docs"),
            &d.scratch.root,
        );
    });
    // The first fetch makes the data branch: wait for it with a write, then commit a schema 2
    // marker while the daemon is down.
    common::expect_fetched(
        &d,
        &fakes,
        &[
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "Before",
            "--project",
            "proj",
            "--repo",
            REPO,
        ],
    );
    d.stop();
    let data = data_worktree(&d, &main);
    std::fs::write(data.join("pernix.toml"), "schema = 2\n").unwrap();
    d.scratch.ok(&data, &["commit", "-am", "schema 2"]);
    d.start();
    common::wait_repo(&d, &fakes, REPO);
    let p = main.display().to_string();
    let o = pernix(&d, &fakes, &["migrate", &p, "--dry-run"], &[]);
    assert!(
        String::from_utf8_lossy(&o.stderr).ends_with(
            "store: pernix.toml schema 2 is newer than supported 1 — upgrade pernix, reads continue\n"
        ),
        "{o:?}"
    );
    assert_eq!(o.status.code(), Some(11));
}
