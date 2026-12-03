//! R11: unreachable hint per install-record state; protocol mismatch restart (once, under the
//! install lock) or exit 4. The mismatching daemon is a stub on the CLI socket that speaks
//! protocol 999 and exits on `POST /api/daemon/stop`.
#![cfg(unix)]

mod support;

use std::io::{Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use pernix_svc::Manager as _;
use support::Svc;

/// Stub daemon: `/healthz` answers `pernixd 0.0.0` protocol 999; the stop route answers 204 with
/// the socket path already gone. Bounded: the accept loop ends after 120 s.
struct Stub {
    stops: Arc<AtomicU32>,
    done: Arc<AtomicBool>,
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
    }
}

fn stub(data: &Path) -> Stub {
    let sock = pernix_svc::paths::cli_socket(data);
    std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&sock);
    let l = UnixListener::bind(&sock).expect("bind stub");
    l.set_nonblocking(true).unwrap();
    let stops = Arc::new(AtomicU32::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let (st, dn) = (Arc::clone(&stops), Arc::clone(&done));
    std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(120);
        while !dn.load(Ordering::SeqCst) && Instant::now() < end {
            match l.accept() {
                Ok((c, _)) => {
                    let (st, dn, sock) = (Arc::clone(&st), Arc::clone(&dn), sock.clone());
                    std::thread::spawn(move || serve(c, &st, &dn, &sock));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        // No unlink here: by now the restarted pernixd may own that path. The stop route unlinks.
    });
    Stub { stops, done }
}

fn serve(mut c: UnixStream, stops: &AtomicU32, done: &AtomicBool, sock: &Path) {
    c.set_nonblocking(false).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut buf = Vec::new();
    loop {
        let end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            let mut chunk = [0u8; 1024];
            match c.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        };
        let head = String::from_utf8_lossy(&buf[..end]).into_owned();
        buf.drain(..end);
        let line = head.lines().next().unwrap_or("").to_owned();
        if line.starts_with("POST /api/daemon/stop ") {
            stops.fetch_add(1, Ordering::SeqCst);
            // Gone before the 204: the CLI starts the real pernixd only once nothing answers.
            let _ = std::fs::remove_file(sock);
            done.store(true, Ordering::SeqCst);
            let _ = c.write_all(b"HTTP/1.1 204 No Content\r\ncontent-length: 0\r\n\r\n");
            return;
        }
        let body = br#"{"app":"pernix","version":"0.0.0","protocol":999,"pid":1,"boot":"0000000000000007","ui":"ok"}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
            body.len()
        );
        if c.write_all(reply.as_bytes())
            .and_then(|()| c.write_all(body))
            .is_err()
        {
            return;
        }
    }
}

fn token(data: &Path) {
    std::fs::create_dir_all(data).unwrap();
    std::fs::write(data.join("cli.token"), "ab".repeat(32)).unwrap();
}

#[test]
fn unreachable_hint_per_record_state() {
    let s = Svc::new("cli-hint");
    token(&s.data);
    let o = s.cli(&["system"]);
    assert_eq!(o.code, 3, "{o:?}");
    assert!(o.err.ends_with("; next: pernix daemon install\n"), "{o:?}");

    s.install();
    // Crash (no disable): installed and enabled.
    let _ = pernix_svc::Fake::new(&s.fake, s.def().kind).stop(&s.def());
    s.wait_down();
    let o = s.cli(&["system"]);
    assert_eq!(o.code, 3, "{o:?}");
    assert!(o.err.ends_with("; next: pernix daemon status\n"), "{o:?}");

    assert_eq!(s.cli(&["daemon", "stop"]).code, 0);
    let o = s.cli(&["system"]);
    assert_eq!(o.code, 3, "{o:?}");
    assert!(o.err.ends_with("; next: pernix daemon start\n"), "{o:?}");
}

#[test]
fn mismatch_with_matching_record_restarts_once_then_continues() {
    let s = Svc::new("cli-restart");
    s.install();
    assert_eq!(s.cli(&["daemon", "stop"]).code, 0);
    s.wait_down();
    let st = stub(&s.data);
    s.clear_calls();
    // Outside peer: the continued `system` read needs a classified caller.
    let o = s.outside(&["--json", "system"]);
    assert_eq!(o.code, 0, "{o:?}");
    let v: serde_json::Value = serde_json::from_str(&o.out).expect("system json");
    assert_eq!(v["daemon"]["version"], env!("CARGO_PKG_VERSION"), "{v}");
    assert_eq!(
        st.stops.load(Ordering::SeqCst),
        1,
        "one graceful stop of the old daemon"
    );
    let calls = s.calls();
    assert_eq!(
        calls.iter().filter(|c| *c == "start").count(),
        1,
        "{calls:?}"
    );
    assert!(s.record().expect("record").enabled);
    let up = s.wait_instance(|_| true);
    assert!(Svc::alive(up.pid));
}

#[test]
fn mismatch_without_matching_record_exits_4() {
    let s = Svc::new("cli-mismatch");
    token(&s.data);
    let _st = stub(&s.data);
    let want = format!(
        "pernixd 0.0.0 speaks protocol 999, pernix {} speaks {}; run: pernix daemon install\n",
        env!("CARGO_PKG_VERSION"),
        pernix_api::PROTOCOL
    );
    let o = s.cli(&["system"]);
    assert_eq!((o.code, o.err.as_str()), (4, want.as_str()), "{o:?}");
    assert!(s.calls().is_empty(), "no record: no restart");

    // A record of another version: the CLI is not the installed one, no restart either.
    let rec = serde_json::json!({
        "schema": 1, "manager": "launchd", "name": "io.github.pernix-labs.pernixd",
        "definition": "x", "binDir": "/nonexistent", "version": "0.0.0", "protocol": 999,
        "dataDir": null, "enabled": true, "installedAt": 0, "runValue": null
    });
    std::fs::write(s.data.join("service.json"), rec.to_string()).unwrap();
    assert!(s.record().is_some());
    let o = s.cli(&["system"]);
    assert_eq!((o.code, o.err.as_str()), (4, want.as_str()), "{o:?}");
    assert!(s.calls().is_empty());
}

#[test]
fn mismatch_restart_lock_busy_exits_75() {
    let s = Svc::new("cli-busy");
    s.install();
    assert_eq!(s.cli(&["daemon", "stop"]).code, 0);
    s.wait_down();
    let st = stub(&s.data);
    let _held = pernix_svc::InstallLock::acquire(&s.data, "test holder").expect("lock");
    s.clear_calls();
    let t = Instant::now();
    let o = s.cli(&["system"]);
    assert_eq!(o.code, 75, "{o:?}");
    assert!(
        t.elapsed() >= Duration::from_secs(15),
        "waited the R4.3 bound"
    );
    assert!(
        o.err.starts_with("another install is in progress (pid ")
            && o.err.contains(", test holder, "),
        "{o:?}"
    );
    assert_eq!(st.stops.load(Ordering::SeqCst), 0);
    assert!(s.calls().is_empty());
}
