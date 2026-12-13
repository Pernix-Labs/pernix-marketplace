//! Real `KERN_PROCARGS2` layout through `Os::exec_env` (macOS). Lives outside `src` because it
//! spawns a child; the engine and api sources spawn nothing (`pernix-daemon/tests/nospawn.rs`).
#![cfg(target_os = "macos")]

use std::os::unix::process::CommandExt;
use std::time::Duration;

use pernix_api::peer::{ORCA_ENV, Os, ProcInfo};

/// Temp dir `pernix-<tag>-<pid>` removed on drop, also after a panic.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("pernix-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Child for `procargs_live_alignment`.
#[test]
#[ignore = "spawned by procargs_live_alignment"]
fn procargs_child() {
    std::thread::sleep(Duration::from_secs(5));
}

/// Exec paths of every length mod 8, empty `argv[0]`, the handle as the first env var. The
/// child is this test binary: Apple platform binaries (`/bin/sleep`) do not expose their env to
/// `KERN_PROCARGS2`.
#[test]
fn procargs_live_alignment() {
    let exe = std::env::current_exe().unwrap();
    let dir = Scratch::new("procargs");
    for n in 1..=8 {
        let link = dir.join("s".repeat(n));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&exe, &link).unwrap();
        let mut child = std::process::Command::new(&link)
            .arg0("")
            .args(["--ignored", "--exact", "procargs_child"])
            .env_clear()
            .env(ORCA_ENV, "term_live")
            .env("Z", "1") // sorts after the handle: the handle is env[0]
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // Until exec, the child still shows this process's args.
        let got = (0..200).find_map(|_| {
            let env = Os.exec_env(child.id()).ok().flatten();
            if env.and_then(|e| e.handle).as_deref() == Some("term_live") {
                return Some(());
            }
            std::thread::sleep(Duration::from_millis(10));
            None
        });
        let _ = child.kill();
        let _ = child.wait();
        assert!(got.is_some(), "path len {n}");
    }
}
