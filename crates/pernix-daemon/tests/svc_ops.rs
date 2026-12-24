//! R6, R7, Q2: `pernix daemon stop|start|restart|status` against fake-started scratch daemons.
//! Calls that need the daemon to classify the caller `Outside` (the stop request's log line,
//! item writes) run the real `pernix` binary through the setsid peer (`Svc::outside`); the
//! rest run in process.
#![cfg(unix)]

mod support;

use std::time::{Duration, Instant, SystemTime};

use pernix_svc::Bounds;
use pernix_svc::Manager as _;
use support::{Svc, wait_line};

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` prefix as ms since the epoch.
fn log_ms(line: &str) -> u64 {
    let n = |a: usize, b: usize| -> i64 { line[a..b].parse().expect("digits") };
    let (y, mo, d) = (n(0, 4), n(5, 7), n(8, 10));
    // Days from civil (H. Hinnant), proleptic Gregorian.
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let ms = ((days * 24 + n(11, 13)) * 60 + n(14, 16)) * 60_000 + n(17, 19) * 1000 + n(20, 23);
    u64::try_from(ms).expect("after epoch")
}

fn mtime_ms(p: &std::path::Path) -> u64 {
    let t = std::fs::metadata(p).unwrap().modified().unwrap();
    let ms = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    u64::try_from(ms).unwrap()
}

/// `s.env` with the short svc hang bounds (`Bounds::FAST`, fake builds).
fn fast(s: &Svc) -> pernix_cli::Env {
    pernix_cli::Env {
        pernix_test_svc_fast: Some("1".into()),
        ..s.env.clone()
    }
}

fn fake(s: &Svc) -> pernix_svc::Fake {
    pernix_svc::Fake::new(&s.fake, s.def().kind)
}

#[test]
fn daemon_stop_disables_before_stop_request() {
    let s = Svc::new("ops-order");
    s.install();
    let pid = s.instance().expect("daemon").pid;
    s.clear_calls();
    let o = s.outside(&["daemon", "stop"]);
    assert_eq!(
        (o.code, o.out.as_str()),
        (0, "stopped (disabled)\n"),
        "{o:?}"
    );
    // Graceful: the only manager op is the disable, written before the daemon logged the request.
    assert_eq!(s.calls(), ["disable"]);
    let log = pernix_svc::paths::log_file(&s.data);
    let line = wait_line(&log, "pernixd: stop requested by human (cli-human)");
    assert!(
        mtime_ms(&s.fake.join("calls.jsonl")) <= log_ms(&line),
        "disable after the stop request: {line}"
    );
    assert!(!s.record().expect("record").enabled);
    s.wait_down();
    assert!(
        s.instance().is_none(),
        "clean exit of pid {pid} removes run/pernixd.pid"
    );
    assert!(
        fake(&s).start(&s.def()).is_err(),
        "a manager start refuses while disabled"
    );
}

#[test]
fn stop_persists_across_relogin() {
    let s = Svc::new("ops-persist");
    s.install();
    let o = s.cli(&["daemon", "stop"]);
    assert_eq!(o.code, 0, "{o:?}");
    s.wait_down();
    // Relogin = the manager tries to start the job: refused while disabled.
    assert!(fake(&s).start(&s.def()).is_err());
    assert_eq!(s.fake_state()["enabled"], false);
    let st = s.cli(&["daemon", "status"]);
    assert_eq!(st.code, 3, "{st:?}");
    assert!(st.out.ends_with("next: pernix daemon start\n"), "{st:?}");
    assert!(st.out.contains(" · disabled · "), "{st:?}");
}

#[test]
fn start_re_enables_and_restart_replaces_boot() {
    let s = Svc::new("ops-start");
    s.install();
    assert_eq!(s.cli(&["daemon", "stop"]).code, 0);
    s.wait_down();
    s.clear_calls();
    let o = s.cli(&["daemon", "start"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert_eq!(s.calls(), ["enable", "start"]);
    assert!(s.record().expect("record").enabled);
    let first = s.wait_instance(|_| true);
    assert!(
        o.out.contains(&format!(
            "daemon: running pid {} boot {:016x}",
            first.pid, first.boot
        )),
        "{o:?}"
    );

    let r = s.cli(&["daemon", "restart"]);
    assert_eq!(r.code, 0, "{r:?}");
    let second = s.wait_instance(|i| i.boot != first.boot);
    assert!(r.out.starts_with("stopped (disabled)"), "{r:?}");
    assert!(
        r.out.contains(&format!(
            "daemon: running pid {} boot {:016x}",
            second.pid, second.boot
        )),
        "{r:?}"
    );
    assert!(s.record().expect("record").enabled);
}

#[test]
fn fallback_manager_stop_when_graceful_hangs() {
    let s = Svc::new("ops-fallback");
    s.install();
    s.faults("ignore-stop-route\n");
    s.clear_calls();
    let t = Instant::now();
    let o = s.cli_env(&fast(&s), &["daemon", "stop"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert_eq!(o.out, "stopped (disabled) by the service manager\n");
    assert!(
        t.elapsed() >= Bounds::FAST.graceful,
        "graceful bound waited"
    );
    // launchd: stop waits (query) until the `bootout` removed the label.
    if cfg!(target_os = "macos") {
        assert_eq!(s.calls(), ["disable", "stop", "query"]);
    } else {
        assert_eq!(s.calls(), ["disable", "stop"]);
    }
    s.wait_down();
}

#[test]
fn kill_through_kill_proven_when_both_hang() {
    let s = Svc::new("ops-kill");
    s.install();
    let pid = s.instance().expect("daemon").pid;
    s.faults("ignore-stop-route\nfail stop\n");
    let o = s.cli_env(&fast(&s), &["daemon", "stop"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert_eq!(o.out, format!("stopped (disabled): killed pid {pid}\n"));
    s.wait_down();
}

#[test]
fn kill_refused_after_pid_record_start_rewritten() {
    let s = Svc::new("ops-refuse");
    s.install();
    let rec = s.instance().expect("daemon");
    let path = pernix_svc::InstanceRec::path(&s.data);
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["start"] = serde_json::json!(rec.start + 1);
    std::fs::write(&path, v.to_string()).unwrap();
    s.faults("ignore-stop-route\nfail stop\n");
    let o = s.cli_env(&fast(&s), &["daemon", "stop"]);
    assert_eq!(o.code, 5, "{o:?}");
    assert_eq!(
        o.err,
        format!(
            "pernixd pid {} not proven (start-time); stop it by hand\n",
            rec.pid
        )
    );
    assert!(Svc::alive(rec.pid), "unproven pid not killed");
    assert!(pernix_svc::lock::instance_held(&s.data).unwrap());
}

#[test]
fn restart_loses_no_accepted_write() {
    let d = support::Daemon::new("ops-write-orca");
    let main = support::world::one_repo(&d, "alice", &[]);
    let s = Svc::with_orca("ops-write", Some(d.fake.user_data_dir()));
    s.install();
    let pernix_ref = || {
        let o = d
            .scratch
            .git(&main, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    };
    // The daemon learns the repo from its first Orca read.
    let end = Instant::now() + Duration::from_secs(30);
    let created = loop {
        let o = s.outside(&[
            "--json",
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "Before restart",
            "--project",
            "proj",
            "--repo",
            support::world::REPO,
        ]);
        if o.code == 0 {
            break o;
        }
        assert!(Instant::now() < end, "create never accepted: {o:?}");
        std::thread::sleep(Duration::from_millis(200));
    };
    let v: serde_json::Value = serde_json::from_str(&created.out).expect("create json");
    let id = v["item"].as_str().expect("item id").to_owned();
    let before = pernix_ref();

    let r = s.outside(&["daemon", "restart"]);
    assert_eq!(r.code, 0, "{r:?}");
    assert!(r.out.starts_with("stopped (disabled)\n"), "graceful: {r:?}");
    assert_ne!(pernix_ref(), before, "final commit on the graceful stop");
    let shown = s.outside(&["--json", "item", "show", &id]);
    assert_eq!(shown.code, 0, "{shown:?}");
    let item: serde_json::Value = serde_json::from_str(&shown.out).expect("show json");
    assert_eq!(item["title"], "Before restart", "{item}");
}

#[test]
fn status_up_down_and_not_installed() {
    let s = Svc::new("ops-status");
    let none = s.cli(&["daemon", "status"]);
    assert_eq!(none.code, 3, "{none:?}");
    let lines: Vec<&str> = none.out.lines().collect();
    assert_eq!(lines.len(), 5, "{none:?}");
    assert!(
        lines[0].starts_with("pernixd not reachable at "),
        "{none:?}"
    );
    assert_eq!(lines[1], "service   not installed");
    assert_eq!(
        lines[2],
        format!(
            "binaries  {} · cli {}",
            s.bin.display(),
            env!("CARGO_PKG_VERSION")
        )
    );
    assert!(lines[3].starts_with(&format!("data      {} · log ", s.data.display())));
    assert_eq!(lines[4], "next: pernix daemon install");
    let j = s.cli(&["--json", "daemon", "status"]);
    assert_eq!(j.code, 3, "{j:?}");
    let v: serde_json::Value = serde_json::from_str(&j.out).expect("status json");
    assert_eq!(v["health"], serde_json::Value::Null);
    assert_eq!(v["service"], serde_json::Value::Null);
    assert_eq!(v["installedVersion"], serde_json::Value::Null);
    assert_eq!(v["next"], "pernix daemon install");
    assert!(s.calls().is_empty(), "no record: no manager query");

    s.install();
    let inst = s.instance().expect("daemon");
    s.clear_calls();
    let up = s.cli(&["daemon", "status"]);
    assert_eq!(up.code, 0, "{up:?}");
    assert_eq!(s.calls(), ["query"], "exactly one manager query");
    let lines: Vec<&str> = up.out.lines().collect();
    assert_eq!(lines.len(), 5, "{up:?}");
    assert_eq!(
        lines[0],
        format!(
            "pernixd   {} · protocol {} · pid {} · boot {:016x} · ui ok",
            env!("CARGO_PKG_VERSION"),
            pernix_api::PROTOCOL,
            inst.pid,
            inst.boot
        )
    );
    let (kind, name) = (s.env.base().os.default_kind().as_str(), s.def().name);
    assert_eq!(
        lines[1],
        format!(
            "service   {kind} {name} · enabled · running pid {}",
            inst.pid
        )
    );
    assert!(lines[3].starts_with(&format!(
        "binaries  {} · installed {} · cli {}",
        s.bin.display(),
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_VERSION")
    )));
    assert!(lines[4].starts_with(&format!("data      {} · log ", s.data.display())));

    s.clear_calls();
    let j = s.cli(&["--json", "daemon", "status"]);
    assert_eq!(j.code, 0, "{j:?}");
    let v: serde_json::Value = serde_json::from_str(&j.out).expect("status json");
    assert_eq!(v["health"]["pid"], inst.pid);
    assert_eq!(v["service"]["manager"], kind);
    assert_eq!(v["service"]["enabled"], true);
    assert_eq!(v["next"], serde_json::Value::Null);
    assert_eq!(s.calls(), ["query"]);

    // Down without disable (crash): next is start, exit 3.
    let _ = fake(&s).stop(&s.def());
    s.wait_down();
    s.clear_calls();
    let down = s.cli(&["daemon", "status"]);
    assert_eq!(down.code, 3, "{down:?}");
    assert!(
        down.out.starts_with("pernixd not reachable at "),
        "{down:?}"
    );
    assert!(
        down.out.ends_with("next: pernix daemon start\n"),
        "{down:?}"
    );
    assert_eq!(s.calls(), ["query"]);
}
