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
//!
//! Argv holding `--spec-file <p>`: the file is copied to `fake-orca.spec`, `\tmode=<octal>` (unix)
//! is appended to the log line, and rules match with `<p>` replaced by `@SPEC`.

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
    let (key, spec) = rule_key(&args);
    #[cfg(unix)]
    let mut mode = String::new();
    #[cfg(not(unix))]
    let mode = String::new();
    if let Some(p) = spec {
        let _ = fs::copy(p, dir.join("fake-orca.spec"));
        #[cfg(unix)]
        if let Ok(m) = fs::metadata(p) {
            use std::os::unix::fs::PermissionsExt;
            mode = format!("\tmode={:o}", m.permissions().mode() & 0o777);
        }
    }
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
        let _ = writeln!(log, "{argv}\t{}{udp}{mode}", names.join(" "));
    }

    let cfg = fs::read_to_string(dir.join("fake-orca.cfg")).unwrap_or_default();
    let (mut reject_full, mut sleep_ms, mut rule) = (false, 0, None);
    for line in cfg.lines() {
        if line == "reject-full" {
            reject_full = true;
        } else if let Some(ms) = line.strip_prefix("sleep-ms ") {
            sleep_ms = ms.trim().parse().unwrap_or(0);
        } else if let Some((args, rest)) = line.split_once('\t')
            && args == key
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

/// Rule key: argv joined by spaces, the `--spec-file` value replaced by `@SPEC`; plus that value.
fn rule_key(args: &[String]) -> (String, Option<&str>) {
    let at = args.iter().position(|a| a == "--spec-file").map(|i| i + 1);
    let spec = at.and_then(|i| args.get(i)).map(String::as_str);
    let key = args
        .iter()
        .enumerate()
        .map(|(i, a)| if Some(i) == at { "@SPEC" } else { a.as_str() })
        .collect::<Vec<_>>()
        .join(" ");
    (key, spec)
}

#[cfg(test)]
mod tests {
    use super::rule_key;

    fn key(args: &[&str]) -> (String, Option<String>) {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let (k, s) = rule_key(&args);
        (k, s.map(str::to_owned))
    }

    #[test]
    fn spec_file_value_matches_as_spec() {
        assert_eq!(
            key(&["a", "--spec-file", "/tmp/x/s.md", "--json"]),
            (
                "a --spec-file @SPEC --json".into(),
                Some("/tmp/x/s.md".into())
            )
        );
        assert_eq!(key(&["a", "--json"]), ("a --json".into(), None));
        // a trailing flag with no value keeps the argv unchanged
        assert_eq!(key(&["a", "--spec-file"]), ("a --spec-file".into(), None));
    }
}
