//! Fake `orca` CLI for tests (R10.3): std only.
//!
//! Reads `fake-orca.cfg` beside the executable, one rule per line:
//! - `<argv joined by spaces>\t<fixture path>\t<exit code>`: print the fixture, exit with the code.
//!   Relative fixture paths resolve against the executable's dir.
//! - `reject-full`: argv containing `--full` prints an `invalid_argument` envelope, exit 1.
//! - `sleep-ms <n>`: sleep before answering.
//!
//! Every run first appends `<argv joined by spaces>\t<env var names, sorted, space-joined>` to
//! `fake-orca.log`, plus `\t<ORCA_USER_DATA_PATH value>` when it is set. Unknown argv exits 2.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;
use std::{env, fs, io, thread};

fn main() -> ExitCode {
    let Some(dir) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
    else {
        return ExitCode::from(2);
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let argv = args.join(" ");
    let mut names: Vec<String> = env::vars_os()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    names.sort();
    if let Ok(mut log) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("fake-orca.log"))
    {
        let udp = env::var_os("ORCA_USER_DATA_PATH")
            .map(|v| format!("\t{}", v.to_string_lossy()))
            .unwrap_or_default();
        let _ = writeln!(log, "{argv}\t{}{udp}", names.join(" "));
    }

    let cfg = fs::read_to_string(dir.join("fake-orca.cfg")).unwrap_or_default();
    let (mut reject_full, mut sleep_ms, mut rule) = (false, 0, None);
    for line in cfg.lines() {
        if line == "reject-full" {
            reject_full = true;
        } else if let Some(ms) = line.strip_prefix("sleep-ms ") {
            sleep_ms = ms.trim().parse().unwrap_or(0);
        } else if let Some((args, rest)) = line.split_once('\t')
            && args == argv
        {
            rule = rest.split_once('\t');
        }
    }
    thread::sleep(Duration::from_millis(sleep_ms));

    if reject_full && args.iter().any(|a| a == "--full") {
        println!(
            r#"{{"ok":false,"error":{{"code":"invalid_argument","message":"Unknown flag --full"}}}}"#
        );
        return ExitCode::from(1);
    }
    let Some((fixture, code)) = rule else {
        eprintln!("fake-orca: unknown argv: {argv}");
        return ExitCode::from(2);
    };
    match fs::read(dir.join(fixture)) {
        Ok(bytes) => {
            let _ = io::stdout().write_all(&bytes);
            ExitCode::from(code.trim().parse::<u8>().unwrap_or(2))
        }
        Err(e) => {
            eprintln!("fake-orca: {fixture}: {e}");
            ExitCode::from(2)
        }
    }
}
