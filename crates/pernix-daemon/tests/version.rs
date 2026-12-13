/// Scratch HOME removed on drop, also after a panic.
struct Home(std::path::PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> std::process::Output {
    let home = Home(std::env::temp_dir().join(format!(
        "pernix-test-{}-{}",
        std::process::id(),
        args.join("_")
    )));
    std::fs::create_dir_all(&home.0).unwrap();
    std::process::Command::new(env!("CARGO_BIN_EXE_pernixd"))
        .args(args)
        .env_clear() // no CLAUDE_CONFIG_DIR, no ORCA_*, nothing inherited (R5.3)
        .env("HOME", &home.0)
        .env("USERPROFILE", &home.0) // harmless off Windows
        .output()
        .unwrap()
}

const VERSION_LINE: &str = concat!("pernixd ", env!("CARGO_PKG_VERSION"), "\n");

fn assert_version(flag: &str) {
    let out = run(&[flag]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), VERSION_LINE);
    assert!(out.stderr.is_empty());
}

fn assert_usage(args: &[&str]) {
    let out = run(args);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(err.lines().count(), 1, "stderr: {err:?}");
}

#[test]
fn long_version() {
    assert_version("--version");
}

#[test]
fn short_version() {
    assert_version("-V");
}

#[test]
fn no_args_is_usage() {
    assert_usage(&[]);
}

#[test]
fn bogus_is_usage() {
    assert_usage(&["--bogus"]);
}
