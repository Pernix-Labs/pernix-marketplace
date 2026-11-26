//! R10.1, R10.2: tests reach `orca` only through `PERNIX_TEST_ORCA` in a fake-feature build.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pernix_cli::Env;
use pernix_cli::orca_write::orca_source;

const EXE: &str = if cfg!(windows) { "orca.exe" } else { "orca" };

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pernix-tripwire-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A `PATH` dir and a scratch `HOME` that both hold an `orca` the normal build would find.
fn planted(dir: &Path) -> Env {
    let bin = dir.join("bin");
    let app = dir.join("Applications/Orca.app/Contents/Resources/bin");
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
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_env_resolves_no_orca() {
    let dir = scratch("resolve");
    // The harness `PATH` (fake-tool personas only) holds no `orca`.
    let fakes = dir.join("fakes");
    std::fs::create_dir_all(&fakes).unwrap();
    assert!(!fakes.join(EXE).exists());
    let harness = Env {
        path: Some(fakes.into_os_string()),
        home: Some(dir.as_os_str().to_owned()),
        ..Env::default()
    };
    assert_eq!(orca_source(true, &harness), None);

    // A fake build never reads `PATH`, `HOME` or `/Applications/Orca.app` for `orca`.
    let env = planted(&dir);
    assert_eq!(orca_source(true, &env), None);
    std::fs::remove_dir_all(&dir).unwrap();
}
