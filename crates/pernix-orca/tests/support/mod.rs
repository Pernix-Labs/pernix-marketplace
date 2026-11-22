//! Shared integration-test support: scratch dirs, fixture path, fake `orca` CLI.
#![allow(dead_code)] // each test binary uses a subset

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

/// Temp dir removed on drop.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pernix-orca-{tag}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        Scratch(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Repo-root `tests/fixtures/orca`.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/orca"
    ))
}

/// Copies the fake CLI to `<dir>/bin/orca[.exe]` with `fake-orca.cfg` (`cfg_lines`) beside it.
pub fn fake_cli(dir: &Path, cfg_lines: &[&str]) -> PathBuf {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("create bin dir");
    let exe = bin.join(format!("orca{}", std::env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_fake-orca"), &exe).expect("copy fake-orca");
    // A fork from another test thread may still hold the copy's write fd until its exec, so
    // exec fails with ETXTBSY. One clean exec proves no writer is left.
    let mut tries = 0;
    while let Err(e) = Command::new(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        assert!(
            e.kind() == ErrorKind::ExecutableFileBusy && tries < 1000,
            "probe fake-orca: {e}"
        );
        tries += 1;
        thread::sleep(Duration::from_millis(1));
    }
    let _ = fs::remove_file(bin.join("fake-orca.log")); // the probe's own log line
    let mut cfg = cfg_lines.join("\n");
    cfg.push('\n');
    fs::write(bin.join("fake-orca.cfg"), cfg).expect("write fake-orca.cfg");
    exe
}
