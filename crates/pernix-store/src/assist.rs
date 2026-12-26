//! Assist run (expert-settings D1, D5): headless `claude -p` in an empty temp dir, prompt on
//! stdin, cleared env. Cancel or drop ends the whole process tree, reaps it and deletes the dir.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::child::{self, NO_LIMIT, Out, Spawned};

/// Env the run keeps; every other variable is cleared (D1).
#[cfg(not(windows))]
const KEEP: &[&str] = &["HOME", "PATH", "USER", "LANG", "TMPDIR"];
#[cfg(windows)]
const KEEP: &[&str] = &[
    "HOME",
    "PATH",
    "USER",
    "LANG",
    "TMPDIR",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "SystemRoot",
];

/// An open run. [`Run::wait`] or drop: the tree is ended, reaped, the dir deleted.
pub struct Run {
    spawned: Option<Spawned>,
    dir: PathBuf,
}

impl Run {
    /// Starts `exe` (claude, a fake in tests) with the D1 arguments; `system` goes to a file
    /// beside the empty working dir, `prompt` to stdin.
    pub fn start(exe: &Path, system: &str, prompt: &str, schema: &str) -> io::Result<Run> {
        let dir = temp_dir()?;
        let mut run = Run { spawned: None, dir };
        let system_file = run.dir.join("system.txt");
        let work = run.dir.join("work");
        std::fs::write(&system_file, system)?;
        std::fs::create_dir(&work)?;
        let mut cmd = Command::new(exe);
        cmd.args(["-p", "--safe-mode", "--model", "haiku", "--effort", "low"])
            .args(["--tools", "", "--permission-mode", "dontAsk"])
            .args(["--permission-prompts", "none", "--output-format", "json"])
            .arg("--json-schema")
            .arg(schema)
            .arg("--system-prompt-file")
            .arg(&system_file)
            .current_dir(&work)
            .env_clear();
        for k in KEEP {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        run.spawned = Some(child::spawn(cmd, Some(prompt.as_bytes()), true)?);
        Ok(run)
    }

    /// The run's temp dir, gone once the run is reaped.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn pid(&self) -> Option<u32> {
        self.spawned.as_ref().map(Spawned::id)
    }

    /// Blocks until exit or `cancel`; `Ok(None)` = cancelled. Either way the tree is gone and
    /// the dir deleted when this returns.
    pub fn wait(mut self, cancel: &AtomicBool) -> io::Result<Option<Out>> {
        match self.spawned.take() {
            Some(s) => s.wait(NO_LIMIT, Some(cancel)),
            None => Ok(None),
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Some(s) = self.spawned.take() {
            let _ = s.wait(Duration::ZERO, None);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A new owner-only `pernix-assist-*` dir under the OS temp dir.
fn temp_dir() -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "pernix-assist-{}-{nanos:08x}-{n}",
            std::process::id()
        ));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        match b.create(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            r => return r.map(|()| dir),
        }
    }
}
