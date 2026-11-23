//! C5 tripwire: the real `pernix` test binary can never reach a service manager. Env cleared,
//! scratch HOME, and a scratch PATH whose `launchctl`/`schtasks`/`systemctl`/`reg` scripts
//! write a marker if anything ever runs them.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

#[test]
fn binary_refuses_real_managers() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("pnx-trip-{}-{nanos}", std::process::id()));
    let home = root.join("home");
    let path = root.join("path");
    let src = root.join("src");
    let marker = root.join("marker");
    for d in [&home, &path, &src] {
        std::fs::create_dir_all(d).unwrap();
    }
    for tool in [
        "launchctl",
        "schtasks",
        "schtasks.exe",
        "systemctl",
        "reg",
        "reg.exe",
    ] {
        let p = path.join(tool);
        std::fs::write(
            &p,
            format!("#!/bin/sh\necho {tool} \"$@\" >> '{}'\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(src.join("pernixd"), "x").unwrap();
    std::fs::write(src.join("pernix"), "x").unwrap();

    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_pernix"))
            .args(args)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", &path)
            .output()
            .expect("run pernix");
        (
            o.status.code(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    };
    let src_arg = src.to_string_lossy().into_owned();
    let not_live = "built without live service managers; build with PERNIX_LIVE_SVC=1\n";
    let (c, e) = run(&["daemon", "install", "--from", &src_arg]);
    assert_eq!((c, e.as_str()), (Some(5), not_live));
    let (c, e) = run(&["daemon", "uninstall"]);
    assert_eq!((c, e.as_str()), (Some(5), not_live));
    for verb in ["start", "stop", "restart"] {
        let (c, e) = run(&["daemon", verb]);
        assert_eq!(
            (c, e.as_str()),
            (Some(5), "not installed; run pernix daemon install\n"),
            "{verb}"
        );
    }
    let (c, e) = run(&["daemon", "status"]);
    assert_eq!(c, Some(3), "{e}");
    assert!(e.ends_with("; next: pernix daemon install\n"), "{e}");

    assert!(
        !marker.exists(),
        "a manager tool ran: {:?}",
        std::fs::read_to_string(&marker)
    );
    for p in ["Library/LaunchAgents", ".config/systemd", ".local/bin"] {
        assert!(!home.join(p).exists(), "{p} created");
    }
    assert!(!Path::new(&home.join(".pernix").join("service.json")).exists());
    std::fs::remove_dir_all(&root).unwrap();
}
