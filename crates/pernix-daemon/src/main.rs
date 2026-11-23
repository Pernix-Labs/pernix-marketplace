// Graph edges fixed by design.md; used by later specs.
use pernix_svc as _;
// The runtime lives in pernix-api; the daemon names no tokio item.
use tokio as _;

use std::ffi::OsString;
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use pernix_engine::clock::{OsEntropy, SystemClock};
use pernix_engine::{Config, DataDir};
use pernix_store::GitEnv;

const VERSION_LINE: &str = concat!("pernixd ", env!("CARGO_PKG_VERSION"), "\n");
const USAGE: &str = "usage: pernixd --version | pernixd run [--data-dir P] [--ui-addr 127.0.0.1:4417] [--cap N] [--orca-user-data P] [--orca-cli P] [--orca-install-dir P]\n";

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
            _ => return Err(format!("unknown flag {k}\n{USAGE}")),
        }
    }
    Ok(f)
}

fn run(f: Flags) -> Result<(), String> {
    let data = match f.data_dir {
        Some(d) => DataDir(d),
        None => DataDir::from_home().ok_or("no HOME (USERPROFILE): pass --data-dir")?,
    };
    let opts = pernix_api::Opts {
        engine: Config {
            data,
            cap: f.cap.unwrap_or(2),
            git: GitEnv {
                credential_filter: true,
                ..GitEnv::default()
            },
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
        starts_at_login: None,
    };
    let running = pernix_api::start(opts).map_err(|e| e.to_string())?;
    running.wait().map_err(|e| e.to_string())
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
}
