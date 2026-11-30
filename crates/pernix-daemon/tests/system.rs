//! R12 over real `pernixd` processes: `startsAtLogin` comes from `<data>/service.json` read at
//! start, the record wins over `--service` (mismatch logged once), no record → `null`.
#![cfg(unix)]

mod support;

use std::ffi::OsStr;
use std::path::Path;

use pernix_svc::{Kind, Record};
use serde_json::{Value, json};
use support::{Proc, Scratch, log_lines, peer, peer_json, wait_line};

fn record(data: &Path, manager: Kind) {
    std::fs::create_dir_all(data).expect("data dir");
    let rec = Record {
        schema: pernix_svc::record::SCHEMA,
        manager,
        name: "scratch".into(),
        definition: "scratch".into(),
        bin_dir: data.join("bin"),
        version: env!("CARGO_PKG_VERSION").into(),
        protocol: pernix_api::PROTOCOL,
        data_dir: Some(data.to_path_buf()),
        enabled: true,
        installed_at: 0,
        run_value: None,
        rest: serde_json::Map::new(),
    };
    pernix_svc::record::write(data, &rec).expect("service.json");
}

fn starts_at_login(data: &Path) -> Value {
    peer_json(data, "/api/system")["daemon"]["startsAtLogin"].clone()
}

#[test]
fn starts_at_login_from_record() {
    let s = Scratch::new("sys-record");
    let data = s.root.join("data");
    record(&data, Kind::Launchd);
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    assert_eq!(
        starts_at_login(&data),
        json!({"manager": "launchd", "crashRestart": true})
    );
}

#[test]
fn run_key_record_has_no_crash_restart() {
    let s = Scratch::new("sys-runkey");
    let data = s.root.join("data");
    record(&data, Kind::RunKey);
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    assert_eq!(
        starts_at_login(&data),
        json!({"manager": "run-key", "crashRestart": false})
    );
}

#[test]
fn service_mismatch_logged_once_record_wins() {
    let s = Scratch::new("sys-mismatch");
    let data = s.root.join("data");
    record(&data, Kind::Systemd);
    let mut p = Proc::spawn(&s, &data, &[OsStr::new("--service"), OsStr::new("launchd")]);
    p.wait_up();
    assert_eq!(
        starts_at_login(&data),
        json!({"manager": "systemd", "crashRestart": true})
    );
    assert_eq!(peer(&data, "POST", "/api/daemon/stop").0, 204);
    assert!(p.wait_exit().success());
    let log = pernix_svc::paths::log_file(&data);
    wait_line(&log, "pernixd: stop requested by human (cli-human)");
    let hits = log_lines(&log)
        .into_iter()
        .filter(|l| l.contains("--service launchd does not match install record manager systemd"))
        .count();
    assert_eq!(hits, 1, "{:?}", log_lines(&log));
}

#[test]
fn absent_record_is_null() {
    let s = Scratch::new("sys-none");
    let data = s.root.join("data");
    let mut p = Proc::spawn(&s, &data, &[OsStr::new("--service"), OsStr::new("launchd")]);
    p.wait_up();
    assert_eq!(starts_at_login(&data), Value::Null);
}

/// R1.1-3, R5.7 over the in-process daemon: projects in Orca order from the fake snapshot, no
/// row for a key Orca does not list, a renamed project after the next read, the clone's machine.
#[tokio::test(flavor = "current_thread")]
async fn projects_and_machine() {
    use support::Daemon;
    use support::world::{REPO, fixture, human, ok, one_repo, seed_session};

    let mut d = Daemon::new("sys-projects");
    let main = one_repo(&d, "alice", &["a1"]);
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    let file = d.fixtures.join("project.list.json");
    let write = |p: &Value| std::fs::write(&file, p.to_string()).expect("projects");
    write(&p);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    // Polls `/api/system` until `f` holds, asking for an Orca read each time.
    let until = async |f: &dyn Fn(&Value) -> bool| {
        for _ in 0..100 {
            let s = ok(&h.get("/api/system").await);
            if f(&s) {
                return s;
            }
            assert_eq!(
                h.post_json("/api/orca/read-now", &json!({})).await.status,
                202
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("system status never matched");
    };

    let s = until(&|s| s["projects"].as_array().is_some_and(|r| !r.is_empty())).await;
    let want: Vec<Value> = p["projects"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| json!({"key": r["id"], "name": r["displayName"]}))
        .collect();
    assert_eq!(s["projects"], json!(want), "{s}");
    // Items name project key `proj`, which Orca does not list: no row, no invented name (R1.2).
    assert!(want.iter().all(|r| r["key"] != "proj"));

    // R5.7: the default name the daemon wrote to the clone's git config.
    let machine = s["repos"][0]["machine"]
        .as_str()
        .expect("machine")
        .to_owned();
    let (os, hex) = machine.split_once('-').expect("<os>-<hex>");
    assert!(["mac", "linux", "win"].contains(&os), "{machine}");
    assert!(
        hex.len() == 4
            && hex
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "{machine}"
    );
    let cfg = d
        .scratch
        .ok(&main, &["config", "--local", "pernix.machine"]);
    assert_eq!(cfg.trim(), machine);

    // R1.3: a renamed project shows after the next Orca read.
    p["projects"][0]["displayName"] = json!("renamed-1");
    write(&p);
    until(&|s| s["projects"][0]["name"] == "renamed-1").await;
}

/// R8.1: the real `pernixd` reads the host name once at start.
#[test]
fn system_has_host() {
    let s = Scratch::new("sys-host");
    let data = s.root.join("data");
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    let v = peer_json(&data, "/api/system");
    let host = v["daemon"]["host"].as_str().expect("host");
    assert!(!host.is_empty() && !host.contains('\0'), "{v}");
}

/// R8.2: the socket path of the fake runtime's discovery file once Orca is read.
#[tokio::test(flavor = "current_thread")]
async fn system_has_orca_socket() {
    use support::Daemon;
    use support::world::{human, ok, one_repo, seed_session};

    let mut d = Daemon::new("sys-socket");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let want = d.fake.user_data_dir().join("o.sock");
    let want = want.to_str().expect("utf-8 path");
    for _ in 0..100 {
        let s = ok(&h.get("/api/system").await);
        if s["orca"]["socket"] == want {
            return;
        }
        assert_eq!(
            h.post_json("/api/orca/read-now", &json!({})).await.status,
            202
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("orca.socket never reached {want}");
}

/// R1.8: own sample vs outside measurement of this process: RSS within 10 % or 1 MiB, CPU
/// within 10 ms over a 5 s busy loop.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn own_sample_matches_outside() {
    use pernix_api::meter_os::sample;
    use pernix_engine::model::Millis;
    use std::time::{Duration, Instant};
    use support::usage::usage;

    let pid = std::process::id();
    let ns = |u: support::usage::Usage| u64::try_from(u.cpu.as_nanos()).expect("ns");
    // Other test threads in this binary burn CPU between reads: bracket each own sample
    // between two outside reads so read order cannot open a gap.
    let bracket = || {
        let before = usage(pid);
        let own = sample(0, Millis(0));
        (before, own, usage(pid))
    };
    let (b0, own0, a0) = bracket();
    // Spin to 5 s of process CPU, not 5 s wall: under parallel load a wall-clock loop gets
    // less than the 4 s floor.
    let t = Instant::now();
    let mut x = 0u64;
    while usage(pid).cpu - a0.cpu < Duration::from_secs(5) {
        assert!(t.elapsed() < Duration::from_secs(60), "busy loop starved");
        // A syscall per spin slows the binary's other tests: read CPU every 1M spins.
        for _ in 0..1_000_000 {
            x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(1));
        }
    }
    let (b1, own1, a1) = bracket();

    let own_rss = own1.rss.expect("own rss");
    let (lo_rss, hi_rss) = (b1.rss.min(a1.rss), b1.rss.max(a1.rss));
    let tol = (hi_rss / 10).max(1 << 20);
    eprintln!("rss own {own_rss} B, outside {lo_rss}..={hi_rss} B (tolerance {tol} B)");
    assert!(
        own_rss + tol >= lo_rss && own_rss <= hi_rss + tol,
        "rss {own_rss} vs {lo_rss}..={hi_rss}"
    );

    let own_cpu = own1.cpu_ns.expect("own cpu") - own0.cpu_ns.expect("own cpu");
    let lo = ns(b1).saturating_sub(ns(a0)).saturating_sub(10_000_000);
    let hi = ns(a1) - ns(b0) + 10_000_000;
    eprintln!("cpu over 5 s busy loop: own {own_cpu} ns, outside bracket {lo}..={hi} ns");
    assert!(own_cpu >= 4_000_000_000, "busy loop cpu {own_cpu} ns");
    assert!(
        (lo..=hi).contains(&own_cpu),
        "cpu {own_cpu} vs {lo}..={hi} ns"
    );
}

/// R1.5, R1.6: `/api/system` carries `footprint` after the start sample; items and cold scan
/// set; `idleTickAllocs` absent without the counting allocator.
#[tokio::test(flavor = "current_thread")]
async fn system_serves_footprint() {
    use support::Daemon;
    use support::world::{human, ok, one_repo, seed_session};

    let mut d = Daemon::new("sys-footprint");
    one_repo(&d, "alice", &["a1"]);
    let session = seed_session(&d);
    d.start();
    let c = human(&d, &session);
    let mut f = Value::Null;
    for _ in 0..100 {
        f = ok(&c.get("/api/system").await)["footprint"].clone();
        if f["rssBytes"].is_u64() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(f["rssBytes"].as_u64().is_some_and(|b| b > 1 << 20), "{f}");
    assert!(f["sampleAgeMs"].is_u64(), "{f}");
    assert_eq!(
        f["limits"],
        json!({"cpuPpm": 2000, "rssBytes": 41_943_040}),
        "{f}"
    );
    assert!(f["items"].is_u64(), "{f}");
    assert!(f["coldScanMs"].is_u64(), "{f}");
    assert!(f.get("idleTickAllocs").is_none(), "{f}");
    // One sample: no CPU average yet (R1.7), no breach, not slowed.
    assert!(
        f.get("cpuPpm15").is_none() && f.get("cpuPpm1").is_none(),
        "{f}"
    );
    assert_eq!((&f["cpu"], &f["rss"]), (&json!({}), &json!({})), "{f}");
    assert!(
        f.get("slowed").is_none() && f.get("restoredAt").is_none(),
        "{f}"
    );
}

/// R3.7, R3.8 end to end: an injected over-limit source steps T0 one rung slower (10 s -> 20 s
/// unwatched) and `/api/system` serves `slowed`; after the breach ends and 15 min clear, T0 is
/// back to 10 s, `slowed` is absent and `restoredAt` is set.
#[tokio::test(flavor = "current_thread")]
async fn watchdog_steps_orca_down_and_back() {
    use pernix_engine::Clock;
    use pernix_engine::meter::{LIMIT_RSS, Sample};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use support::Daemon;
    use support::world::{human, ok, one_repo, seed_session};

    let over = Arc::new(AtomicBool::new(false));
    // Monotonic time of the latest sample.
    let sampled = Arc::new(AtomicU64::new(0));
    let mut d = Daemon::new("sys-watchdog");
    one_repo(&d, "alice", &["a1"]);
    let (o, n) = (Arc::clone(&over), Arc::clone(&sampled));
    d.meter_source = Some(Arc::new(move |mono_ms, wall| {
        n.fetch_max(mono_ms, Ordering::SeqCst);
        let rss = if o.load(Ordering::SeqCst) {
            LIMIT_RSS + 1
        } else {
            8 << 20
        };
        Sample {
            mono_ms,
            wall,
            cpu_ns: None,
            rss: Some(rss),
        }
    }));
    d.meter_gap_ms = Some(0);
    let session = seed_session(&d);
    d.start();
    let c = human(&d, &session);

    // Advances the frozen clock by `ms`, wakes the Orca thread and waits for its sample at the
    // new time (taken after its step), so every read due by the new time has happened. A sample
    // from a park timeout at the old time does not count.
    let tick = |ms: u64| {
        d.clock.advance(ms);
        let at = d.clock.mono_ms();
        d.running.as_ref().expect("running").wake_orca();
        for _ in 0..1000 {
            if sampled.load(Ordering::SeqCst) >= at {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("orca thread did not wake");
    };
    let t0_reads = || {
        d.fake
            .calls()
            .iter()
            .filter(|(m, _)| &**m == "terminal.list")
            .count()
    };
    // Seconds between T0 reads over `secs` of 1 s ticks.
    let t0_gaps = |secs: u64| {
        let (mut at, mut gaps) = (None::<u64>, Vec::new());
        for s in 1..=secs {
            let before = t0_reads();
            tick(1_000);
            if t0_reads() > before {
                if let Some(a) = at {
                    gaps.push(s - a);
                }
                at = Some(s);
            }
        }
        gaps
    };
    // The view is published after the sample `tick` waits on: poll `/api/system` until the
    // state under test is served.
    let footprint = async |what: &str, f: &dyn Fn(&Value) -> bool| {
        let mut last = Value::Null;
        for _ in 0..500 {
            last = ok(&c.get("/api/system").await)["footprint"].clone();
            if f(&last) {
                return last;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("footprint never served {what}: {last}");
    };

    // Past the start hold (and the hold after the start scan).
    for _ in 0..4 {
        tick(1_000);
    }
    let base = t0_gaps(35);
    assert!(
        !base.is_empty() && base.iter().all(|&g| g == 10),
        "{base:?}"
    );

    over.store(true, Ordering::SeqCst);
    tick(1_000);
    tick(1_000);
    let f = footprint("slowed", &|f| f.get("slowed").is_some()).await;
    assert_eq!(f["slowed"]["rungs"], 1, "{f}");
    assert!(f["slowed"]["since"].is_i64(), "{f}");
    assert!(f["rss"]["overSince"].is_i64(), "{f}");
    assert!(f.get("restoredAt").is_none(), "{f}");
    let slow = t0_gaps(65);
    assert!(
        !slow.is_empty() && slow.iter().all(|&g| g == 20),
        "{slow:?}"
    );

    over.store(false, Ordering::SeqCst);
    tick(1_000);
    tick(1_000);
    let f = footprint("rss.last.end", &|f| f["rss"]["last"]["end"].is_i64()).await;
    assert!(f["rss"]["last"]["end"].is_i64(), "{f}");
    assert_eq!(
        f["slowed"]["rungs"], 1,
        "still slowed until 15 min clear: {f}"
    );
    tick(15 * 60_000);
    let f = footprint("restoredAt", &|f| f.get("restoredAt").is_some()).await;
    assert!(f.get("slowed").is_none(), "{f}");
    assert!(f["restoredAt"].is_i64(), "{f}");
    let back = t0_gaps(35);
    assert!(
        !back.is_empty() && back.iter().all(|&g| g == 10),
        "{back:?}"
    );
}
