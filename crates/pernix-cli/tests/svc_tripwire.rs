//! C5 tripwire: the real `pernix` test binary can never reach a service manager. Env cleared,
//! scratch HOME, and a scratch PATH whose `launchctl`/`schtasks`/`systemctl`/`reg` scripts
//! write a marker if anything ever runs them.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

/// Scratch root removed on drop, also after a panic.
struct Scratch(std::path::PathBuf);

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

#[test]
fn binary_refuses_real_managers() {
    // A live build would reach the real launchctl (absolute paths bypass the scratch PATH):
    // such a build cannot compile this test.
    const {
        assert!(
            !pernix_svc::LIVE,
            "never build this test with PERNIX_LIVE_SVC"
        )
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        Scratch(std::env::temp_dir().join(format!("pnx-trip-{}-{nanos}", std::process::id())));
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
    assert!(e.is_empty(), "{e}");

    // With an install record each verb reaches `pernix_svc::select` and is refused there.
    let data = home.join(".pernix");
    assert!(
        !data.join("service.json").exists(),
        "install/uninstall wrote service.json"
    );
    std::fs::create_dir_all(&data).unwrap();
    let rec = format!(
        r#"{{"schema":1,"manager":"{}","name":"pernixd","definition":"{}","binDir":"{}","version":"0.0.1","protocol":1,"enabled":true,"installedAt":0}}"#,
        if cfg!(target_os = "macos") {
            "launchd"
        } else {
            "systemd"
        },
        root.join("def").display(),
        home.join(".local/bin").display(),
    );
    std::fs::write(data.join("service.json"), &rec).unwrap();
    for verb in ["start", "stop", "restart"] {
        let (c, e) = run(&["daemon", verb]);
        assert_eq!((c, e.as_str()), (Some(5), not_live), "{verb}");
    }
    let (c, e) = run(&["daemon", "status"]);
    assert_eq!(c, Some(3), "{e}");
    assert_eq!(
        std::fs::read_to_string(data.join("service.json")).unwrap(),
        rec
    );

    assert!(
        !marker.exists(),
        "a manager tool ran: {:?}",
        std::fs::read_to_string(&marker)
    );
    for p in ["Library/LaunchAgents", ".config/systemd", ".local/bin"] {
        assert!(!home.join(p).exists(), "{p} created");
    }
}
