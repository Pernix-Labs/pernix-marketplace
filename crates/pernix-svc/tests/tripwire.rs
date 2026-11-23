//! Tripwire (R3, C5): no test build can reach a real service manager.

use std::path::{Path, PathBuf};

use pernix_svc::{Kind, LIVE, SvcError, select};

#[test]
#[allow(
    clippy::assertions_on_constants,
    reason = "a runtime check, so a live build still compiles (CI live clippy) and fails here"
)]
fn not_live() {
    assert!(
        !LIVE,
        "pernix-svc test build has live service managers (PERNIX_LIVE_SVC=1)"
    );
}

#[test]
fn select_refuses_without_fake() {
    for kind in Kind::ALL {
        assert!(
            matches!(select(kind, None), Err(SvcError::NotLive)),
            "{kind:?}"
        );
    }
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn executor_is_only_spawner() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);
    assert!(files.iter().any(|f| f.ends_with("exec.rs")));
    let needles = ["launchctl", "schtasks", "systemctl", "reg.exe"];
    for f in files {
        if f.ends_with("argv.rs") || f.ends_with("exec.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap().to_ascii_lowercase();
        for n in needles {
            assert!(!text.contains(n), "{} names {n}", f.display());
        }
    }
}

#[test]
fn workflows_never_build_live_tests() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut seen = 0;
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if !p.extension().is_some_and(|x| x == "yml" || x == "yaml") {
            continue;
        }
        for (i, line) in std::fs::read_to_string(&p).unwrap().lines().enumerate() {
            if line.contains("PERNIX_LIVE_SVC") {
                seen += 1;
                assert!(
                    line.contains("cargo clippy")
                        && !line.contains("cargo test")
                        && !line.contains("cargo run")
                        && !line.contains("cargo build"),
                    "{}:{}: PERNIX_LIVE_SVC outside a compile-only clippy line",
                    p.display(),
                    i + 1
                );
            }
        }
    }
    assert!(
        seen >= 1,
        "the live clippy step is missing from the workflows"
    );
}
