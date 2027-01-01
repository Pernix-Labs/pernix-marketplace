//! Orca writes for Help (ADR 0001, design section 1): the only file that creates a terminal or
//! types into one, and the only file with `repo add`, `repo hide` and `repo unhide`. Each call is
//! one `orca` argv through [`Cli`], never a shell. Only the help lane calls these.

use pernix_rules::help::HelpCommand;
use serde_json::Value;

use crate::cli::{Cli, MAX_STDOUT};
use crate::client::valid_handle;
use crate::error::ErrorKind;

/// Hide the help folder's entry in Orca. `false` until check C1 passes (design section 9); the
/// help lane reads it before it calls [`hide_entry`].
pub const HIDE_ENTRY: bool = false;

/// `--wait-submit` of `terminal send`, as the design gives it.
const SUBMIT_WAIT: &str = "30";
/// The text of `terminal send` that presses Escape.
const ESC: &str = "\u{1b}";

/// `orca repo add --path <folder> --kind folder`. `Ok(true)`: Orca exited 0.
pub fn add_entry(cli: &mut Cli, folder: &str) -> Result<bool, ErrorKind> {
    cli.run_argv(&add_argv(folder), None, MAX_STDOUT)
}

/// `orca repo hide --repo path:<folder>`. `Ok(true)`: Orca exited 0.
pub fn hide_entry(cli: &mut Cli, folder: &str) -> Result<bool, ErrorKind> {
    let repo = format!("path:{folder}");
    cli.run_argv(&entry_argv("hide", &repo), None, MAX_STDOUT)
}

/// `orca repo unhide --repo path:<folder>`. `Ok(true)`: Orca exited 0.
pub fn unhide_entry(cli: &mut Cli, folder: &str) -> Result<bool, ErrorKind> {
    let repo = format!("path:{folder}");
    cli.run_argv(&entry_argv("unhide", &repo), None, MAX_STDOUT)
}

/// `orca terminal create --worktree path:<folder> --title <title> --command <command>`.
/// `Ok(None)`: Orca exited non-zero. `Ok(Some(handle))`: the new terminal's handle.
pub fn create(
    cli: &mut Cli,
    folder: &str,
    title: &str,
    command: &HelpCommand,
) -> Result<Option<Box<str>>, ErrorKind> {
    let wt = format!("path:{folder}");
    let argv = create_argv(&wt, title, command.as_str());
    if !cli.run_argv(&argv, None, MAX_STDOUT)? {
        return Ok(None);
    }
    handle_of(cli.out()).map(Some)
}

/// `orca terminal send --terminal <handle> --text <text> --enter --wait-submit 30`: one question.
/// `Ok(true)`: Orca exited 0.
pub fn send(cli: &mut Cli, handle: &str, text: &str) -> Result<bool, ErrorKind> {
    cli.run_argv(&send_argv(handle, text), None, MAX_STDOUT)
}

/// `orca terminal send --terminal <handle> --text <Escape>`. `Ok(true)`: Orca exited 0.
pub fn escape(cli: &mut Cli, handle: &str) -> Result<bool, ErrorKind> {
    cli.run_argv(&escape_argv(handle), None, MAX_STDOUT)
}

/// `orca terminal wait --terminal <handle> --for tui-idle --timeout-ms <ms>`. `Ok(true)`: Orca
/// exited 0, the agent is idle.
pub fn wait_idle(cli: &mut Cli, handle: &str, timeout_ms: u32) -> Result<bool, ErrorKind> {
    let ms = timeout_ms.to_string();
    cli.run_argv(&wait_argv(handle, &ms), None, MAX_STDOUT)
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
}
