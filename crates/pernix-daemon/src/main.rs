#![cfg_attr(windows, windows_subsystem = "windows")]
// The runtime lives in pernix-api; the daemon names no tokio item.
use tokio as _;

use std::ffi::OsString;
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use pernix_engine::ci::gh::GhCli;
use pernix_engine::clock::{OsEntropy, SystemClock};
use pernix_engine::model::wire::{ServiceManager, StartsAtLogin};
use pernix_engine::{Config, DataDir};
use pernix_store::GitEnv;
use pernix_svc::{Base, Instance, InstanceError, Kind, Logger};

/// Thread-local allocation counter behind the Idle tick row (C3, R1.9; DQ4 gate passed).
#[global_allocator]
static ALLOC: pernix_api::alloc_count::CountAlloc = pernix_api::alloc_count::CountAlloc;

const VERSION_LINE: &str = concat!("pernixd ", env!("CARGO_PKG_VERSION"), "\n");
const USAGE: &str = "usage: pernixd --version | pernixd run [--data-dir P] [--ui-addr 127.0.0.1:4417] [--cap N] [--orca-user-data P] [--orca-cli P] [--orca-install-dir P] [--gh P] [--service launchd|task-scheduler|run-key|systemd] [--log-file P]\n";

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|a| a.to_str()) {
        Some("--version" | "-V") if args.len() == 1 => {
            match std::io::stdout().lock().write_all(VERSION_LINE.as_bytes()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        }
        Some("run") => match parse(&args[1..]).and_then(run) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "pernixd: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            let _ = std::io::stderr().write_all(USAGE.as_bytes());
            ExitCode::from(2)
        }
    }
}

#[derive(Default)]
struct Flags {
    data_dir: Option<PathBuf>,
    ui_addr: Option<SocketAddr>,
    cap: Option<u16>,
    orca_user_data: Option<PathBuf>,
    orca_cli: Option<PathBuf>,
    orca_install_dir: Option<PathBuf>,
    /// CI recorder `gh`; absent -> found on `PATH` per round.
    gh: Option<PathBuf>,
    service: Option<Kind>,
    log_file: Option<PathBuf>,
}

fn parse(args: &[OsString]) -> Result<Flags, String> {
    let mut f = Flags::default();
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let k = k.to_str().ok_or("flags must be UTF-8")?;
        let v = it.next().ok_or_else(|| format!("{k} needs a value"))?;
        let s = || v.to_str().ok_or_else(|| format!("{k}: not UTF-8"));
        match k {
            "--data-dir" => f.data_dir = Some(v.into()),
            "--ui-addr" => f.ui_addr = Some(s()?.parse().map_err(|_| "--ui-addr: not an address")?),
            "--cap" => f.cap = Some(s()?.parse().map_err(|_| "--cap: not a number")?),
            "--orca-user-data" => f.orca_user_data = Some(v.into()),
            "--orca-cli" => f.orca_cli = Some(v.into()),
            "--orca-install-dir" => f.orca_install_dir = Some(v.into()),
            "--gh" => f.gh = Some(v.into()),
            "--service" => {
                let v = s()?;
                let kind = Kind::ALL.into_iter().find(|m| m.as_str() == v);
                f.service = Some(kind.ok_or_else(|| format!("--service: unknown manager {v}"))?);
            }
            "--log-file" => f.log_file = Some(v.into()),
            _ => return Err(format!("unknown flag {k}\n{USAGE}")),
        }
    }
    Ok(f)
}

fn run(mut f: Flags) -> Result<(), String> {
    let data = match f.data_dir.take() {
        Some(d) => d,
        None => pernix_svc::paths::data_dir(&Base::from_os())
            .ok_or("no HOME (USERPROFILE): pass --data-dir")?,
    };
    let data = DataDir(data);
    data.create()
        .map_err(|e| format!("data dir {}: {e}", data.0.display()))?;
    let log_file = f
        .log_file
        .take()
        .or_else(|| f.service.map(|_| pernix_svc::paths::log_file(&data.0)));
    let logger = match &log_file {
        Some(p) => {
            let l = Logger::install(p).map_err(|e| format!("log file {}: {e}", p.display()))?;
            pernix_svc::log::panic_hook(p.clone());
            Some(l)
        }
        None => None,
    };
    #[cfg(debug_assertions)]
    if std::env::var_os("PERNIXD_TEST_PANIC").is_some() {
        panic!("PERNIXD_TEST_PANIC set");
    }
    let r = serve(f, data, logger.as_ref());
    if logger.is_some() {
        // shortcut: Logger has no flush, so give the drain thread time for the last lines;
        // upgrade when pernix-svc grows a Logger close that joins the thread.
        std::thread::sleep(Duration::from_millis(200));
    }
    r
}

fn serve(f: Flags, data: DataDir, logger: Option<&Logger>) -> Result<(), String> {
    let mut instance = match Instance::acquire(&data.0) {
        Ok(i) => i,
        Err(InstanceError::Held { rec }) => {
            let pid = rec.map_or_else(|| "unknown".to_owned(), |r| r.pid.to_string());
            eprintln!(
                "pernixd: already running for {} (pid {pid})",
                data.0.display()
            );
            return Ok(());
        }
        Err(e) => return Err(e.to_string()),
    };
    if let Some(l) = logger {
        l.rotate();
    }
    let record = pernix_svc::record::read(&data.0).map(|r| r.manager);
    let git = GitEnv {
        credential_filter: true,
        ..GitEnv::default()
    };
    let opts = pernix_api::Opts {
        engine: Config {
            data,
            cap: f.cap.unwrap_or(3),
            github: Arc::new(GhCli::new(f.gh, &git)),
            git,
            orca: orca_config(f.orca_user_data, f.orca_cli),
            orca_install_dir: f.orca_install_dir,
            clock: Arc::new(SystemClock::new()),
            entropy: Arc::new(OsEntropy),
        },
        ui_addr: f
            .ui_addr
            .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 4417))),
        signals: true,
        procs: None,
        ack_hook: None,
        meter_source: None,
        meter_gap_ms: None,
        stall: None,
        counts_allocs: true,
        starts_at_login: starts_at_login(record, f.service),
        web: &pernix_api::web::EMBEDDED,
        host: read_host(),
        net: None,
        listen_every: None,
        listen_limits: None,
        // Until task 13 the instructions are not approved: setup and questions are refused.
        help_text: None,
        help_folder: std::env::home_dir().map(|h| h.join(".pernix-help")),
        help_windows: cfg!(windows),
    };
    let running = pernix_api::start(opts).map_err(|e| e.to_string())?;
    if let Err(e) = instance.publish(running.boot) {
        eprintln!("pernixd: instance record: {e}");
    }
    let r = running.wait().map_err(|e| e.to_string());
    instance.hold_until_exit();
    r
}

/// R12: the install record wins over `--service`; a mismatch is logged once, at start.
fn starts_at_login(record: Option<Kind>, service: Option<Kind>) -> Option<StartsAtLogin> {
    if let (Some(r), Some(s)) = (record, service)
        && r != s
    {
        eprintln!(
            "pernixd: --service {} does not match install record manager {}; using the record",
            s.as_str(),
            r.as_str()
        );
    }
    let kind = record?;
    Some(StartsAtLogin {
        manager: match kind {
            Kind::Launchd => ServiceManager::Launchd,
            Kind::TaskScheduler => ServiceManager::TaskScheduler,
            Kind::RunKey => ServiceManager::RunKey,
            Kind::Systemd => ServiceManager::Systemd,
        },
        crash_restart: kind != Kind::RunKey,
    })
}

/// Orca config: child env and discovered user data from the process env, flags override.
fn orca_config(user_data: Option<PathBuf>, cli: Option<PathBuf>) -> pernix_orca::Config {
    let env = pernix_orca::Config::from_env();
    pernix_orca::Config {
        user_data_dir: user_data.or(env.user_data_dir),
        orca_cli: cli,
        ..env
    }
}

/// Host name bytes up to the first NUL; empty or not UTF-8 -> `None` (D12).
fn host_name(raw: &[u8]) -> Option<Box<str>> {
    let raw = raw.split(|&b| b == 0).next().unwrap_or_default();
    std::str::from_utf8(raw)
        .ok()
        .filter(|s| !s.is_empty())
        .map(Box::from)
}

#[cfg(unix)]
#[allow(unsafe_code, reason = "libc FFI: gethostname")]
fn read_host() -> Option<Box<str>> {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is valid for `buf.len()` bytes; the result is cut at NUL by `host_name`.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return None;
    }
    host_name(&buf)
}

#[cfg(windows)]
fn read_host() -> Option<Box<str>> {
    host_name(std::env::var("COMPUTERNAME").ok()?.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orca_config_keeps_process_env_without_flags() {
        let c = orca_config(None, None);
        assert!(c.cli_env.0.iter().any(|(k, _)| k == "PATH"));
        assert!(c.user_data_dir.is_some());
        let flagged = orca_config(Some("/u".into()), Some("/c".into()));
        assert_eq!(flagged.user_data_dir, Some(PathBuf::from("/u")));
        assert_eq!(flagged.orca_cli, Some(PathBuf::from("/c")));
        assert!(flagged.cli_env.0.iter().any(|(k, _)| k == "PATH"));
    }

    #[test]
    fn host_name_parse() {
        assert_eq!(host_name(b"mac-1\0\0junk").as_deref(), Some("mac-1"));
        assert_eq!(host_name(b"mac-1").as_deref(), Some("mac-1"));
        assert_eq!(host_name(b"\0mac"), None);
        assert_eq!(host_name(b""), None);
        assert_eq!(host_name(b"\xffbad\0"), None);
    }

    #[test]
    fn record_wins_over_service() {
        let s = starts_at_login(Some(Kind::RunKey), Some(Kind::Launchd)).expect("record");
        assert_eq!(s.manager, ServiceManager::RunKey);
        assert!(!s.crash_restart);
        assert_eq!(starts_at_login(None, Some(Kind::Systemd)), None);
    }
}
