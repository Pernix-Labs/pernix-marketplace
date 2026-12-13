/// Scratch HOME removed on drop, also after a panic.
struct Home(std::path::PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> std::process::Output {
    run_env(args, &[])
}

fn run_env(args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
    // One dir per call: parallel tests may pass the same args (two run `--help`).
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let home = Home(std::env::temp_dir().join(format!(
        "pernix-test-{}-{}-{}",
        std::process::id(),
        CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        args.join("_")
            .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_")
    )));
    std::fs::create_dir_all(&home.0).unwrap();
    std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .env_clear() // no CLAUDE_CONFIG_DIR, no ORCA_*, nothing inherited (R5.3)
        .env("HOME", &home.0)
        .env("USERPROFILE", &home.0) // harmless off Windows
        .envs(env.iter().copied())
        .output()
        .unwrap()
}

#[test]
fn help_is_ok() {
    let out = run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("usage: cargo xtask <command>\n"));
    assert!(out.stderr.is_empty());
}

#[test]
fn bogus_is_usage() {
    let out = run(&["bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("usage: cargo xtask <command>\n"));
}

#[test]
fn help_lists_release_commands() {
    let out = run(&["--help"]);
    let text = String::from_utf8_lossy(&out.stdout);
    for cmd in ["tag-check", "dist", "sums", "manifest", "perf"] {
        assert!(
            text.contains(&format!("\n  {cmd} ")),
            "{cmd} missing from usage"
        );
    }
}

#[test]
fn dist_wrong_version_refused_before_cargo() {
    let out_dir = std::env::temp_dir().join(format!("pernix-test-{}-dist-out", std::process::id()));
    // No usable cargo: neither CARGO nor a PATH lookup (env_clear alone leaves execvp's default PATH).
    let gone = "/nonexistent-pernix-test";
    let cargo = format!("{gone}/cargo");
    let out = run_env(
        &[
            "dist",
            "--target",
            "aarch64-apple-darwin",
            "--version",
            "9.9.9",
            "--out",
            out_dir.to_str().unwrap(),
        ],
        &[("CARGO", &cargo), ("PATH", gone)],
    );
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    // A spawn would fail with "cannot run cargo" instead.
    assert!(
        err.starts_with("xtask: version 9.9.9 != workspace "),
        "{err}"
    );
    assert!(!out_dir.exists());
}

#[test]
fn tag_check_cli() {
    let ok = format!("v{}", env!("CARGO_PKG_VERSION"));
    assert_eq!(run(&["tag-check", &ok]).status.code(), Some(0));
    let bad = run(&["tag-check", "v9.9.9"]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stderr).starts_with("xtask: tag v9.9.9 != workspace "));
    assert_eq!(run(&["tag-check"]).status.code(), Some(2));
    assert_eq!(run(&["sums", "--bogus", "x"]).status.code(), Some(2));
}
