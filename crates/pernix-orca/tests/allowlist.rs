//! R3.2, R3.5: one scripted session through every tier and fallback on the recorded 1.4.259
//! fixtures. The fake runtime saw only table methods and params, the fake CLI only table argv,
//! and nothing takes or acknowledges mail.

mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path as FsPath, PathBuf};
use std::time::Duration;

use pernix_orca::fake::FakeRuntime;
use pernix_orca::{CliEnv, Config, Method, OrcaState, Reader, Timeouts};
use serde_json::Value;

const S: u64 = 1_000;

fn recorded(name: &str) -> PathBuf {
    support::fixtures_dir().join("1.4.259").join(name)
}

fn json(path: &FsPath) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// Ticks driven by `next_due` until `until`, forcing a read every `force` ms.
fn run(r: &mut Reader, mut now: u64, until: u64, force: u64) -> u64 {
    let mut forced = now;
    while now < until {
        if now >= forced + force {
            r.read_now(now);
            forced = now;
        }
        now = r.next_due(now).max(now + 1).min(until);
        r.tick(now);
    }
    now
}

/// Fake CLI rules: every recorded argv, the run-list cursor page, then `extra`.
fn write_cfg(cli: &FsPath, end_page: &FsPath, extra: &[&str]) {
    let manifest = json(&recorded("manifest.json"));
    let mut cfg: Vec<String> = manifest["cli"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, argv)| {
            let argv = argv.as_str().unwrap().strip_prefix("orca ").unwrap();
            let file = recorded(&format!("cli/{name}.json"));
            format!("{argv}\t{}\t0", file.display())
        })
        .collect();
    for full in [" --full", ""] {
        cfg.push(format!(
            "orchestration run-list --limit 100 --json{full} --cursor=cursor-1\t{}\t0",
            end_page.display()
        ));
    }
    cfg.extend(extra.iter().map(|l| (*l).to_owned()));
    fs::write(cli.with_file_name("fake-orca.cfg"), cfg.join("\n") + "\n").unwrap();
}

#[test]
fn scripted_session_uses_only_table_methods_and_argv() {
    let scratch = support::Scratch::new("al-session");
    let dir = scratch.path().join("f");
    fs::create_dir_all(&dir).unwrap();
    for e in fs::read_dir(recorded("")).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let ps_good = fs::read(dir.join("worktree.ps.json")).unwrap();
    let fake = FakeRuntime::start(&dir);
    let cli = support::fake_cli(scratch.path(), &[]);
    let mut end: Value = json(&recorded("cli/orchestration.runList.json"));
    end["result"]["nextCursor"] = Value::Null;
    let end_page = scratch.path().join("runs-end.json");
    fs::write(&end_page, end.to_string()).unwrap();
    write_cfg(&cli, &end_page, &[]);
    let mut r = Reader::new(Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        orca_cli: Some(cli.clone()),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: Duration::from_secs(1),
            worker_list: Duration::from_secs(1),
            cli: Duration::from_secs(5),
        },
    });

    // 1. Healthy: every tier, gated `terminal.show` (1.4.259 `ps` rows lack `agentWait`).
    let mut now = run(&mut r, 0, 400 * S, 30 * S);
    // 2. `worktree.ps` shape drift: routed to the CLI.
    fs::write(dir.join("worktree.ps.json"), r#"{"worktrees":{}}"#).unwrap();
    now = run(&mut r, now, 800 * S, 30 * S);
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    // 3. Socket down, CLI reachable and pre-1.4.257: all CLI, `--full` rejected and dropped.
    //    (Known runs: one run-list page per read; the cursor path is in `cli_routing.rs`.)
    // That CLI's default `run-list` output is the full shape.
    let full_runs = format!(
        "orchestration run-list --limit 100 --json\t{}\t0",
        recorded("cli/orchestration.runList.json").display()
    );
    write_cfg(&cli, &end_page, &["reject-full", &full_runs]);
    fake.stop();
    now = run(&mut r, now, 2600 * S, 30 * S);
    assert!(matches!(r.state(), OrcaState::Degraded { .. }));
    // 4. Orca back with a new version: re-probe reads everything on the socket again.
    fs::write(dir.join("worktree.ps.json"), &ps_good).unwrap();
    fake.resume();
    fake.set_app_version("1.4.300");
    now = run(&mut r, now, 3400 * S, 30 * S);
    // 5. Orca closed: discovery gone, backoff probes only.
    fake.stop();
    fs::remove_file(fake.user_data_dir().join(pernix_orca::discovery::FILE)).unwrap();
    run(&mut r, now, 3800 * S, 30 * S);
    assert!(matches!(r.state(), OrcaState::Unavailable { .. }));

    // ---- socket: only table methods with table params ----
    let calls = fake.calls();
    let mut seen = BTreeSet::new();
    for (name, params) in &calls {
        let m = Method::from_name(name).unwrap_or_else(|_| panic!("not in table: {name}"));
        let params = std::str::from_utf8(params).unwrap();
        let table = std::str::from_utf8(m.params()).unwrap();
        let ok = match m {
            Method::TerminalShow => {
                let v: Value = serde_json::from_str(params).unwrap();
                let h = v["terminal"].as_str().unwrap_or_default();
                v.as_object().unwrap().len() == 1 && h.starts_with("term_") && h.len() == 41
            }
            // Saved-only, one agent id; never `relist` / `waitForListing` (C13, F6).
            Method::ModelCatalog => {
                let v: Value = serde_json::from_str(params).unwrap();
                let a = v["agent"].as_str().unwrap_or_default();
                v.as_object().unwrap().len() == 2
                    && v["savedOnly"] == Value::Bool(true)
                    && !a.is_empty()
                    && a.bytes().all(|c| c.is_ascii_lowercase() || c == b'-')
            }
            Method::WorkerList | Method::RunList => {
                let open = table.strip_suffix('}').unwrap();
                params == table
                    || params.starts_with(&format!("{open},\"cursor\":\""))
                    // R3.1 `workerList` recent row, socket only.
                    || (m == Method::WorkerList
                        && params.as_bytes() == pernix_orca::method::WORKER_RECENT_PARAMS)
            }
            _ => params == table,
        };
        assert!(ok, "{name} {params}");
        seen.insert(m);
    }
    let all: BTreeSet<_> = Method::ALL.into_iter().collect();
    assert_eq!(seen, all, "every table method read on the socket");

    // ---- CLI: only table argv (+ --json, --full, --cursor=) ----
    let log = fs::read_to_string(cli.with_file_name("fake-orca.log")).unwrap();
    let mut argv_seen = BTreeSet::new();
    for line in log.lines() {
        let argv = line.split('\t').next().unwrap();
        let m = Method::ALL
            .into_iter()
            .chain([Method::CliStatus])
            .find(|m| {
                m.cli_args().is_some_and(|a| {
                    let base = format!("{} --json", a.join(" "));
                    let rest = argv.strip_prefix(&base);
                    rest.is_some_and(|rest| {
                        let rest = rest
                            .strip_prefix(" --full")
                            .filter(|_| m.cli_full())
                            .unwrap_or(rest);
                        rest.is_empty()
                            || (matches!(m, Method::WorkerList | Method::RunList)
                                && rest.starts_with(" --cursor="))
                    })
                })
            });
        assert!(m.is_some(), "not table argv: {argv}");
        argv_seen.insert(argv.to_owned());
        // R3.5: nothing takes or acknowledges mail.
        assert!(
            !argv
                .split(' ')
                .any(|a| a == "check" || a.starts_with("--ack")),
            "{argv}"
        );
    }
    for must in [
        "status --json",
        "terminal list --json",
        "worktree ps --json",
        "orchestration inbox --limit 10 --json --full",
        "orchestration inbox --limit 10 --json",
        "orchestration worker-list --terminal-state active --json",
        "orchestration run-list --limit 100 --json",
        "repo list --json",
        "project list --json",
    ] {
        assert!(
            argv_seen.contains(must),
            "never ran: {must}\n{argv_seen:#?}"
        );
    }
    for (name, _) in &calls {
        assert!(
            !["check", "ack", "markRead", "take"]
                .iter()
                .any(|w| name.contains(w)),
            "{name}"
        );
    }
}

// Experts D16: `terminal.close` is the second write beside `terminal.focus`. It carries one
// validated handle, nothing else, and an invalid handle reaches no socket.
#[test]
fn terminal_close_sends_one_validated_handle() {
    let fake = FakeRuntime::start(&recorded(""));
    let mut w = pernix_orca::Focus::new(&Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        ..Config::default()
    });
    let listed = "term_00000000-0000-4000-8000-00000000005f";
    w.close(listed).unwrap();
    assert_eq!(
        w.close("term_bad\",\"x\":\"y"),
        Err(pernix_orca::ErrorKind::NotAllowed)
    );
    let calls = fake.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let (name, params) = &calls[0];
    assert_eq!(&**name, pernix_orca::CLOSE);
    let v: Value = serde_json::from_slice(params).unwrap();
    assert_eq!(v, serde_json::json!({ "terminal": listed }));
}
