//! CI recorder end to end over the in-process daemon and the cargo-built `fake-gh` (R11.4):
//! recorded CI served and watchers woken, token only in the child env, a hung `gh` blocks
//! nothing and stop reaps it, system status rows, one log line per state change, failure
//! states, no route triggers a round, and `gh` never comes from `PATH`.

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use pernix_engine::Clock as _;
use pernix_engine::ci::gh::GhCli;
use serde_json::{Value, json};
#[cfg(unix)]
use support::Scratch;
use support::world::*;
use support::{CI_FIRST, Client, Daemon, GH_NO_LOGIN, ci_item, gh_ok};

const MIN: u64 = 60_000;
const TOKEN: &str = "fake-token-1";
/// Child-mode switch for the logged scenario (`ci_child`).
const CHILD_ENV: &str = "PNX_TEST_CI_CHILD";

/// Polls `f` for up to 10 s, 50 ms apart.
async fn until<F: AsyncFnMut() -> bool>(what: &str, mut f: F) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f().await {
        assert!(Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `ci` of repo row `r1` in `GET /api/system` (`Null` when absent).
async fn ci_row(c: &Client) -> Value {
    let v = ok(&c.get("/api/system").await);
    v["repos"][0].get("ci").cloned().unwrap_or(Value::Null)
}

async fn ci_state_is(c: &Client, state: &str) -> bool {
    ci_row(c).await["state"] == state
}

/// Started daemon over [`Daemon::ci_world`] with `fake-gh` rules `cfg`; human and agent clients.
fn started(tag: &str, cfg: Option<&str>) -> (Daemon, String) {
    let mut d = Daemon::new(tag);
    let session = d.ci_world();
    if let Some(cfg) = cfg {
        d.gh(cfg);
    }
    d.start();
    (d, session)
}

#[tokio::test(flavor = "current_thread")]
async fn recorded_ci_served_and_watcher_woken() {
    let (d, session) = started("ci-served", Some(&gh_ok("green.json", 0)));
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    let mut sse = Sse::open(&d, &session, None).await;
    sse.drain(SHORT).await;
    d.ci_advance(&h, CI_FIRST).await;
    until("ci recorded", async || {
        item(&h, &id).await["pr"]["ci"] == "green"
    })
    .await;
    let pr = item(&h, &id).await["pr"].clone();
    assert_eq!(
        pr["runUrl"], "https://github.com/o/r/actions/runs/1",
        "{pr}"
    );
    let checks: Vec<(&str, &str)> = pr["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .map(|c| (c["name"].as_str().unwrap(), c["state"].as_str().unwrap()))
        .collect();
    assert_eq!(checks, [("build", "pass"), ("ci/lint", "pass")], "{pr}");
    let evs = sse.drain(SHORT).await;
    assert!(
        evs.iter()
            .any(|(_, v)| v["channel"] == "system" && v.to_string().contains(&id)),
        "no system event for {id}: {evs:?}"
    );
}

/// CI port whose first round panics; later rounds go to `inner` (F11).
struct PanicsOnce {
    inner: Arc<dyn pernix_engine::ci::GitHub>,
    fired: std::sync::atomic::AtomicBool,
}

impl pernix_engine::ci::GitHub for PanicsOnce {
    fn round(
        &self,
        login: &str,
        body: &[u8],
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Vec<u8>, pernix_engine::ci::Fail> {
        if !self.fired.swap(true, std::sync::atomic::Ordering::SeqCst) {
            panic!("test: CI port panics");
        }
        self.inner.round(login, body, cancel)
    }
}

/// G3: a panicking round shows bad-output, sync goes on, and the lane self-heals: a later round
/// records CI.
#[tokio::test(flavor = "current_thread")]
async fn ci_panic_never_stops_sync() {
    let mut d = Daemon::new("ci-panic");
    let session = d.ci_world();
    d.gh(&gh_ok("green.json", 0));
    d.github = Arc::new(PanicsOnce {
        inner: Arc::clone(&d.github),
        fired: false.into(),
    });
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    d.ci_advance(&h, CI_FIRST).await;
    until("panicked round folded", async || {
        ci_state_is(&h, "bad-output").await
    })
    .await;
    // The world forbids pushes (`local-commits-only`): commits and fetch folds show the scheduler.
    let sync = async || ok(&h.get("/api/system").await)["sync"].clone();
    let before = sync().await;
    create(&h, "after-panic", "task", "After").await;
    // Past the first backoff rung: the lane is still alive and the next round records.
    d.ci_advance(&h, 2 * MIN).await;
    until("ci recorded after the panic", async || {
        item(&h, &id).await["pr"]["ci"] == "green"
    })
    .await;
    d.ci_advance(&h, 30 * MIN).await;
    until("committed and fetched after the panic", async || {
        let s = sync().await;
        s["commitsWaiting"].as_u64() > before["commitsWaiting"].as_u64()
            && s["lastFetch"].as_i64() > before["lastFetch"].as_i64()
    })
    .await;
    ok(&h.get("/healthz").await);
}

/// fake-gh children of this process whose argv holds `needle`.
#[cfg(unix)]
fn fake_gh_pids(needle: &str) -> Vec<u32> {
    let o = std::process::Command::new("ps")
        .args(["-A", "-o", "pid=,ppid=,args="])
        .output()
        .expect("ps");
    let me = std::process::id().to_string();
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (pid, ppid) = (f.next()?, f.next()?);
            let args = f.collect::<Vec<_>>().join(" ");
            (ppid == me && args.contains("fake-gh") && args.contains(needle))
                .then(|| pid.parse().ok())?
        })
        .collect()
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn gh_hang_blocks_nothing_and_stop_reaps() {
    let (mut d, session) = started("ci-hang", Some(&gh_ok("green.json", 60_000)));
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    let before = item(&h, &id).await["pr"].clone();
    d.ci_advance(&h, CI_FIRST).await;
    until("query child running", async || {
        d.gh_calls().iter().any(|c| c.starts_with("api graphql"))
    })
    .await;
    let pids = fake_gh_pids("api graphql");
    assert!(!pids.is_empty(), "hung fake-gh not found");

    let budget = Duration::from_secs(1);
    let t = Instant::now();
    assert_eq!(item(&h, &id).await["pr"], before);
    assert!(t.elapsed() < budget, "item read {:?}", t.elapsed());
    let t = Instant::now();
    ok(&h.get("/api/board").await);
    assert!(t.elapsed() < budget, "board read {:?}", t.elapsed());
    let t = Instant::now();
    create(&h, "c2", "task", "While gh hangs").await;
    assert!(t.elapsed() < budget, "command {:?}", t.elapsed());

    let t = Instant::now();
    d.stop();
    assert!(
        t.elapsed() < support::world::SHORT * 10,
        "stop {:?}",
        t.elapsed()
    );
    for p in pids {
        assert!(
            !support::Svc::alive(p),
            "fake-gh {p} still alive after stop"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn system_status_ci_rows() {
    let (d, session) = started("ci-system", Some(&gh_ok("green.json", 0)));
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    assert_eq!(
        ci_row(&h).await,
        Value::Null,
        "no eligible item: no ci status"
    );
    let id = ci_item(&h, &a).await;
    d.ci_advance(&h, CI_FIRST).await;
    until("polled", async || ci_row(&h).await["lastOk"].is_i64()).await;
    let ci = ci_row(&h).await;
    let now = d.clock.now().0;
    assert_eq!(ci["state"], "polling", "{ci}");
    assert_eq!(ci["items"], 1, "{ci}");
    assert_eq!(ci["headMismatch"], 0, "{ci}");
    assert_eq!(ci["lastOk"], now, "{ci}");
    assert!(ci["next"].as_i64().is_some_and(|n| n > now), "{ci}");
    assert!(ci["command"].is_null(), "{ci}");
    assert_eq!(item(&h, &id).await["pr"]["ci"], "green");
}

#[tokio::test(flavor = "current_thread")]
async fn auth_failed_status() {
    let mut d = Daemon::new("ci-auth");
    let session = d.ci_world();
    d.gh(GH_NO_LOGIN);
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    let before = item(&h, &id).await["pr"].clone();
    d.ci_advance(&h, CI_FIRST).await;
    until("auth-failed", async || ci_state_is(&h, "auth-failed").await).await;
    let ci = ci_row(&h).await;
    assert!(ci["command"].is_null(), "one failure may pass: {ci}");
    assert!(ci["lastOk"].is_null(), "{ci}");
    for _ in 0..2 {
        let calls = d.gh_calls().len();
        d.ci_advance(&h, MIN).await;
        until("next failed round", async || d.gh_calls().len() > calls).await;
        // The next advance is a sync: it waits for the round this one started.
        until("round folded", async || {
            ci_row(&h).await["next"].as_i64() > Some(d.clock.now().0)
        })
        .await;
    }
    let ci = ci_row(&h).await;
    assert_eq!(ci["state"], "auth-failed", "{ci}");
    assert_eq!(ci["command"], "gh auth login --hostname github.com", "{ci}");
    assert_eq!(item(&h, &id).await["pr"], before, "R5.6");
}

#[tokio::test(flavor = "current_thread")]
async fn gh_missing_status() {
    let mut d = Daemon::new("ci-missing");
    let session = d.ci_world();
    d.github = Arc::new(GhCli::new(
        Some(d.scratch.root.join("no-such-gh")),
        &d.scratch.git_env(),
    ));
    d.start();
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    let before = item(&h, &id).await["pr"].clone();
    d.ci_advance(&h, CI_FIRST).await;
    until("gh-missing", async || ci_state_is(&h, "gh-missing").await).await;
    assert_eq!(ci_row(&h).await["command"], "install gh 2.40 or later");
    assert_eq!(item(&h, &id).await["pr"], before, "R5.6");
}

#[tokio::test(flavor = "current_thread")]
async fn malformed_output_is_status_not_panic() {
    let (d, session) = started("ci-garbage", Some(&gh_ok("garbage.json", 0)));
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    let before = item(&h, &id).await["pr"].clone();
    d.ci_advance(&h, CI_FIRST).await;
    until("bad-output", async || ci_state_is(&h, "bad-output").await).await;
    assert_eq!(item(&h, &id).await["pr"], before, "nothing recorded");
    ok(&h.get("/healthz").await);
}

/// Every route on both listeners, as a human (UI) and a claimed agent (CLI; every CLI command
/// is one of these routes), with an eligible item not yet due: no `gh` call, no record (R7.3).
#[tokio::test(flavor = "current_thread")]
async fn no_route_or_command_triggers_recorder() {
    use pernix_api::{On, ROUTES};
    let (d, session) = started("ci-routes", None);
    let origin = format!("http://{}", d.running.as_ref().expect("up").ui_addr);
    let (h, a) = (
        human(&d, &session).header("origin", &origin),
        agent(&d, "a1"),
    );
    let id = ci_item(&h, &a).await;
    let before = item(&h, &id).await["pr"].clone();
    for c in [&h, &a] {
        let e = err(
            &cmd(
                c,
                &id,
                "ci",
                &json!({"kind": "record-ci", "head": support::CI_HEAD,
            "ci": "green", "checks": null, "runUrl": null}),
            )
            .await,
            403,
        );
        assert!(e["detail"]["rule"]["actor-not-allowed"].is_object(), "{e}");
    }
    for row in ROUTES {
        if row.path == "/api/daemon/stop" || row.path == "/api/events" {
            continue;
        }
        let path = row
            .path
            .replace("{id}", &id)
            .replace("{th}", "th_0000000000000000")
            .replace("{at}", "at_0000000000000000");
        for (client, on) in [(&h, row.on != On::Cli), (&a, row.on != On::Ui)] {
            if !on {
                continue;
            }
            let client = client.clone().header("content-type", "application/json");
            let send = client.send(row.method, &path, Bytes::from_static(b"{}"));
            tokio::time::timeout(Duration::from_secs(2), send)
                .await
                .unwrap_or_else(|_| panic!("{} {path}: no answer", row.method));
        }
    }
    tokio::time::sleep(SHORT).await;
    assert_eq!(d.gh_calls(), Vec::<String>::new());
    assert_eq!(item(&h, &id).await["pr"], before);
}

/// Logged scenario, run by [`child_run`] with `--nocapture` so the daemon log is its stderr:
/// two failed token reads, then a successful round with token `fake-token-1`.
#[tokio::test(flavor = "current_thread")]
async fn ci_child() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    let (mut d, session) = started("ci-child-d", Some(GH_NO_LOGIN));
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    d.ci_advance(&h, CI_FIRST).await;
    until("auth-failed", async || ci_state_is(&h, "auth-failed").await).await;
    // `repo sync` (in `ci_advance`) reads now despite the auth backoff (R5-1).
    d.ci_advance(&h, 40 * MIN).await;
    until("second failed round folded", async || {
        d.gh_calls().len() == 2 && ci_state_is(&h, "auth-failed").await
    })
    .await;
    d.gh(&gh_ok("green.json", 0));
    d.ci_advance(&h, 40 * MIN).await;
    until("recorded", async || {
        item(&h, &id).await["pr"]["ci"] == "green"
    })
    .await;
    assert!(ci_state_is(&h, "polling").await);

    // R2.2 / R11.4: the token is in no argv, status, item view or data file.
    let calls = d.gh_calls();
    assert_eq!(calls.len(), 4, "{calls:?}");
    assert!(calls.iter().all(|c| !c.contains(TOKEN)), "{calls:?}");
    let log = std::fs::read_to_string(d.gh_dir.join("fake-gh.log")).expect("gh log");
    assert!(
        log.contains("\tGH_TOKEN=yes\t"),
        "query child had no GH_TOKEN: {log}"
    );
    assert!(!text(&h.get("/api/system").await).contains(TOKEN));
    assert!(!text(&h.get(&format!("/api/items/{id}")).await).contains(TOKEN));
    d.stop();
    let mut stack = vec![d.data.clone()];
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).expect("data dir").flatten() {
            let path = e.path();
            if e.file_type().expect("file type").is_dir() {
                stack.push(path);
            } else if let Ok(b) = std::fs::read(&path) {
                assert!(
                    !String::from_utf8_lossy(&b).contains(TOKEN),
                    "token in {}",
                    path.display()
                );
            }
        }
    }
}

#[cfg(unix)]
struct ChildRun {
    out: String,
    path_gh_ran: bool,
}

/// Runs `ci_child` once per test binary in a child process whose `PATH` starts with a `gh` stub
/// that writes a marker (the workspace denies `unsafe`, so the own env stays untouched).
#[cfg(unix)]
fn child_run() -> &'static ChildRun {
    static RUN: std::sync::OnceLock<ChildRun> = std::sync::OnceLock::new();
    RUN.get_or_init(|| {
        use std::os::unix::fs::PermissionsExt;
        let s = Scratch::new("ci-child");
        let bin = s.root.join("gh-stub");
        std::fs::create_dir_all(&bin).expect("stub dir");
        let marker = s.root.join("path-gh-ran");
        let target = marker.to_str().expect("utf-8 marker path");
        assert!(
            !target.contains('\''),
            "marker path must not contain a quote"
        );
        let stub = bin.join("gh");
        std::fs::write(&stub, format!("#!/bin/sh\necho ran > '{target}'\nexit 1\n")).expect("stub");
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )))
        .expect("PATH");
        let mut child = std::process::Command::new(std::env::current_exe().expect("test exe"));
        child
            .args(["ci_child", "--exact", "--nocapture", "--test-threads=1"])
            .env("PATH", &path)
            .env(CHILD_ENV, "1")
            .env_remove("CLAUDE_CONFIG_DIR");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("ORCA_") {
                child.env_remove(k);
            }
        }
        let o = child.output().expect("child test");
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.status.success(), "ci_child: {out}");
        assert!(out.contains("1 passed"), "ci_child did not run: {out}");
        ChildRun {
            out,
            path_gh_ran: marker.exists(),
        }
    })
}

#[cfg(unix)]
#[test]
fn ci_log_once_per_state_change() {
    let lines: Vec<&str> = child_run()
        .out
        .lines()
        .filter(|l| l.starts_with("pernixd: ci "))
        .collect();
    assert_eq!(
        lines,
        ["pernixd: ci r1 auth-failed", "pernixd: ci r1 polling"],
        "{}",
        child_run().out
    );
}

#[cfg(unix)]
#[test]
fn token_absent_from_log_status_history() {
    let run = child_run();
    assert!(!run.out.contains(TOKEN), "token in daemon log: {}", run.out);
}

/// R11.2 tripwire: in-process daemons use the injected fake-gh even with a `gh` first on `PATH`;
/// spawned `pernixd` (`Proc`) and the service world (`Svc`) pass `--gh <fake-gh>`.
#[cfg(unix)]
#[test]
fn gh_never_resolved_from_path() {
    assert!(!child_run().path_gh_ran, "recorder ran gh from PATH");

    let gh = support::fake_gh_exe();
    let svc = support::Svc::new("ci-trip-svc");
    let extra = std::fs::read_to_string(svc.fake.join("extra-args")).expect("extra-args");
    assert!(
        extra.contains(&format!("--gh\n{}\n", gh.display())),
        "{extra}"
    );

    let s = Scratch::new("ci-trip-proc");
    let mut p = support::Proc::spawn(&s, &s.root.join("data"), &[]);
    p.wait_up();
    let o = std::process::Command::new("ps")
        .args(["-o", "args=", "-p", &p.pid().to_string()])
        .output()
        .expect("ps");
    let args = String::from_utf8_lossy(&o.stdout);
    assert!(
        args.contains(&format!("--gh {}", gh.display())),
        "pernixd argv: {args}"
    );
}

/// R2-12 (PR #81 review F3): CI recorded green by the recorder (`System`, through `fake-gh`)
/// lets the human grant merge permission and record verdict `approved` over HTTP.
#[tokio::test(flavor = "current_thread")]
async fn grant_merge_and_approve_after_recorded_green() {
    let (d, session) = started("ci-grant", Some(&gh_ok("green.json", 0)));
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    d.ci_advance(&h, CI_FIRST).await;
    until("ci recorded", async || {
        item(&h, &id).await["pr"]["ci"] == "green"
    })
    .await;
    ok(&cmd(&h, &id, "gm", &json!({"kind": "grant-merge"})).await);
    let approve = json!({"kind": "record-verdict", "verdict": "approved"});
    ok(&cmd(&h, &id, "ap", &approve).await);
    let pr = item(&h, &id).await["pr"].clone();
    assert_eq!(pr["verdict"], "approved", "{pr}");
    assert!(pr["permission"].is_number(), "{pr}");
}

/// it_80e0f27af1: a PR with no check run in a repo with a pull request workflow stays pending
/// past 10 min (PR #158: checks that never start, or start late, are not a green).
#[tokio::test(flavor = "current_thread")]
async fn zero_checks_in_repo_with_ci_stay_pending() {
    let (d, session) = started("ci-zero", Some(&gh_ok("zero-checks.json", 0)));
    let (h, a) = (human(&d, &session), agent(&d, "a1"));
    let id = ci_item(&h, &a).await;
    for ms in [CI_FIRST, 11 * MIN] {
        d.ci_advance(&h, ms).await;
        let now = d.clock.now().0;
        until("polled", async || ci_row(&h).await["lastOk"] == now).await;
    }
    let pr = item(&h, &id).await["pr"].clone();
    assert_eq!(pr["ci"], "pending", "{pr}");
}
