//! Fake `gh`, `git`, URL opener, `agy`, `claude` and `opencode` for tests (P6 DC8): never a real
//! program.
//!
//! The persona is the `argv[0]` basename (`gh`, `git`, `open`, `xdg-open`, `rundll32`, `agy`,
//! `claude`, `opencode`). Every run appends `{"prog", "args", "cwd", "env"}` to
//! `calls.jsonl` beside the executable; `env` holds `GH_TOKEN: true` when set (never its
//! value) and `GH_PROMPT_DISABLED` when set. The answer comes from `<prog>.script` beside the
//! executable, one rule per line:
//! `<args joined by spaces>\t<exit code>\t<stdout>[\t<sleep ms>]`; the optional sleep runs
//! before answering. `agy agentapi send-message <cid> <line>` matches the rule
//! `agentapi send-message` (the line varies per call). Unknown persona or argv exits 2.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

const PERSONAS: [&str; 8] = [
    "gh", "git", "open", "xdg-open", "rundll32", "agy", "claude", "opencode",
];

fn main() -> ExitCode {
    let mut argv = env::args_os();
    let prog = argv
        .next()
        .as_deref()
        .map(Path::new)
        .and_then(Path::file_stem)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let args: Vec<String> = argv.map(|a| a.to_string_lossy().into_owned()).collect();
    let Some(dir) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    else {
        return ExitCode::from(2);
    };

    let mut seen = serde_json::Map::new();
    if env::var_os("GH_TOKEN").is_some() {
        seen.insert("GH_TOKEN".into(), true.into());
    }
    if let Some(v) = env::var_os("GH_PROMPT_DISABLED") {
        seen.insert("GH_PROMPT_DISABLED".into(), v.to_string_lossy().into());
    }
    let call = serde_json::json!({
        "prog": prog, "args": args, "cwd": env::current_dir().ok(), "env": seen,
    });
    if let Ok(mut log) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("calls.jsonl"))
    {
        // One write: `writeln!` on a `File` writes per fragment, so a killed or concurrent run
        // could leave a torn line.
        let line = format!("{call}\n");
        let _ = log.write_all(line.as_bytes());
    }

    if !PERSONAS.contains(&prog.as_str()) {
        eprintln!("fake-tool: unknown persona {prog:?}");
        return ExitCode::from(2);
    }
    let joined = if prog == "agy" && args.len() == 4 && args[..2] == ["agentapi", "send-message"] {
        args[..2].join(" ")
    } else {
        args.join(" ")
    };
    let script = fs::read_to_string(dir.join(format!("{prog}.script"))).unwrap_or_default();
    let rule = script.lines().find_map(|line| {
        let (a, rest) = line.split_once('\t')?;
        (a == joined).then(|| rest.split_once('\t').unwrap_or((rest, "")))
    });
    let Some((code, stdout)) = rule else {
        eprintln!("fake-tool: {prog}: unknown argv: {joined}");
        return ExitCode::from(2);
    };
    let (stdout, sleep) = stdout.split_once('\t').unwrap_or((stdout, ""));
    if let Ok(ms) = sleep.trim().parse::<u64>() {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if !stdout.is_empty() {
        println!("{stdout}");
    }
    ExitCode::from(code.trim().parse::<u8>().unwrap_or(2))
}
