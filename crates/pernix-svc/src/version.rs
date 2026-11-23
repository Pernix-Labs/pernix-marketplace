//! R4.1: `pernixd --version` probe, and the bounded run helper shared with `exec.rs`.

use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::manager::SvcError;

pub const PROBE_BOUND: Duration = Duration::from_secs(5);

/// Runs `cmd` with stdin null and output captured; kills it past `bound` (`TimedOut`).
pub(crate) fn run_bounded(cmd: &mut Command, bound: Duration) -> io::Result<Output> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let drain = |p: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = p {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        })
    };
    let out = drain(child.stdout.take().map(|p| Box::new(p) as _));
    let err = drain(child.stderr.take().map(|p| Box::new(p) as _));
    let deadline = Instant::now() + bound;
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("no exit within {} s", bound.as_secs()),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Ok(Output {
        status,
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}

/// `<exe> --version` → `X.Y.Z` from the `pernixd X.Y.Z` line.
pub fn probe(exe: &Path) -> Result<String, SvcError> {
    probe_within(exe, PROBE_BOUND)
}

fn probe_within(exe: &Path, bound: Duration) -> Result<String, SvcError> {
    let fail = |detail: String| SvcError::Op {
        op: "version",
        detail: format!("{}: {detail}", exe.display()),
    };
    let out =
        run_bounded(Command::new(exe).arg("--version"), bound).map_err(|e| fail(e.to_string()))?;
    if !out.status.success() {
        return Err(fail(format!("exit {}", out.status)));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim()
        .strip_prefix("pernixd ")
        .filter(|v| !v.is_empty() && !v.contains(char::is_whitespace))
        .map(str::to_owned)
        .ok_or_else(|| fail(format!("unexpected output {:?}", text.trim())))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    fn script(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn probe_cases() {
        let dir = std::env::temp_dir().join(format!("pernix-svc-version-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = script(&dir, "ok", "echo 'pernixd 0.0.1'");
        assert_eq!(probe(&ok).unwrap(), "0.0.1");
        let other = script(&dir, "other", "echo 'pernix 0.0.1'");
        assert!(probe(&other).is_err());
        let failing = script(&dir, "failing", "exit 3");
        assert!(probe(&failing).is_err());
        let hung = script(&dir, "hung", "exec sleep 30");
        let t = Instant::now();
        let e = probe_within(&hung, Duration::from_millis(300)).unwrap_err();
        assert!(t.elapsed() < Duration::from_secs(5), "{e}");
        assert!(e.to_string().contains("no exit within"), "{e}");
        assert!(probe(&dir.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
