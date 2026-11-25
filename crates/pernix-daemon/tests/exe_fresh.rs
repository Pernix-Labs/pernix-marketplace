//! R10.2: `run_fresh` rides out ETXTBSY on an executable another thread still holds open for write.
#![cfg(target_os = "linux")]

mod support;

use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::Duration;

use support::Scratch;
use support::exe::run_fresh;

#[test]
fn run_fresh_retries_busy_exe() {
    let s = Scratch::new("exe-fresh");
    let stub = s.root.join("stub");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n").expect("stub");
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).expect("chmod");

    let (tx, rx) = std::sync::mpsc::channel();
    let path = stub.clone();
    let holder = std::thread::spawn(move || {
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("open for write");
        tx.send(()).expect("signal");
        std::thread::sleep(Duration::from_millis(200));
        drop(f);
    });
    rx.recv().expect("fd held");

    let busy = Command::new(&stub)
        .status()
        .expect_err("exec while write fd held");
    assert_eq!(
        busy.kind(),
        std::io::ErrorKind::ExecutableFileBusy,
        "{busy}"
    );
    let ok = run_fresh(&mut Command::new(&stub)).expect("run_fresh after release");
    assert!(ok.success());

    holder.join().expect("holder");
    let _ = std::fs::remove_dir_all(&s.root);
}
