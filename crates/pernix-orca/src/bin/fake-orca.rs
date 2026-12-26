//! Fake `orca` CLI for tests (R10.3): std only.
//!
//! Reads `fake-orca.cfg` beside the executable, one rule per line:
//! - `<argv joined by spaces>\t<fixture path>\t<exit code>`: print the fixture, exit with the code.
//!   Relative fixture paths resolve against the executable's dir.
//! - `reject-full`: argv containing `--full` prints an `invalid_argument` envelope, exit 1.
//! - `sleep-ms <n>`: sleep before answering.
//! - `seq <argv>\t<fixture1>,<fixture2>,…\t<exit code>`: the n-th matching call prints the n-th
//!   fixture, the last one repeating (counter `fake-orca.seq`, one `<argv>\t<n>` line per key).
//! - `worktree-rm-removes`: `worktree rm --worktree id:<repo>::<path> …` removes `<path>` and the
//!   git admin dir its `.git` file names, as `git worktree remove` does.
//! - `signal <argv>`: a matching call kills itself with SIGTERM (unix) before answering.
//! - `seq-prefix <argv prefix>\t<fixture1>,<fixture2>,…\t<exit code>`: as `seq`, for every argv
//!   that starts with the prefix (a command line or text the caller makes up, as an expert's
//!   start command with its `cs_` id); counted per prefix.
//!
//! A file `fake-orca.hold` beside the executable holds one run: the first to come renames it to
//! `fake-orca.held` after it logged its call, and answers once a test removes that file. Other
//! runs are not held.
//!
//! Every run first appends `<argv joined by spaces, line ends as \n>\t<env var names, sorted, space-joined>` to
//! `fake-orca.log`, plus `\t<ORCA_USER_DATA_PATH value>` when it is set, then `\tcwd=<current
//! dir>` last. Unknown argv exits 2.
//!
//! Doorbell sends (`orchestration send --from pernix --to <mailbox> --type status --subject <S>
//! --body <B> --json`) use the plain argv rule above, keyed by the whole argv: the fixture is the
//! receipt (`tests/fixtures/bell/`: ok, held, not-found, refused, garbage) and the exit code is
//! the send's. A hang is `sleep-ms <n>` beyond the caller's timeout.
//!
//! Argv holding `--spec-file <p>`: the file is copied to `fake-orca.spec` and `fake-orca.spec.<n>`
//! (n = 1-based count of `--spec-file` calls, counted in `fake-orca.seq`), `\tmode=<octal>` (unix)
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
        let n = bump(&dir, "--spec-file");
        let _ = fs::copy(p, dir.join(format!("fake-orca.spec.{n}")));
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
        let cwd = env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        // One write: `writeln!` on a `File` writes per fragment, so a killed run could leave a
        // torn line that the next run's line is glued to.
        let logged = argv.replace('\n', "\\n");
        let line = format!("{logged}\t{}{udp}{mode}\tcwd={cwd}\n", names.join(" "));
        let _ = log.write_all(line.as_bytes());
    }

    // A failed rename with the hold still there is tried again for about 2 s: a short lock, such
    // as a virus scanner on Windows, must not drop the hold. Then the run stops with a message.
    let (hold, held) = (dir.join("fake-orca.hold"), dir.join("fake-orca.held"));
    let mut tries = 0;
    while hold.exists() {
        match fs::rename(&hold, &held) {
            Ok(()) => {
                while held.exists() {
                    thread::sleep(Duration::from_millis(5));
                }
                break;
            }
            Err(e) if tries == 400 => {
                eprintln!("fake-orca: cannot hold this run: {e}");
                return ExitCode::from(2);
            }
            Err(_) => {
                tries += 1;
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
    let cfg = fs::read_to_string(dir.join("fake-orca.cfg")).unwrap_or_default();
    let (mut reject_full, mut sleep_ms, mut rule, mut seq, mut rm) = (false, 0, None, None, false);
    for line in cfg.lines() {
        if line.strip_prefix("signal ") == Some(key.as_str()) {
            die_by_signal();
        }
        if line == "reject-full" {
            reject_full = true;
        } else if line == "worktree-rm-removes" {
            rm = true;
        } else if let Some(rest) = line.strip_prefix("seq ")
            && let Some((args, rest)) = rest.split_once('\t')
            && args == key
        {
            seq = rest.split_once('\t').map(|r| (args, r));
        } else if let Some(rest) = line.strip_prefix("seq-prefix ")
            && let Some((prefix, rest)) = rest.split_once('\t')
            && key.starts_with(prefix)
        {
            seq = rest.split_once('\t').map(|r| (prefix, r));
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
    if rm && let Some(path) = worktree_rm_path(&args) {
        remove_worktree(std::path::Path::new(path));
    }
    let picked = match seq {
        Some((counter, (list, code))) => {
            let fixtures: Vec<&str> = list.split(',').collect();
            let n = bump(&dir, counter).min(fixtures.len());
            Some((fixtures[n - 1], code))
        }
        None => rule,
    };
    let Some((fixture, code)) = picked else {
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

/// SIGTERM to self via `/bin/kill` (std only, no libc); never returns.
fn die_by_signal() -> ! {
    let _ = std::process::Command::new("/bin/kill")
        .args(["-TERM", &std::process::id().to_string()])
        .status();
    thread::sleep(Duration::from_secs(10));
    std::process::exit(2)
}

/// Increments and returns the 1-based call count of `key` in `fake-orca.seq`.
fn bump(dir: &std::path::Path, key: &str) -> usize {
    let file = dir.join("fake-orca.seq");
    let text = fs::read_to_string(&file).unwrap_or_default();
    let mut n = 1;
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match line.rsplit_once('\t') {
            Some((k, c)) if k == key => n = c.parse::<usize>().unwrap_or(0) + 1,
            _ => lines.push(line.to_owned()),
        }
    }
    lines.push(format!("{key}\t{n}"));
    let _ = fs::write(&file, lines.join("\n") + "\n");
    n
}

/// `<path>` of `worktree rm --worktree id:<repo>::<path> …`.
fn worktree_rm_path(args: &[String]) -> Option<&str> {
    match args {
        [w, r, flag, id, ..] if w == "worktree" && r == "rm" && flag == "--worktree" => {
            id.strip_prefix("id:")?.split_once("::").map(|(_, p)| p)
        }
        _ => None,
    }
}

/// `<path>` and the admin dir its `.git` file (`gitdir: <dir>`) names.
fn remove_worktree(path: &std::path::Path) {
    if let Ok(dotgit) = fs::read_to_string(path.join(".git"))
        && let Some(admin) = dotgit.trim().strip_prefix("gitdir: ")
    {
        let _ = fs::remove_dir_all(admin);
    }
    let _ = fs::remove_dir_all(path);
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
    use super::{rule_key, worktree_rm_path};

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

    #[test]
    fn worktree_rm_path_takes_the_id_path() {
        let a = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<String>>();
        let args = a(&[
            "worktree",
            "rm",
            "--worktree",
            "id:r1::/scratch/wt",
            "--json",
        ]);
        assert_eq!(worktree_rm_path(&args), Some("/scratch/wt"));
        assert_eq!(
            worktree_rm_path(&a(&["worktree", "rm", "--worktree", "r1"])),
            None
        );
        assert_eq!(worktree_rm_path(&a(&["terminal", "list"])), None);
    }
}
