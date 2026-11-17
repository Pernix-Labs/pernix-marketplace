fn run(args: &[&str]) -> std::process::Output {
    let home = std::env::temp_dir().join(format!(
        "pernix-test-{}-{}",
        std::process::id(),
        args.join("_")
    ));
    std::fs::create_dir_all(&home).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .env_clear() // no CLAUDE_CONFIG_DIR, no ORCA_*, nothing inherited (R5.3)
        .env("HOME", &home)
        .env("USERPROFILE", &home) // harmless off Windows
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&home);
    out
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
