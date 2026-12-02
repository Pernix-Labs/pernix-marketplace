//! Hanging remote (design "Testing Strategy", Harness): `fake-upload-pack` gated by a loopback
//! TCP listener. The fake connects and writes `started`, then waits for `go` or `fail`. Dropping
//! `Held` or `HeldRemote` closes the sockets, so the fake exits on every test exit path (R6.7).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use super::PROC_WAIT;

/// Listener on `127.0.0.1:0` whose port is in `<bare>/fake-remote.port`.
pub struct HeldRemote {
    listener: TcpListener,
    accepted: AtomicUsize,
}

/// One fake held after `started`; answer with [`Held::release`] or [`Held::fail`].
pub struct Held(TcpStream);

impl HeldRemote {
    pub async fn new(bare: &Path) -> HeldRemote {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind held");
        let port = listener.local_addr().expect("held addr").port();
        std::fs::write(bare.join("fake-remote.port"), port.to_string()).expect("port file");
        HeldRemote {
            listener,
            accepted: AtomicUsize::new(0),
        }
    }

    /// Accepts the next fake and reads `started`. `PROC_WAIT` is a failure ceiling only.
    pub async fn started(&self) -> Held {
        tokio::time::timeout(PROC_WAIT, async {
            let (mut s, _) = self.listener.accept().await.expect("accept fake");
            self.accepted.fetch_add(1, Ordering::SeqCst);
            let mut line = String::new();
            BufReader::new(&mut s)
                .read_line(&mut line)
                .await
                .expect("read started");
            assert_eq!(line, "started\n");
            Held(s)
        })
        .await
        .expect("fake-upload-pack never started")
    }

    /// Connections accepted so far.
    pub fn accepted(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }
}

impl Held {
    pub fn release(self) {
        self.answer(b"go\n");
    }

    pub fn fail(self) {
        self.answer(b"fail\n");
    }

    fn answer(self, line: &[u8]) {
        let mut s = self.0.into_std().expect("std stream");
        s.set_nonblocking(false).expect("blocking stream");
        s.write_all(line).expect("answer fake");
    }
}

/// Wires `clone`'s `origin` to `fake-upload-pack`: `/` separators, single-quoted, because git
/// runs it through `sh` for a local-path remote on every OS (RK1).
pub fn uploadpack(clone: &Path) {
    let exe = fake_upload_pack_exe().to_string_lossy().replace('\\', "/");
    let mut cmd = Command::new("git");
    cmd.env_clear().env("GIT_CONFIG_NOSYSTEM", "1");
    for k in ["PATH", "SYSTEMROOT", "SystemRoot"] {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    let config = clone.join(".git").join("config");
    let out = cmd
        .arg("config")
        .arg("--file")
        .arg(&config)
        .args(["remote.origin.uploadpack", &format!("'{exe}'")])
        .output()
        .expect("spawn git config");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The cargo-built `fake-upload-pack` (ancestor scan of the test exe, as `fake_gh_exe`).
fn fake_upload_pack_exe() -> PathBuf {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-upload-pack{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect(
            "fake-upload-pack not built: cargo build -p pernix-store --features fake --bin fake-upload-pack",
        )
}
