//! The harness itself: `fake-tool` personas, scripts and `calls.jsonl`.

mod common;

use std::process::Command;

use common::support::Scratch;

#[test]
fn fake_tool_answers_from_its_script_and_logs_every_call() {
    let s = Scratch::new("harness");
    let bin = s.root.join("fakes");
    common::fakes(&bin, &["gh", "git", "open", "xdg-open", "rundll32"]);
    std::fs::write(
        bin.join("gh.script"),
        "auth token --hostname github.com\t0\tfake-token-1\napi x\t1\t\n",
    )
    .expect("gh.script");
    let gh = bin.join(format!("gh{}", std::env::consts::EXE_SUFFIX));
    let run = |args: &[&str], env: &[(&str, &str)]| {
        Command::new(&gh)
            .args(args)
            .env_clear()
            .envs(env.iter().copied())
            .output()
            .expect("run fake gh")
    };

    let out = run(&["auth", "token", "--hostname", "github.com"], &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "fake-token-1\n");

    let out = run(
        &["api", "x"],
        &[("GH_TOKEN", "t0k"), ("GH_PROMPT_DISABLED", "1")],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());

    let out = run(&["nope"], &[]);
    assert_eq!(out.status.code(), Some(2));

    let calls = common::calls(&bin);
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0]["prog"], "gh");
    assert_eq!(calls[0]["args"][0], "auth");
    assert_eq!(calls[0]["env"], serde_json::json!({}));
    assert_eq!(
        calls[1]["env"],
        serde_json::json!({"GH_TOKEN": true, "GH_PROMPT_DISABLED": "1"})
    );
    assert!(
        !std::fs::read_to_string(bin.join("calls.jsonl"))
            .unwrap()
            .contains("t0k")
    );

    // A persona without a script answers nothing it was not told.
    let open = bin.join(format!("open{}", std::env::consts::EXE_SUFFIX));
    let out = Command::new(open)
        .arg("https://x.invalid")
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(common::calls(&bin)[3]["prog"], "open");
}
