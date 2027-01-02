//! Orca writes for Help (ADR 0001, design section 1): the only file that creates a terminal or
//! types into one, and the only file with `repo add`, `repo hide` and `repo unhide`. Each call is
//! one `orca` argv through [`Cli`], never a shell. Only the help lane calls these.

use std::time::Duration;

use pernix_rules::help::HelpCommand;
use serde_json::Value;

use crate::Config;
use crate::cli::{Cli, MAX_STDOUT, parse_envelope};
use crate::client::valid_handle;
use crate::error::ErrorKind;

/// Hide the help folder's entry in Orca. `false` until check C1 passes (design section 9); the
/// help lane reads it before it calls [`hide_entry`].
pub const HIDE_ENTRY: bool = false;

/// `--wait-submit` of `terminal send`, as the design gives it.
const SUBMIT_WAIT: &str = "30";
/// The same as a time: the call itself needs longer than that.
const SUBMIT: Duration = Duration::from_secs(30);
/// The text of `terminal send` that presses Escape.
const ESC: &str = "\u{1b}";

/// Codes with which Orca surely did nothing. Any other answer may come after the terminal opened or
/// the text was typed, `terminal_handle_stale` too: the handle can go while Orca waits for the submit.
/// - `terminal_not_found`: no such terminal (`tests/fixtures/bell/not-found.json`, `Method::TerminalShow`).
/// - `invalid_argument`: the call was refused as it stands (`drift/cli-rejects-full.txt`,
///   `tests/fixtures/bell/refused.json`).
const NOTHING_DONE: [&str; 2] = ["terminal_not_found", "invalid_argument"];

/// Whether a failed call surely changed nothing in Orca. In doubt: no.
pub fn nothing_done(e: &ErrorKind) -> bool {
    match e {
        ErrorKind::CliNotFound => true,
        ErrorKind::Remote { code, .. } => NOTHING_DONE.contains(&&**code),
        _ => false,
    }
}

/// The CLI for these calls. Its limit is longer than the one of other calls, so that Orca's own
/// wait for a submit ends first.
pub fn cli(cfg: &Config) -> Cli {
    let limit = cfg.timeouts.cli + SUBMIT;
    Cli::new(cfg.orca_cli.clone(), cfg.cli_env.clone(), limit)
}

/// Runs `argv`. An exit that is not 0 is the error Orca printed, `CliBadOutput` without a readable one.
fn run(cli: &mut Cli, argv: &[&str]) -> Result<(), ErrorKind> {
    if cli.run_argv(argv, None, MAX_STDOUT)? {
        return Ok(());
    }
    Err(refusal(cli.out()))
}

fn refusal(out: &[u8]) -> ErrorKind {
    match parse_envelope(out, b"") {
        Err(e @ ErrorKind::Remote { .. }) => e,
        _ => ErrorKind::CliBadOutput,
    }
}

/// `orca repo add --path <folder> --kind folder`.
pub fn add_entry(cli: &mut Cli, folder: &str) -> Result<(), ErrorKind> {
    run(cli, &add_argv(folder))
}

/// `orca repo hide --repo path:<folder>`.
pub fn hide_entry(cli: &mut Cli, folder: &str) -> Result<(), ErrorKind> {
    run(cli, &entry_argv("hide", &format!("path:{folder}")))
}

/// `orca repo unhide --repo path:<folder>`.
pub fn unhide_entry(cli: &mut Cli, folder: &str) -> Result<(), ErrorKind> {
    run(cli, &entry_argv("unhide", &format!("path:{folder}")))
}

/// `orca terminal create --worktree path:<folder> --title <title> --command <command>`: the new
/// terminal's handle.
pub fn create(
    cli: &mut Cli,
    folder: &str,
    title: &str,
    command: &HelpCommand,
) -> Result<Box<str>, ErrorKind> {
    let wt = format!("path:{folder}");
    run(cli, &create_argv(&wt, title, command.as_str()))?;
    handle_of(cli.out())
}

/// `orca terminal send --terminal <handle> --text <text> --enter --wait-submit 30`: one question.
pub fn send(cli: &mut Cli, handle: &str, text: &str) -> Result<(), ErrorKind> {
    run(cli, &send_argv(handle, text))
}

/// `orca terminal send --terminal <handle> --text <Escape>`.
pub fn escape(cli: &mut Cli, handle: &str) -> Result<(), ErrorKind> {
    run(cli, &escape_argv(handle))
}

/// `orca terminal wait --terminal <handle> --for tui-idle --timeout-ms <ms>`. `Ok`: the agent is idle.
pub fn wait_idle(cli: &mut Cli, handle: &str, timeout_ms: u32) -> Result<(), ErrorKind> {
    run(cli, &wait_argv(handle, &timeout_ms.to_string()))
}

fn add_argv(folder: &str) -> [&str; 7] {
    [
        "repo", "add", "--path", folder, "--kind", "folder", "--json",
    ]
}

fn entry_argv<'a>(verb: &'a str, repo: &'a str) -> [&'a str; 5] {
    ["repo", verb, "--repo", repo, "--json"]
}

fn create_argv<'a>(wt: &'a str, title: &'a str, command: &'a str) -> [&'a str; 9] {
    [
        "terminal",
        "create",
        "--worktree",
        wt,
        "--title",
        title,
        "--command",
        command,
        "--json",
    ]
}

fn send_argv<'a>(handle: &'a str, text: &'a str) -> [&'a str; 10] {
    [
        "terminal",
        "send",
        "--terminal",
        handle,
        "--text",
        text,
        "--enter",
        "--wait-submit",
        SUBMIT_WAIT,
        "--json",
    ]
}

fn escape_argv(handle: &str) -> [&str; 7] {
    [
        "terminal",
        "send",
        "--terminal",
        handle,
        "--text",
        ESC,
        "--json",
    ]
}

fn wait_argv<'a>(handle: &'a str, ms: &'a str) -> [&'a str; 9] {
    [
        "terminal",
        "wait",
        "--terminal",
        handle,
        "--for",
        "tui-idle",
        "--timeout-ms",
        ms,
        "--json",
    ]
}

/// The handle in a `terminal create` answer: `result.terminal.handle`.
fn handle_of(out: &[u8]) -> Result<Box<str>, ErrorKind> {
    let v: Value = serde_json::from_slice(out).map_err(|_| ErrorKind::CliBadOutput)?;
    v.pointer("/result/terminal/handle")
        .and_then(Value::as_str)
        .filter(|h| valid_handle(h))
        .map(Box::from)
        .ok_or(ErrorKind::CliBadOutput)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quotes, `$()`, backticks, line ends and a backslash: one argument each, never a shell.
    const TRICKY: &str = "say \"hi\" $(rm -rf /) `id`\nline two\r\n'quoted' \\ end";

    #[test]
    fn argv_of_each_call() {
        assert_eq!(
            add_argv("/p"),
            ["repo", "add", "--path", "/p", "--kind", "folder", "--json"]
        );
        assert_eq!(
            entry_argv("hide", "path:/p"),
            ["repo", "hide", "--repo", "path:/p", "--json"]
        );
        assert_eq!(
            entry_argv("unhide", "path:/p"),
            ["repo", "unhide", "--repo", "path:/p", "--json"]
        );
        assert_eq!(
            create_argv("path:/p", "Help", "claude --model opus"),
            [
                "terminal",
                "create",
                "--worktree",
                "path:/p",
                "--title",
                "Help",
                "--command",
                "claude --model opus",
                "--json"
            ]
        );
        assert_eq!(
            send_argv("term_1", "q"),
            [
                "terminal",
                "send",
                "--terminal",
                "term_1",
                "--text",
                "q",
                "--enter",
                "--wait-submit",
                "30",
                "--json"
            ]
        );
        assert_eq!(
            escape_argv("term_1"),
            [
                "terminal",
                "send",
                "--terminal",
                "term_1",
                "--text",
                "\u{1b}",
                "--json"
            ]
        );
        assert_eq!(
            wait_argv("term_1", "900"),
            [
                "terminal",
                "wait",
                "--terminal",
                "term_1",
                "--for",
                "tui-idle",
                "--timeout-ms",
                "900",
                "--json"
            ]
        );
    }

    #[test]
    fn text_is_one_argument() {
        let a = send_argv("term_1", TRICKY);
        assert_eq!(a[5], TRICKY);
        assert_eq!(a.len(), 10);
        let c = create_argv("path:/p", TRICKY, TRICKY);
        assert_eq!((c[5], c[7]), (TRICKY, TRICKY));
        assert_eq!(c.len(), 9);
    }

    #[test]
    fn handle_comes_from_the_create_answer() {
        let ok = br#"{"ok":true,"result":{"terminal":{"handle":"term_00000000-0000-4000-8000-000000000001"}}}"#;
        assert_eq!(
            handle_of(ok).unwrap().as_ref(),
            "term_00000000-0000-4000-8000-000000000001"
        );
        for bad in [
            &b"not json"[..],
            br#"{"result":{"terminal":{"handle":"x"}}}"#,
        ] {
            assert!(matches!(handle_of(bad), Err(ErrorKind::CliBadOutput)));
        }
    }

    /// Only a code that surely means "nothing was done" lets a question be typed again.
    #[test]
    fn what_a_failed_call_did() {
        let error = |code: &str| {
            format!(r#"{{"id":"1","ok":false,"error":{{"code":"{code}","message":"m"}}}}"#)
        };
        // (what Orca printed, nothing was done)
        let cases = [
            (error("terminal_not_found"), true),
            (error("invalid_argument"), true),
            // The wait for the submit ran out: the text is typed.
            (error("timeout"), false),
            (error("terminal_handle_stale"), false),
            (error("something_new"), false),
            (String::new(), false),
            ("not json".into(), false),
        ];
        for (out, want) in cases {
            assert_eq!(nothing_done(&refusal(out.as_bytes())), want, "{out}");
        }
        assert!(nothing_done(&ErrorKind::CliNotFound));
        for e in [ErrorKind::CliTimeout, ErrorKind::CliBadOutput] {
            assert!(!nothing_done(&e), "{e:?}");
        }
    }

    #[test]
    fn the_limit_outlasts_the_wait_for_the_submit() {
        let limit = cli(&Config::default()).timeout;
        assert_eq!(SUBMIT_WAIT, SUBMIT.as_secs().to_string());
        assert!(limit >= SUBMIT + Duration::from_secs(10), "{limit:?}");
    }
}
