//! D5 ruling: the empty Orca install dir default lives in test support only. A production
//! `pernixd` resolves none unless `--orca-install-dir` is passed.

mod support;

use support::Daemon;
#[cfg(unix)]
use support::{Proc, Scratch, peer_json};

/// `daemon.orcaInstallDir` of a real `pernixd run` over scratch state, started with `extra`.
#[cfg(unix)]
fn reported(tag: &str, extra: &[&std::ffi::OsStr]) -> serde_json::Value {
    let s = Scratch::new(tag);
    let data = s.root.join("data");
    let mut p = Proc::spawn(&s, &data, extra);
    p.wait_up();
    peer_json(&data, "/api/system")["daemon"]["orcaInstallDir"].clone()
}

#[cfg(unix)]
#[test]
fn pernixd_resolves_no_install_dir_without_flag() {
    assert_eq!(reported("inst-none", &[]), serde_json::Value::Null);
}

#[cfg(unix)]
#[test]
fn pernixd_install_dir_comes_from_flag() {
    let dir = std::env::temp_dir().join("pernix-flag-install-dir");
    let got = reported(
        "inst-flag",
        &["--orca-install-dir".as_ref(), dir.as_os_str()],
    );
    assert_eq!(got, dir.to_str().expect("utf-8"));
}

#[test]
fn scratch_default_is_test_support_only() {
    let d = Daemon::new("inst-default");
    let dir = d.orca_install_dir.as_deref().expect("support default");
    assert_eq!(dir, d.scratch.root.join("orca-install"));
    assert!(
        std::fs::read_dir(dir).expect("dir").next().is_none(),
        "empty"
    );
    // The `pernixd` bin is `src/main.rs` alone; it never names test support.
    assert!(!include_str!("../src/main.rs").contains("support"));
}
