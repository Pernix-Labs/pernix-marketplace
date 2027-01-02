//! The Orca writes of Help against the fake `orca`: each call's argv, the handle of `create` and
//! the failures (ADR 0001, design section 1).

mod support;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_orca::cli::Cli;
use pernix_orca::help;
use pernix_orca::{CliEnv, ErrorKind};
#[cfg(unix)]
use pernix_rules::help::help_command;

const H: &str = "term_00000000-0000-4000-8000-000000000001";
const ESC: &str = "\u{1b}";

/// `<argv>\t<fixture>\t<exit code>`, one fake rule.
fn rule(argv: &str, fixture: &Path, code: u8) -> String {
    format!("{argv}\t{}\t{code}", fixture.display())
}

/// The plain answer and the `terminal create` answer, as fixture files in the scratch dir.
fn answers(s: &support::Scratch) -> (PathBuf, PathBuf) {
    let (ok, created) = (s.path().join("ok.json"), s.path().join("created.json"));
    fs::write(&ok, r#"{"ok":true}"#).expect("write ok.json");
    let created_json = format!(r#"{{"ok":true,"result":{{"terminal":{{"handle":"{H}"}}}}}}"#);
    fs::write(&created, created_json).expect("write created.json");
    (ok, created)
}

fn cli(exe: &Path, timeout: Duration) -> Cli {
    let dir = exe.parent().expect("bin dir").as_os_str().to_owned();
    Cli::new(
        Some(exe.to_owned()),
        CliEnv(
            [
                (OsString::from("PATH"), OsString::from("/usr/bin:/bin")),
                (OsString::from("HOME"), dir.clone()),
                (OsString::from("TMPDIR"), dir),
            ]
            .into(),
        ),
        timeout,
    )
}

/// The argv of each logged call, in order.
fn logged(exe: &Path) -> Vec<String> {
    fs::read_to_string(exe.with_file_name("fake-orca.log"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split('\t').next().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn each_write_sends_its_argv() {
    let s = support::Scratch::new("help-argv");
    let folder = s.path().join("help").display().to_string();
    let (ok, _) = answers(&s);
    let argv = [
        format!("repo add --path {folder} --kind folder --json"),
        format!("repo hide --repo path:{folder} --json"),
        format!("repo unhide --repo path:{folder} --json"),
        format!("terminal send --terminal {H} --text q --enter --wait-submit 30 --json"),
        format!("terminal send --terminal {H} --text {ESC} --json"),
        format!("terminal wait --terminal {H} --for tui-idle --timeout-ms 900 --json"),
    ];
    let rules: Vec<String> = argv.iter().map(|a| rule(a, &ok, 0)).collect();
    let lines: Vec<&str> = rules.iter().map(String::as_str).collect();
    let exe = support::fake_cli(s.path(), &lines);
    let mut cli = cli(&exe, Duration::from_secs(15));
    assert_eq!(help::add_entry(&mut cli, &folder), Ok(()));
    assert_eq!(help::hide_entry(&mut cli, &folder), Ok(()));
    assert_eq!(help::unhide_entry(&mut cli, &folder), Ok(()));
    assert_eq!(help::send(&mut cli, H, "q"), Ok(()));
    assert_eq!(help::escape(&mut cli, H), Ok(()));
    assert_eq!(help::wait_idle(&mut cli, H, 900), Ok(()));
    assert_eq!(logged(&exe), argv);
}

#[cfg(unix)]
#[test]
fn create_sends_its_argv_and_returns_the_handle() {
    let s = support::Scratch::new("help-create");
    let folder = s.path().join("help").display().to_string();
    let (_, created) = answers(&s);
    let cmd = help_command("claude", Some("opus"), None, &[]).expect("claude");
    let argv = format!(
        "terminal create --worktree path:{folder} --title Help --command {} --json",
        cmd.as_str()
    );
    let exe = support::fake_cli(s.path(), &[&rule(&argv, &created, 0)]);
    let mut cli = cli(&exe, Duration::from_secs(15));
    assert_eq!(
        help::create(&mut cli, &folder, "Help", &cmd),
        Ok(Box::from(H))
    );
    assert_eq!(logged(&exe), [argv]);
}

#[cfg(unix)]
#[test]
fn create_exit_not_zero_is_an_error() {
    let s = support::Scratch::new("help-create-fail");
    let folder = s.path().join("help").display().to_string();
    let (ok, _) = answers(&s);
    let cmd = help_command("claude", None, None, &[]).expect("claude");
    let argv = format!(
        "terminal create --worktree path:{folder} --title Help --command {} --json",
        cmd.as_str()
    );
    let exe = support::fake_cli(s.path(), &[&rule(&argv, &ok, 1)]);
    let mut cli = cli(&exe, Duration::from_secs(15));
    assert_eq!(
        help::create(&mut cli, &folder, "Help", &cmd),
        Err(ErrorKind::CliBadOutput)
    );
}

/// The error Orca prints is given back; only some codes mean that nothing was typed.
#[test]
fn send_exit_not_zero_is_the_error_of_orca() {
    let s = support::Scratch::new("help-send-fail");
    let argv = format!("terminal send --terminal {H} --text q --enter --wait-submit 30 --json");
    for (code, nothing) in [
        ("terminal_not_found", true),
        // The wait for the submit ran out: the text is typed.
        ("timeout", false),
        ("something_new", false),
    ] {
        let fixture = s.path().join(format!("{code}.json"));
        let text = format!(r#"{{"ok":false,"error":{{"code":"{code}","message":"m"}}}}"#);
        fs::write(&fixture, text).expect("fixture");
        // A folder for each: Windows may still hold the program that just ran.
        let exe = support::fake_cli(&s.path().join(code), &[&rule(&argv, &fixture, 1)]);
        let mut cli = cli(&exe, Duration::from_secs(15));
        let e = help::send(&mut cli, H, "q").expect_err("refused");
        assert!(
            matches!(&e, ErrorKind::Remote { code: c, .. } if **c == *code),
            "{e:?}"
        );
        assert_eq!(help::nothing_done(&e), nothing, "{code}");
    }
}

#[test]
fn send_over_the_time_limit_is_an_error() {
    let s = support::Scratch::new("help-send-hang");
    let (ok, _) = answers(&s);
    let argv = format!("terminal send --terminal {H} --text q --enter --wait-submit 30 --json");
    let exe = support::fake_cli(s.path(), &[&rule(&argv, &ok, 0), "sleep-ms 10000"]);
    let mut cli = cli(&exe, Duration::from_millis(200));
    assert!(matches!(
        help::send(&mut cli, H, "q"),
        Err(ErrorKind::CliTimeout)
    ));
}
