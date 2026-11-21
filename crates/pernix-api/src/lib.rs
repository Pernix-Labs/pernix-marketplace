//! Pernix HTTP API: server, auth, SSE, embedded SPA.

pub mod auth;
pub mod errors;
pub mod headers;
pub mod listen;
pub mod markdown;
pub mod peer;
pub mod routes;
pub mod sse;
pub mod upload;

use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Bumped when a route, field or meaning is removed or changed (R7.2).
pub const PROTOCOL: u32 = 1;

/// Everything `start` needs; `pernixd run` builds it from flags, tests from a scratch dir.
pub struct Opts {
    pub engine: pernix_engine::Config,
    /// `--ui-addr` (default `127.0.0.1:4417`; tests `127.0.0.1:0`).
    pub ui_addr: SocketAddr,
}

/// A started daemon: own thread, `current_thread` runtime, blocking pool of 2.
#[derive(Debug)]
#[allow(dead_code, reason = "stub: fields read in task 10")]
pub struct Running {
    /// Bound UI address (the real port when `ui_addr` had port 0).
    pub ui_addr: SocketAddr,
    /// Unix socket path or pipe name.
    pub cli: PathBuf,
    pub boot: u64,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<io::Result<()>>>,
}

/// Start order of design "Daemon": data dir, tokens, Orca thread, repos, index, warm pass,
/// listeners, `verify_seals`, scheduler. Returns once the listeners answer.
pub fn start(opts: Opts) -> io::Result<Running> {
    drop(opts); // stub: task 10
    todo!()
}

impl Running {
    /// Blocks until the daemon exits (signal or `shutdown`).
    pub fn wait(self) -> io::Result<()> {
        todo!()
    }

    /// Stop accept, drain in-flight (5 s cap), commit each slot once, exit.
    pub fn shutdown(self) -> io::Result<()> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-api");
    }
}
