//! R4, C3, C4: `pernix daemon install` over the recording fake; the fake's `start` runs the
//! installed scratch `pernixd` for real, so swap and identity checks run end to end.
#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::{Duration, Instant};

use support::Svc;

fn src_arg(s: &Svc) -> String {
    s.src.to_string_lossy().into_owned()
}

fn mode(p: &Path) -> u32 {
    std::fs::metadata(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .permissions()
        .mode()
        & 0o777
}

#[test]
fn fresh_install_registers_starts_and_records() {
    let s = Svc::new("inst-fresh");
    let o = s.install();
    let lines: Vec<&str> = o.out.lines().collect();
    assert!(
        lines[0].starts_with(concat!(
            "binaries: installed ",
            env!("CARGO_PKG_VERSION"),
            " to "
        )),
        "{o:?}"
    );
    assert!(lines[1].starts_with("definition: written "), "{o:?}");
    assert!(lines[2].ends_with(" loaded, enabled"), "{o:?}");
    let rec = s.record().expect("record");
    assert_eq!(rec.version, env!("CARGO_PKG_VERSION"));
    assert!(rec.enabled);
    let inst = s.instance().expect("daemon up");
    assert!(
        o.out.contains(&format!(
            "daemon: running pid {} boot {:016x}",
            inst.pid, inst.boot
        )),
        "{o:?}"
    );
    for n in ["pernixd", "pernix"] {
        assert_eq!(
            std::fs::read(s.bin.join(n)).unwrap(),
            std::fs::read(s.src.join(n)).unwrap()
        );
    }
    // launchd: enable first (a disabled label refuses bootstrap), then check it is unloaded.
    if cfg!(target_os = "macos") {
        assert_eq!(
            s.calls(),
            ["query", "enable", "query", "register", "enable", "start"]
        );
    } else {
        assert_eq!(s.calls(), ["query", "register", "enable", "start"]);
    }
    let st = s.fake_state();
    assert_eq!(st["enabled"], true, "{st}");
    let def = s.def();
    let file = def.file.expect("definition file");
    assert!(file.starts_with(&s.home), "definition under scratch HOME");
    let text = std::fs::read_to_string(&file).unwrap();
    if cfg!(target_os = "macos") {
        assert!(text.contains(pernix_svc::paths::LABEL), "{text}");
    } else {
        assert!(
            file.ends_with(pernix_svc::paths::UNIT),
            "{}",
            file.display()
        );
        assert!(text.contains("run --service systemd"), "{text}");
    }
}

#[test]
fn upgrade_replaces_bytes_and_boot() {
    let s = Svc::new("inst-upgrade");
    s.install();
    let old = s.instance().expect("old daemon");
    std::fs::write(s.src.join("pernix"), b"pernix cli placeholder v2\n").unwrap();
    let o = s.install();
    assert!(
        o.out.starts_with(concat!(
            "binaries: replaced ",
            env!("CARGO_PKG_VERSION"),
            " with ",
            env!("CARGO_PKG_VERSION"),
            " in "
        )),
        "{o:?}"
    );
    assert!(o.out.contains("definition: unchanged"), "{o:?}");
    let new = s.instance().expect("new daemon");
    assert_ne!(new.boot, old.boot);
    assert_ne!(new.pid, old.pid);
    Svc::wait_dead(old.pid);
    assert_eq!(
        std::fs::read(s.bin.join("pernix")).unwrap(),
        b"pernix cli placeholder v2\n"
    );
    for n in ["pernixd.old", "pernix.old", "pernixd.new", "pernix.new"] {
        assert!(!s.bin.join(n).exists(), "{n} left");
    }
}

/// macOS upgrade report 2026-12-04: the fake's launchd keeps the label loaded for 3 queries
/// after `bootout` and refuses `bootstrap` meanwhile, and while the label is disabled.
#[cfg(target_os = "macos")]
#[test]
fn upgrade_waits_for_launchd_unload() {
    let s = Svc::new("inst-ld-unload");
    s.install();
    let old = s.instance().expect("old daemon");
    s.faults("unload-polls 3\n");
    s.clear_calls();
    std::fs::write(s.src.join("pernix"), b"pernix cli placeholder v2\n").unwrap();
    let o = s.install();
    assert!(
        o.out.contains("registration: launchd loaded, enabled"),
        "{o:?}"
    );
    let new = s.instance().expect("new daemon");
    assert_ne!(new.boot, old.boot);
    // halt takes the graceful or the manager-stop path by timing: check the order that matters.
    let calls = s.calls();
    assert!(calls.iter().all(|c| !c.ends_with('!')), "{calls:?}");
    let at = |op: &str| calls.iter().position(|c| c == op).expect(op);
    assert!(at("enable") < at("unregister"), "{calls:?}");
    assert_eq!(
        calls[calls.len() - 4..],
        ["query", "register", "enable", "start"],
        "{calls:?}"
    );
}

#[test]
fn second_install_is_a_no_op() {
    let s = Svc::new("inst-noop");
    s.install();
    let before = s.instance().expect("daemon");
    let file = s.def().file.expect("definition");
    let mtime = std::fs::metadata(&file).unwrap().modified().unwrap();
    s.clear_calls();
    let o = s.install();
    assert!(o.out.starts_with("unchanged\n"), "{o:?}");
    assert_eq!(s.instance().expect("daemon").boot, before.boot);
    assert_eq!(s.calls(), ["query"], "nothing but the one query");
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), mtime);
}

#[test]
fn rollback_start_restores_running_old() {
    let s = Svc::new("inst-rollback");
    s.install();
    let old = s.instance().expect("old daemon");
    let bin_before: Vec<Vec<u8>> = ["pernixd", "pernix"]
        .iter()
        .map(|n| std::fs::read(s.bin.join(n)).unwrap())
        .collect();
    std::fs::write(s.src.join("pernix"), b"pernix cli placeholder v2\n").unwrap();
    s.clear_calls();
    // One-shot: the new start spawns nothing, the rollback start runs the old daemon again.
    s.faults("start-noop\n");
    let o = s.cli(&["daemon", "install", "--from", &src_arg(&s)]);
    assert_eq!(o.code, 5, "{o:?}");
    assert!(
        o.err.starts_with("install failed at identity: ")
            && o.err
                .contains(concat!("rolled back to ", env!("CARGO_PKG_VERSION"))),
        "{o:?}"
    );
    let bin_after: Vec<Vec<u8>> = ["pernixd", "pernix"]
        .iter()
        .map(|n| std::fs::read(s.bin.join(n)).unwrap())
        .collect();
    assert_eq!(bin_after, bin_before, "bin dir byte-equal");
    let calls = s.calls();
    assert_eq!(
        calls.iter().filter(|c| *c == "start").count(),
        2,
        "{calls:?}"
    );
    // Rollback does not wait for the restarted old binary; the killed one left its record.
    let back = s.wait_instance(|r| r.boot != old.boot);
    assert!(Svc::alive(back.pid));
    // The process runs the restored old binary, not the new one renamed away under it.
    let st = s.fake_state();
    assert_eq!(st["child"], back.pid, "{st}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let ino = std::fs::metadata(s.bin.join("pernixd")).unwrap().ino();
        assert_eq!(st["child_ino"], ino, "{st}");
    }
    assert_eq!(
        s.record().expect("record").version,
        env!("CARGO_PKG_VERSION")
    );
}

#[test]
fn lock_busy_exits_75_and_changes_nothing() {
    let s = Svc::new("inst-busy");
    std::fs::create_dir_all(&s.data).unwrap();
    let _held = pernix_svc::InstallLock::acquire(&s.data, "test holder").expect("lock");
    let o = s.cli(&["daemon", "install", "--from", &src_arg(&s)]);
    assert_eq!(o.code, 75, "{o:?}");
    assert!(
        o.err.starts_with(&format!(
            "another install is in progress (pid {}, test holder, ",
            std::process::id()
        )) && o.err.ends_with("); nothing changed\n"),
        "{o:?}"
    );
    assert!(!s.bin.exists());
    assert!(s.record().is_none());
    assert_eq!(s.calls(), Vec::<String>::new());
}

#[test]
fn version_probe_mismatch_exits_2() {
    let s = Svc::new("inst-version");
    // Written beside src/, then copied in by `cp`: no fd of this process ever writes src/pernixd.
    let script = s.src.with_file_name("pernixd.sh");
    std::fs::write(&script, "#!/bin/sh\necho 'pernixd 9.9.9'\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    support::cp(&script, &s.src.join("pernixd"));
    let o = s.cli(&["daemon", "install", "--from", &src_arg(&s)]);
    assert_eq!(o.code, 2, "{o:?}");
    assert!(
        o.err.contains(concat!(
            "--version prints 9.9.9, pernix is ",
            env!("CARGO_PKG_VERSION")
        )),
        "{o:?}"
    );
    assert!(!s.bin.exists());
    assert!(s.calls().is_empty());
}

#[test]
fn file_modes() {
    let s = Svc::new("inst-modes");
    s.install();
    // The daemon's logger creates the log on start.
    let log = pernix_svc::paths::log_file(&s.data);
    let end = Instant::now() + Duration::from_secs(30);
    while !log.exists() {
        assert!(Instant::now() < end, "no log file");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(mode(&s.def().file.expect("definition")), 0o644);
    for f in [
        s.data.join("service.json"),
        s.data.join("install.lock"),
        s.data.join("run").join("pernixd.pid"),
        log,
    ] {
        assert_eq!(mode(&f), 0o600, "{}", f.display());
    }
    for d in [s.data.join("logs"), s.data.join("run")] {
        assert_eq!(mode(&d), 0o700, "{}", d.display());
    }
    for b in ["pernixd", "pernix"] {
        assert_eq!(mode(&s.bin.join(b)), 0o755, "{b}");
    }
}

/// R11.4: `--json` of a skipped install.
#[test]
fn flagged_install_json_skipped() {
    let s = Svc::new("inst-skip-json");
    std::fs::create_dir_all(&s.data).unwrap();
    std::fs::write(
        s.data.join("uninstalled"),
        "uninstalled by pernix daemon uninstall at 1\n",
    )
    .unwrap();
    let o = s.cli(&[
        "--json",
        "daemon",
        "install",
        "--from",
        &src_arg(&s),
        "--respect-uninstall",
    ]);
    assert_eq!(o.code, 0, "{o:?}");
    let v: serde_json::Value = serde_json::from_str(&o.out).unwrap();
    assert_eq!(v["verb"], "install", "{v}");
    assert_eq!(v["skipped"], true, "{v}");
    assert_eq!(
        v["lines"],
        serde_json::json!(["skipped: uninstalled by the user"])
    );
    assert!(!s.bin.exists());
    assert!(s.record().is_none());
    assert!(s.calls().is_empty());
}
