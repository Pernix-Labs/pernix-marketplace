//! CLI test harness (design "Testing Strategy", DC8): the P5 daemon `support` reused in place,
//! `fake-tool` copies as the only programs on `PATH`, and `pernix` run with a cleared env.
#![allow(dead_code)] // each test binary uses a subset

#[path = "../../../pernix-daemon/tests/support/mod.rs"]
pub mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use support::Daemon;

/// Copies the built `fake-tool` (ancestor scan of the test exe, like `fake_orca`) into `dir` once
/// per persona (`gh`, `git`, `open`, `xdg-open`, `rundll32`; `.exe` on Windows).
pub fn fakes(dir: &Path, personas: &[&str]) {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-tool{}", std::env::consts::EXE_SUFFIX);
    let built = exe
        .ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-tool not built: run `cargo test --workspace`");
    std::fs::create_dir_all(dir).expect("fakes dir");
    for p in personas {
        let to = dir.join(format!("{p}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(&built, to).expect("copy fake-tool");
    }
}

/// Runs `pernix --data-dir <d.data> <args>` with `env_clear()`, scratch `HOME`/`USERPROFILE`,
/// `PATH` = `fakes` only, plus `extra_env`. Asserts the CLI token is in neither stdout nor stderr.
pub fn pernix(d: &Daemon, fakes: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let home: PathBuf = d.scratch.root.join("home");
    let out = Command::new(env!("CARGO_BIN_EXE_pernix"))
        .arg("--data-dir")
        .arg(&d.data)
        .args(args)
        .env_clear()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", fakes)
        .envs(extra_env.iter().copied())
        .output()
        .expect("spawn pernix");
    if let Ok(token) = std::fs::read_to_string(d.data.join("cli.token")) {
        let token = token.trim();
        assert!(!token.is_empty(), "empty cli.token");
        for (name, bytes) in [("stdout", &out.stdout), ("stderr", &out.stderr)] {
            assert!(
                !String::from_utf8_lossy(bytes).contains(token),
                "CLI token leaked on {name} of pernix {args:?}"
            );
        }
    }
    out
}

/// Lines of `<fakes>/calls.jsonl`, empty when nothing ran.
pub fn calls(fakes: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(fakes.join("calls.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).expect("calls.jsonl line"))
        .collect()
}
