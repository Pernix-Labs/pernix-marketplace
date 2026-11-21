//! The fake CLI is built for integration tests through the self dev-dependency (`required-features`).

mod support;

use std::path::Path;

#[test]
fn fake_orca_bin_is_built() {
    assert!(Path::new(env!("CARGO_BIN_EXE_fake-orca")).is_file());
}

#[test]
fn fake_cli_copies_bin_and_cfg() {
    let s = support::Scratch::new("smoke");
    let exe = support::fake_cli(s.path(), &["reject-full"]);
    assert!(exe.is_file());
    let cfg = std::fs::read_to_string(exe.with_file_name("fake-orca.cfg")).unwrap();
    assert_eq!(cfg, "reject-full\n");
}

/// A fork from another thread while `fake_cli` copies inherits the copy's write fd until its
/// exec, so Linux refuses to exec the fresh copy (ETXTBSY) unless the helper waits it out.
/// Setting the uid makes std fork instead of posix_spawn, which widens that window.
#[cfg(target_os = "linux")]
#[test]
fn fake_cli_runs_at_once_while_other_threads_fork() {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::process::CommandExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let uid = std::fs::metadata(support::Scratch::new("smoke-uid").path())
        .unwrap()
        .uid();
    let stop = Arc::new(AtomicBool::new(false));
    let forkers: Vec<_> = (0..4)
        .map(|_| {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = std::process::Command::new("/bin/true").uid(uid).status();
                }
            })
        })
        .collect();
    let result = (0..200).try_for_each(|i| {
        let s = support::Scratch::new("smoke-etxtbsy");
        let exe = support::fake_cli(s.path(), &[]);
        std::process::Command::new(&exe)
            .output()
            .map(drop)
            .map_err(|e| format!("run {i}: {e}"))
    });
    stop.store(true, Ordering::Relaxed);
    forkers.into_iter().for_each(|t| t.join().unwrap());
    result.unwrap();
}
