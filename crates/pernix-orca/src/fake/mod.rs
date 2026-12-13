//! Fake Orca runtime for tests (R10.1, R10.2).

use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::method::Method;

#[cfg(windows)]
pub mod pipe_server;
mod script;
mod server;

pub use script::Script;

/// Discovery file + socket/pipe server thread serving fixtures and scripts.
pub struct FakeRuntime {
    dir: PathBuf,
    /// Unix socket path or pipe name.
    endpoint: PathBuf,
    state: Arc<server::State>,
    thread: Option<JoinHandle<()>>,
}

fn random_hex() -> String {
    format!("{:016x}", RandomState::new().hash_one(0u8))
}

impl FakeRuntime {
    /// Temp user-data dir with `orca-runtime.json`; serves `<fixtures>/<method>.json` by default.
    pub fn start(fixtures: &Path) -> FakeRuntime {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("pernix-fake-{pid}-{n}"));
        let _ = std::fs::remove_dir_all(&dir);
        #[cfg(unix)]
        let endpoint = dir.join("o.sock");
        #[cfg(windows)]
        let endpoint = PathBuf::from(format!(r"\\.\pipe\pernix-fake-{pid}-{n}"));
        let state = Arc::new(server::State::new(server::Shared {
            fixtures: fixtures.to_path_buf(),
            runtime_id: format!("rt-{}", random_hex()),
            token: random_hex() + &random_hex(),
            ..server::Shared::default()
        }));
        // The guard owns `dir` before the steps below, which can panic.
        let mut fake = FakeRuntime {
            dir,
            endpoint: endpoint.clone(),
            state: Arc::clone(&state),
            thread: None,
        };
        std::fs::create_dir_all(&fake.dir).expect("create fake user-data dir");
        fake.thread = Some(thread::spawn(move || server::run(&state, &endpoint)));
        fake.write_discovery(&fake.state.lock());
        fake.settle(|s| s.listening, false);
        fake
    }

    /// User-data dir to put in `Config.user_data_dir`.
    pub fn user_data_dir(&self) -> &Path {
        &self.dir
    }

    /// Queues `script` for the next call of `method` (FIFO, then the default fixture).
    pub fn script(&self, method: Method, script: Script) {
        let mut s = self.state.lock();
        s.scripts.entry(method).or_default().push_back(script);
    }

    /// Every `(method name, params)` received, in order.
    pub fn calls(&self) -> Vec<(Box<str>, Box<[u8]>)> {
        self.state.lock().calls.clone()
    }

    /// Used in `_meta.runtimeId` and patched into `status.get` results. The discovery file
    /// keeps the old id until `rewrite_discovery`.
    pub fn set_runtime_id(&self, id: &str) {
        id.clone_into(&mut self.state.lock().runtime_id);
    }

    /// Patched into `status.get` results.
    pub fn set_app_version(&self, version: &str) {
        self.state.lock().app_version = Some(version.to_owned());
    }

    /// The next `terminal.focus` answers error `code` (one-shot).
    pub fn focus_error(&self, code: &str) {
        self.state.lock().focus_error = Some(code.to_owned());
    }

    /// The next `terminal.focus` waits `ms` before answering (one-shot).
    pub fn focus_delay(&self, ms: u64) {
        self.state.lock().focus_delay = Some(Duration::from_millis(ms));
    }

    pub fn reject_token(&self, reject: bool) {
        self.state.lock().reject_token = reject;
    }

    /// Stops answering; connections fail until `resume`.
    pub fn stop(&self) {
        self.state.lock().stopped = true;
        self.state.changed.notify_all();
        self.settle(|s| !s.listening, true);
    }

    pub fn resume(&self) {
        self.state.lock().stopped = false;
        self.state.changed.notify_all();
        self.settle(|s| s.listening, false);
    }

    /// Rewrites `orca-runtime.json` with the current runtime id and a fresh token.
    pub fn rewrite_discovery(&self) {
        let mut s = self.state.lock();
        s.token = random_hex() + &random_hex();
        self.write_discovery(&s);
    }

    fn write_discovery(&self, s: &server::Shared) {
        let kind = if cfg!(windows) { "named-pipe" } else { "unix" };
        let json = format!(
            r#"{{"runtimeId":{},"authToken":{},"transports":[{{"kind":"{kind}","endpoint":{}}}]}}"#,
            server::json_str(&s.runtime_id),
            server::json_str(&s.token),
            server::json_str(&self.endpoint.to_string_lossy()),
        );
        std::fs::write(self.dir.join(crate::discovery::FILE), json).expect("write discovery");
    }

    /// Waits (up to ~10 s) for the server thread to reach `done`, waking its `accept` if asked.
    fn settle(&self, done: impl Fn(&server::Shared) -> bool, wake: bool) {
        for _ in 0..500 {
            if wake {
                server::wake(&self.endpoint);
            }
            let s = self.state.lock();
            let (s, _) = self
                .state
                .changed
                .wait_timeout_while(s, Duration::from_millis(20), |s| !done(s))
                .unwrap_or_else(PoisonError::into_inner);
            if done(&s) {
                return;
            }
        }
        panic!("fake runtime server thread did not settle");
    }
}

impl Drop for FakeRuntime {
    fn drop(&mut self) {
        self.state.lock().shutdown = true;
        self.state.changed.notify_all();
        if let Some(thread) = self.thread.take() {
            // Retried: a wake can land while the thread is busy with a (delayed) reply.
            for _ in 0..500 {
                if thread.is_finished() {
                    let _ = thread.join();
                    break;
                }
                server::wake(&self.endpoint);
                thread::sleep(Duration::from_millis(10));
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Robustness entry for `tests/fuzz.rs` (DD2): `bytes` through the scanner (with `unescape`), the
/// socket and CLI envelope parses, then `method`'s check and build passes on both paths, fed the
/// CLI envelope's `result` when it parses, else `bytes`. Returns each typed outcome in that order
/// (socket envelope, CLI envelope, then check/build per path); a panic fails the caller.
pub fn parse_all(method: Method, bytes: &[u8]) -> Vec<Result<(), crate::ErrorKind>> {
    use crate::json::{Scanner, Token, unescape};
    use crate::schema::{self, Scratch};
    use crate::snapshot::{Path, Snapshot};
    if let Ok(mut sc) = Scanner::new(bytes) {
        while let Ok(Some(t)) = sc.next_token() {
            if let Token::Str(s) = t {
                let _ = unescape(s.bytes(bytes));
            }
        }
    }
    let mut out = vec![crate::client::check_envelope(bytes)];
    let result = match crate::cli::parse_envelope(bytes, b"") {
        Ok(r) => {
            out.push(Ok(()));
            bytes.get(r).unwrap_or(bytes)
        }
        Err(e) => {
            out.push(Err(e));
            bytes
        }
    };
    let (snap, mut scratch) = (Snapshot::empty(), Scratch::default());
    for path in [Path::Socket, Path::Cli] {
        let c = schema::check(method, path, result, &mut scratch, &snap);
        out.push(c.map(|_| ()).map_err(|e| e.kind));
        out.push(
            schema::build(method, path, result)
                .map(|_| ())
                .map_err(|e| e.kind),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{Client, Param};
    use std::time::Instant;

    /// A client that connects and never sends cannot hold up the next call.
    #[test]
    fn silent_client_does_not_pin_server() {
        let scratch = crate::discovery::tests::Scratch::new("fk-silent");
        let dir = scratch.path().to_path_buf();
        std::fs::write(dir.join("status.get.json"), r#"{"runtimeId":"x"}"#).unwrap();
        let fake = FakeRuntime::start(&dir);
        #[cfg(unix)]
        let silent = std::os::unix::net::UnixStream::connect(&fake.endpoint).unwrap();
        #[cfg(windows)]
        let silent = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&fake.endpoint)
            .unwrap();
        let mut c = Client::new(fake.dir.clone());
        let t = Instant::now();
        let r = c.call(Method::StatusGet, Param::None, Duration::from_secs(3));
        assert!(r.is_ok(), "{:?}", r.err());
        assert!(t.elapsed() < Duration::from_secs(3));
        drop(silent);
    }
}
