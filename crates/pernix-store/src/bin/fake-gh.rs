//! Fake `gh` for tests (R10.3): std only, never reads real gh config.
//!
//! Cfg: the `FAKE_GH_CFG` path, else `fake-gh.cfg` beside the executable. One directive per line:
//! - `fail <marker>`: write `<marker>` and exit 1.
//! - `<argv prefix>\t<exit>\t<stdout file or ->\t<stderr text>\t<sleep ms>`: the first rule whose
//!   prefix starts the space-joined argv answers.
//!
//! Relative paths resolve against the cfg's dir. Every call first appends
//! `<argv>\t<env var names, sorted>\tGH_TOKEN=<yes|no>\tstdin=<bytes>` to `fake-gh.log` beside
//! the cfg. Unmatched argv exits 2.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use std::{env, fs, io, thread};

fn main() -> ExitCode {
    let Some(cfg) = env::var_os("FAKE_GH_CFG").map(PathBuf::from).or_else(|| {
        env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name("fake-gh.cfg"))
    }) else {
        return ExitCode::from(2);
    };
    let dir = cfg.parent().map(PathBuf::from).unwrap_or_default();
    let argv = env::args().skip(1).collect::<Vec<_>>().join(" ");
    let mut names: Vec<String> = env::vars_os()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    names.sort();
    let token = if env::var_os("GH_TOKEN").is_some() {
        "yes"
    } else {
        "no"
    };
    let mut stdin = Vec::new();
    let _ = io::stdin().read_to_end(&mut stdin);
    if let Ok(mut log) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("fake-gh.log"))
    {
        // One write: `writeln!` on a `File` writes per fragment, so a killed or concurrent run
        // could leave a torn line.
        let line = format!(
            "{argv}\t{}\tGH_TOKEN={token}\tstdin={}\n",
            names.join(" "),
            stdin.len()
        );
        let _ = log.write_all(line.as_bytes());
    }

    let text = fs::read_to_string(&cfg).unwrap_or_default();
    for line in text.lines() {
        if let Some(marker) = line.strip_prefix("fail ") {
            let _ = fs::write(dir.join(marker), "");
            return ExitCode::from(1);
        }
        let f: Vec<&str> = line.split('\t').collect();
        let [prefix, code, stdout, stderr, sleep] = f[..] else {
            continue;
        };
        if !argv.starts_with(prefix) {
            continue;
        }
        thread::sleep(Duration::from_millis(sleep.parse().unwrap_or(0)));
        if stdout != "-" {
            match fs::read(dir.join(stdout)) {
                Ok(bytes) => drop(io::stdout().write_all(&bytes)),
                Err(e) => {
                    eprintln!("fake-gh: {stdout}: {e}");
                    return ExitCode::from(2);
                }
            }
        }
        eprint!("{stderr}");
        return ExitCode::from(code.parse::<u8>().unwrap_or(2));
    }
    eprintln!("fake-gh: unknown argv: {argv}");
    ExitCode::from(2)
}
