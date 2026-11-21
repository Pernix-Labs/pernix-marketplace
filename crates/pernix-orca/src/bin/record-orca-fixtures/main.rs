//! One-shot live fixture recorder (R10.5). Only the fixture-recording task runs it.
//!
//! `record-orca-fixtures --out <repo>/tests/fixtures/orca [--dry-run]`
//! `record-orca-fixtures --session <n>`: one live read-only `Reader` session, report only.
//! `record-orca-fixtures --time-cli`: wall ms of each CLI-capable table argv, report only.
//!
//! Read-only by construction: every call goes through `Method::from_name` (DD9). Raw output lives
//! only under `$TMPDIR/pernix-orca-raw-<pid>/` and is removed at exit. Everything is sanitized in
//! memory; if any real value's salted hash survives, nothing is written.

mod sanitize;

use std::collections::BTreeSet;
use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::fs;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pernix_orca::cli::Cli;
use pernix_orca::client::Client;
use pernix_orca::discovery::{self, Os};
use pernix_orca::{CliEnv, Config, Method, OrcaState, Reader};
use serde_json::{Map, Value, json};

use sanitize::Sanitizer;

/// `terminal.show` is recorded for at most this many handles from `terminal.list`.
const MAX_SHOW: usize = 5;
/// Same page cap as the reader's T2 (design "Tick flow" 4).
const MAX_PAGES: usize = 20;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("record-orca-fixtures: {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Args {
    Record { out: PathBuf, dry_run: bool },
    Session(u32),
    TimeCli,
}

const USAGE: &str =
    "usage: record-orca-fixtures --out <fixtures dir> [--dry-run] | --session <n> | --time-cli";

fn parse_args(mut it: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let (mut out, mut dry_run, mut mode) = (None, false, None);
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--out") => out = it.next().map(PathBuf::from),
            Some("--dry-run") => dry_run = true,
            Some("--session") => {
                let n = it.next().and_then(|n| n.to_str()?.parse().ok());
                mode = Some(Args::Session(n.filter(|&n| n > 0).ok_or(USAGE)?));
            }
            Some("--time-cli") => mode = Some(Args::TimeCli),
            _ => return Err(format!("unknown argument {a:?}")),
        }
    }
    match (mode, out) {
        (Some(m), None) if !dry_run => Ok(m),
        (None, Some(out)) => Ok(Args::Record { out, dry_run }),
        _ => Err(USAGE.into()),
    }
}

/// `n` live ticks, every tier forced due (`read_now` on a 2 s synthetic clock); report only.
fn session(n: u32) -> Result<(), String> {
    let mut r = Reader::new(Config::from_env());
    r.set_watched(true);
    let mut ms = Vec::with_capacity(n as usize);
    for i in 0..u64::from(n) {
        let now = 1 + i * 2_000;
        r.read_now(now);
        let t = Instant::now();
        r.tick(now);
        ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    ms.sort_by(f64::total_cmp);
    let state = match r.state() {
        OrcaState::Connected { app_version, .. } => format!("Connected {app_version}"),
        OrcaState::Degraded {
            app_version,
            cli,
            off,
            ..
        } => {
            format!("Degraded {app_version} cli={cli:?} off={off:?}")
        }
        OrcaState::Unsupported { reasons, .. } => format!("Unsupported {reasons:?}"),
        OrcaState::Unavailable { reason, .. } => format!("Unavailable {reason:?}"),
    };
    let s = r.stats();
    println!(
        "session: {n} ticks, state {state}, cli spawns {}, dropped {:?}, tick ms median {:.3} min {:.3} max {:.3}",
        s.cli_spawns,
        s.dropped,
        ms[ms.len() / 2],
        ms[0],
        ms[ms.len() - 1]
    );
    Ok(())
}

/// Each CLI-capable table argv once (with `--full` where the table passes it); report only.
fn time_cli() -> Result<(), String> {
    let dir = discovery::user_data_dir(None, Os::CURRENT, &|k| std::env::var_os(k))
        .map_err(|r| format!("discovery: {r:?}"))?;
    let mut cli = Cli::new(None, cli_env(&dir), Duration::from_secs(15));
    for m in Method::ALL.into_iter().chain([Method::CliStatus]) {
        let (Some(a), false) = (m.cli_args(), m == Method::StatusGet) else {
            continue;
        };
        let full = if m.cli_full() { " --full" } else { "" };
        let t = Instant::now();
        let r = cli.run_raw(m, m.cli_full());
        let ms = t.elapsed().as_millis();
        match r {
            Ok(b) => println!(
                "cli {}: orca {} --json{full}: {ms} ms, {} bytes",
                m.name(),
                a.join(" "),
                b.len()
            ),
            Err(e) => println!(
                "cli {}: orca {} --json{full}: {ms} ms, failed {:?}",
                m.name(),
                a.join(" "),
                e.kind
            ),
        }
    }
    Ok(())
}

/// Removes the raw dir on every exit path.
struct RawDir(PathBuf);

impl RawDir {
    fn create() -> Result<RawDir, String> {
        let dir = std::env::temp_dir().join(format!("pernix-orca-raw-{}", std::process::id()));
        let mut b = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        #[cfg(not(unix))]
        let _ = &mut b; // mode is unix-only; the per-user temp dir guards it on Windows
        b.create(&dir).map_err(|e| format!("raw dir: {e}"))?;
        Ok(RawDir(dir))
    }

    fn keep(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        fs::write(self.0.join(name), bytes).map_err(|e| format!("raw {name}: {e}"))
    }
}

impl Drop for RawDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn method(name: &str) -> Result<Method, String> {
    Method::from_name(name).map_err(|_| format!("{name}: not in the read-only table"))
}

fn parse(name: &str, bytes: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("{name}: not JSON ({e})"))
}

fn run() -> Result<(), String> {
    let (out, dry_run) = match parse_args(std::env::args_os().skip(1))? {
        Args::Record { out, dry_run } => (out, dry_run),
        Args::Session(n) => return session(n),
        Args::TimeCli => return time_cli(),
    };
    let dir = discovery::user_data_dir(None, Os::CURRENT, &|k| std::env::var_os(k))
        .map_err(|r| format!("discovery: {r:?}"))?;
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map_err(|_| "HOME unset")?;
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default();
    let raw = RawDir::create()?;

    let mut client = Client::new(dir.clone());
    let mut call = |name: &str, params: &[u8], file: &str| -> Result<Value, String> {
        let m = method(name)?;
        let bytes = client
            .call_raw(m, params)
            .map_err(|e| format!("{name}: {:?}", e.kind))?
            .to_vec();
        raw.keep(file, &bytes)?;
        parse(name, &bytes)
    };

    let mut socket = Map::new();
    let mut params = Map::new();
    for name in [
        "status.get",
        "terminal.list",
        "orchestration.inbox",
        "worktree.ps",
        "orchestration.runList",
        "repo.list",
        "project.list",
    ] {
        let p = method(name)?.params();
        socket.insert(name.into(), call(name, p, &format!("{name}.json"))?);
        params.insert(name.into(), String::from_utf8_lossy(p).into());
    }

    // terminal.show: up to 5 handles from terminal.list; a stale handle is skipped, not fatal.
    let handles: Vec<String> = socket["terminal.list"]["terminals"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["handle"].as_str().map(str::to_owned))
        .take(MAX_SHOW)
        .collect();
    let mut show = Map::new();
    for (i, h) in handles.iter().enumerate() {
        let p = json!({ "terminal": h }).to_string();
        match call(
            "terminal.show",
            p.as_bytes(),
            &format!("terminal.show.{i}.json"),
        ) {
            Ok(v) => drop(show.insert(h.clone(), v)),
            Err(e) => eprintln!(
                "skipped one terminal.show: {}",
                e.split(':').nth(1).unwrap_or("")
            ),
        }
    }
    socket.insert("terminal.show".into(), show.into());
    params.insert(
        "terminal.show".into(),
        format!("{{\"terminal\":<handle>}} x{}", handles.len()).into(),
    );

    // workerList: all pages, merged into one result whose `page` is the last page's.
    let wl = method("orchestration.workerList")?;
    let base: Value = parse(wl.name(), wl.params())?;
    let (mut workers, mut page, mut cursor, mut pages) = (Vec::new(), Value::Null, None, 0);
    while pages < MAX_PAGES {
        let mut p = base.clone();
        if let Some(c) = cursor.take() {
            p["cursor"] = Value::String(c);
        }
        let mut r = call(
            wl.name(),
            p.to_string().as_bytes(),
            &format!("workerList.{pages}.json"),
        )?;
        pages += 1;
        workers.extend(
            r["workers"]
                .as_array_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
        );
        page = r["page"].take();
        cursor = page["nextCursor"].as_str().map(str::to_owned);
        if page["hasMore"] != Value::Bool(true) || cursor.is_none() {
            break;
        }
    }
    socket.insert(
        wl.name().into(),
        json!({ "workers": workers, "page": page }),
    );
    params.insert(
        wl.name().into(),
        format!("{} pages={pages}", String::from_utf8_lossy(wl.params())).into(),
    );

    // CLI: every table argv; `--full` methods also without it (`.concise`). `status.get` shares
    // the `status` argv with the probe, so it is recorded once as `status`.
    let mut cli = Cli::new(None, cli_env(&dir), Duration::from_secs(15));
    let mut cli_out = Map::new();
    let mut argv = Map::new();
    for m in Method::ALL.into_iter().chain([Method::CliStatus]) {
        let Some(a) = m.cli_args() else { continue };
        if m == Method::StatusGet {
            continue;
        }
        let m = method(m.name())?;
        let runs: &[(bool, &str)] = if m.cli_full() {
            &[(true, ""), (false, ".concise")]
        } else {
            &[(false, "")]
        };
        for &(full, suffix) in runs {
            let file = format!("{}{suffix}", m.name());
            match cli.run_raw(m, full) {
                Ok(bytes) => {
                    raw.keep(&format!("cli-{file}.json"), &bytes)?;
                    cli_out.insert(file.clone(), parse(&file, &bytes)?);
                    let flags = if full { " --json --full" } else { " --json" };
                    argv.insert(file, format!("orca {}{flags}", a.join(" ")).into());
                }
                Err(e) => eprintln!("skipped cli {file}: {:?}", e.kind),
            }
        }
    }

    // Sanitize everything as one value so joins hold across files.
    let mut all = json!({ "socket": socket, "cli": cli_out });
    let mut s = Sanitizer::new(&home, &user);
    s.sanitize(&mut all);

    let deny_path = out.join("denylist.json");
    let (salt, mut hashes) = read_denylist(&deny_path)?;
    hashes.extend(s.denylist(&salt));
    let leaks = sanitize::leaks(&all, &salt, &hashes);
    if !leaks.is_empty() {
        return Err(format!(
            "real values survived sanitizing at {leaks:?}; nothing written"
        ));
    }

    let version = all["socket"]["status.get"]["appVersion"]
        .as_str()
        .filter(|v| valid_version(v))
        .ok_or("status.get appVersion missing or not a version")?
        .to_owned();
    if dry_run {
        println!(
            "dry run: {version} sanitized and checked, {} denylist hashes, nothing written",
            hashes.len()
        );
        return Ok(());
    }

    let vdir = out.join(&version);
    fs::create_dir_all(vdir.join("cli")).map_err(|e| format!("{}: {e}", vdir.display()))?;
    for (sub, set) in [("", &all["socket"]), ("cli", &all["cli"])] {
        for (name, v) in set.as_object().into_iter().flatten() {
            write_json(&vdir.join(sub).join(format!("{name}.json")), v)?;
        }
    }
    let manifest = json!({
        "appVersion": version,
        "recordedAt": iso_utc(SystemTime::now()),
        "host_os": std::env::consts::OS,
        "sanitizerVersion": sanitize::VERSION,
        "params": params,
        "cli": argv,
    });
    write_json(&vdir.join("manifest.json"), &manifest)?;
    write_json(
        &deny_path,
        &json!({ "algorithm": "sha256", "format": "hex(sha256(salt + value))", "salt": salt, "hashes": hashes }),
    )?;
    println!(
        "wrote {} ({} denylist hashes)",
        vdir.display(),
        hashes.len()
    );
    Ok(())
}

/// Fixed child env, as the reader's (design "CLI child"), with the resolved user-data dir.
fn cli_env(dir: &Path) -> CliEnv {
    let names: &[&str] = if cfg!(windows) {
        &[
            "PATH",
            "APPDATA",
            "LOCALAPPDATA",
            "USERPROFILE",
            "SystemRoot",
            "TEMP",
            "TMP",
        ]
    } else {
        &["PATH", "HOME", "TMPDIR"]
    };
    CliEnv(
        names
            .iter()
            .filter_map(|&k| std::env::var_os(k).map(|v| (k.into(), v)))
            .chain([("ORCA_USER_DATA_PATH".into(), dir.into())])
            .collect(),
    )
}

/// Existing `{salt, hashes}` (merged, same salt), else a fresh random salt.
fn read_denylist(path: &Path) -> Result<(String, BTreeSet<String>), String> {
    let Ok(bytes) = fs::read(path) else {
        let s = RandomState::new();
        return Ok((
            format!("{:016x}{:016x}", s.hash_one(1u8), s.hash_one(2u8)),
            BTreeSet::new(),
        ));
    };
    let v = parse("denylist.json", &bytes)?;
    let salt = v["salt"]
        .as_str()
        .ok_or("denylist.json: no salt")?
        .to_owned();
    let hashes = v["hashes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| h.as_str().map(str::to_owned))
        .collect();
    Ok((salt, hashes))
}

fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    let mut s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    s.push('\n');
    fs::write(path, s).map_err(|e| format!("{}: {e}", path.display()))
}

/// The version names a directory: digits and dots only, no traversal.
fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 64
        && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && !v.starts_with('.')
}

/// `YYYY-MM-DDTHH:MM:SSZ` (civil-from-days, no date crate).
fn iso_utc(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let z = days.cast_signed() + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates() {
        let at = |s| iso_utc(UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_794_932_398), "2026-11-17T16:19:58Z");
    }

    #[test]
    fn versions() {
        assert!(valid_version("1.4.259"));
        for bad in ["", "..", "../x", "1.4/..", ".1", "1.4.259-beta"] {
            assert!(!valid_version(bad), "{bad}");
        }
    }

    #[test]
    fn args() {
        let a = |v: &[&str]| parse_args(v.iter().map(OsString::from));
        let rec = Args::Record {
            out: PathBuf::from("x"),
            dry_run: true,
        };
        assert_eq!(a(&["--out", "x", "--dry-run"]), Ok(rec));
        assert_eq!(a(&["--session", "100"]), Ok(Args::Session(100)));
        assert_eq!(a(&["--time-cli"]), Ok(Args::TimeCli));
        assert!(a(&[]).is_err());
        assert!(a(&["--session", "0"]).is_err());
        assert!(a(&["--session", "5", "--out", "x"]).is_err());
        assert!(a(&["--out", "x", "--method", "orchestration.check"]).is_err());
    }

    #[test]
    fn table_names_resolve_and_others_do_not() {
        assert!(method("orchestration.check").is_err());
        assert_eq!(method("terminal.show"), Ok(Method::TerminalShow));
    }
}
