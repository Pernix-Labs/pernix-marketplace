//! Shared integration-test support: scratch dirs, fixture path, fake `orca` CLI.
#![allow(dead_code)] // each test binary uses a subset

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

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
    let mut cfg = cfg_lines.join("\n");
    cfg.push('\n');
    fs::write(bin.join("fake-orca.cfg"), cfg).expect("write fake-orca.cfg");
    exe
}
