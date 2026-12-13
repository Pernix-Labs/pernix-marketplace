//! R10.1, R10.2: tests reach `orca` only through `PERNIX_TEST_ORCA` in a fake-feature build.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pernix_cli::Env;
use pernix_cli::orca_write::orca_source;

/// Scratch dir removed on drop, also after a panic.
struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const EXE: &str = if cfg!(windows) { "orca.exe" } else { "orca" };
const APP: &str = "Applications/Orca.app/Contents/Resources/bin";

fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("pernix-tripwire-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

/// A `PATH` dir and a scratch `HOME` that both hold an `orca` the normal build would find.
fn planted(dir: &Path) -> Env {
    let bin = dir.join("bin");
    let app = dir.join(APP);
    for d in [&bin, &app] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join(EXE), b"").unwrap();
    }
    Env {
        path: Some(bin.into_os_string()),
        home: Some(dir.as_os_str().to_owned()),
        ..Env::default()
    }
}

#[test]
fn orca_source_needs_fake_feature() {
    let dir = scratch("source");
    let fake: PathBuf = dir.join("fake-orca");
    let mut env = planted(&dir);
    env.pernix_test_orca = Some(fake.clone().into_os_string());

    // Fake build: the injection, nothing else.
    assert_eq!(orca_source(true, &env), Some(fake));
    // Normal build: the injection is ignored, `PATH` wins.
    assert_eq!(orca_source(false, &env), Some(dir.join("bin").join(EXE)));

    // A relative injection is refused.
    env.pernix_test_orca = Some(OsString::from("fake-orca"));
    assert_eq!(orca_source(true, &env), None);
}

#[test]
fn test_env_resolves_no_orca() {
    // The item-start harness, with every fake-tool persona the suite installs.
    let (d, fakes, orca, _repo) = common::start_world("orca-tripwire");
    common::fakes(
        &fakes,
        &["gh", "git", "open", "xdg-open", "rundll32", "agy"],
    );
    let path = common::harness_path(&fakes);
    let home = d.scratch.root.join("home");
    for dir in std::env::split_paths(&path).chain([home.join(APP)]) {
        for exe in ["orca", "orca.exe"] {
            assert!(!dir.join(exe).exists(), "harness puts {exe} in {dir:?}");
        }
    }
    // `/Applications/Orca.app` exists on dev Macs; the harness must add nothing to it.
    assert_eq!(
        pernix_orca::resolve_cli(Some(&path), Some(home.as_os_str())),
        pernix_orca::resolve_cli(None, None)
    );
    // The daemon of that harness: its Orca child env (reader fallback, doorbell) adds no
    // `orca`, and its Opts configure the scratch fake, so nothing falls back to the app bundle
    // (watch-doorbell R10.2).
    common::support::assert_harness_resolves_no_orca(&d);

    // The spec and worker commands in that harness, without the injection: the local error
    // names `orca`, nothing runs (spec-engine R14.1, R14.2).
    let env = common::fm_env(&d, None);
    for (args, code, line) in [
        (
            &["spec", "materialize", "it_0000000000"][..],
            5,
            "orca not found: install Orca or put orca on PATH\n",
        ),
        (
            &["worker", "dispose", "ctx_000000000001"],
            2,
            "pernix worker: orca CLI not found\n",
        ),
    ] {
        let o = common::pernix(&d, &fakes, args, &common::env_ref(&env));
        assert_eq!(o.status.code(), Some(code), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&o.stderr), line, "{args:?}");
    }
    assert!(
        !orca.parent().unwrap().join("fake-orca.log").exists(),
        "fake orca ran"
    );

    // A fake build never reads `PATH`, `HOME` or `/Applications/Orca.app` for `orca`.
    let dir = scratch("resolve");
    let env = planted(&dir);
    assert_eq!(orca_source(true, &env), None);
}
