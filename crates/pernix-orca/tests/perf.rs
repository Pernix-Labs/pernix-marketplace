//! Tick time and CLI-mode spawn rate against `FakeRuntime` and the fake CLI (R9, design "CLI
//! fallback cost (R5.10)" measurement). Tick time is printed, not gated.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pernix_orca::fake::FakeRuntime;
use pernix_orca::{CliEnv, Config, Path as Route, Reader, Sections, Timeouts};
use serde_json::Value;

const S: u64 = 1_000;

fn recorded(name: &str) -> PathBuf {
    support::fixtures_dir().join("1.4.259").join(name)
}

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// 1.4.259 socket fixtures; `worktree.ps` from `ps-no-agentwait` and a `terminal.show` entry per
/// listed terminal, as in `alloc.rs`.
fn fixtures(dir: &Path) {
    for e in fs::read_dir(recorded("")).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    fs::copy(
        support::fixtures_dir().join("drift/ps-no-agentwait.json"),
        dir.join("worktree.ps.json"),
    )
    .unwrap();
    let mut show = json(&dir.join("terminal.show.json"));
    let shows = show.as_object_mut().unwrap();
    let template = shows.values().next().unwrap().clone();
    for t in json(&dir.join("terminal.list.json"))["terminals"]
        .as_array()
        .unwrap()
    {
        let h = t["handle"].as_str().unwrap();
        shows.entry(h).or_insert_with(|| {
            let mut v = template.clone();
            v["terminal"]["handle"] = h.into();
            v
        });
    }
    fs::write(dir.join("terminal.show.json"), show.to_string()).unwrap();
}

fn reader(fake: &FakeRuntime, cli: &Path) -> Reader {
    Reader::new(Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        orca_cli: Some(cli.to_owned()),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: Duration::from_secs(1),
            worker_list: Duration::from_secs(1),
            cli: Duration::from_secs(5),
        },
    })
}

#[test]
fn median_unchanged_tick() {
    let scratch = support::Scratch::new("perf-tick");
    let dir = scratch.path().join("f");
    fs::create_dir_all(&dir).unwrap();
    fixtures(&dir);
    let fake = FakeRuntime::start(&dir);
    let mut r = reader(&fake, &scratch.path().join("no-orca"));
    // Unwatched: T0 every 10 s, so every tick reads; T1, T2, T2r, T2b and status.get ride along.
    let mut now = 0;
    for _ in 0..3 {
        r.tick(now);
        now += 10 * S;
    }
    let mut us: Vec<u128> = (0..200)
        .map(|_| {
            let t = Instant::now();
            let tick = r.tick(now);
            let el = t.elapsed().as_micros();
            assert_eq!(tick.changed, Sections::EMPTY);
            now += 10 * S;
            el
        })
        .collect();
    us.sort_unstable();
    println!(
        "perf: unchanged tick on the fake, 200 ticks: median {} us, p90 {} us, max {} us",
        us[us.len() / 2],
        us[us.len() * 9 / 10],
        us[us.len() - 1]
    );
}

#[test]
fn fully_cli_routed_spawns_per_minute() {
    let scratch = support::Scratch::new("perf-cli");
    let dir = scratch.path().join("f");
    fs::create_dir_all(&dir).unwrap();
    fixtures(&dir);
    let fake = FakeRuntime::start(&dir);
    // Every recorded CLI argv (`manifest.json` `cli`), plus the `run-list` cursor page as an end page.
    let mut cfg: Vec<String> = json(&recorded("manifest.json"))["cli"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, argv)| {
            let argv = argv.as_str().unwrap().strip_prefix("orca ").unwrap();
            format!(
                "{argv}\t{}\t0",
                recorded(&format!("cli/{name}.json")).display()
            )
        })
        .collect();
    let mut end = json(&recorded("cli/orchestration.runList.json"));
    end["result"]["nextCursor"] = Value::Null;
    let end_path = scratch.path().join("runs-end.json");
    fs::write(&end_path, end.to_string()).unwrap();
    cfg.push(format!(
        "orchestration run-list --limit 100 --json --full --cursor=cursor-1\t{}\t0",
        end_path.display()
    ));
    let cfg: Vec<&str> = cfg.iter().map(String::as_str).collect();
    let cli = support::fake_cli(scratch.path(), &cfg);
    // Socket down for the whole hour, CLI reachable: every CLI-capable method on `Cli`.
    fake.stop();
    let mut r = reader(&fake, &cli);
    r.set_watched(true); // worst case: floors are the same watched or not
    let hour = 3_600 * S;
    let mut now = 0;
    while now < hour {
        r.tick(now);
        now = r.next_due(now).max(now + 1);
    }
    let s = r.snapshot();
    assert_eq!(
        (s.terminals.path, s.workers.path, s.repos.path),
        (Route::Cli, Route::Cli, Route::Cli),
        "{}",
        r.state()
    );
    let spawns = r.stats().cli_spawns;
    let per_min = spawns as f64 / 60.0;
    println!("perf: fully CLI-routed scripted hour: {spawns} spawns = {per_min:.3} spawns/min");
    assert!(per_min <= 0.94, "{per_min} spawns/min");
}
