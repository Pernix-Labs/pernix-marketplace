//! Listeners and accept loops (DE8): UI over TCP, CLI over a unix socket or named pipe.
#![allow(
    unused_variables,
    clippy::unused_async,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 8"
)]

use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use axum::Router;
use hyper_util as _; // `TokioIo` (task 8)
use pernix_engine::DataDir;
use tokio::net::TcpListener;

use crate::routes::{App, Conn};

/// UI rebind period on `AddrInUse` (R5.2).
pub const REBIND_EVERY: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listener {
    Ui,
    Cli,
}

/// Per-connection facts the routes read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnInfo {
    pub listener: Listener,
    /// CLI peer pid; `None` = unknown (refused for claim-less requests).
    pub peer: Option<u32>,
}

/// The CLI listener: `run/pernixd.sock` (dir 0700, socket 0600) or the owner-only pipe.
#[derive(Debug)]
pub enum CliListener {
    #[cfg(unix)]
    Unix(tokio::net::UnixListener),
    #[cfg(windows)]
    Pipe {
        name: PathBuf,
        next: tokio::net::windows::named_pipe::NamedPipeServer,
    },
}

impl CliListener {
    /// Socket path or pipe name.
    pub fn path(&self) -> PathBuf {
        todo!()
    }
}

pub fn bind_ui(addr: SocketAddr) -> io::Result<TcpListener> {
    todo!()
}

/// Stale socket: connect probe; refused -> unlink and bind; accepted -> `AddrInUse` ("already running").
pub fn bind_cli(data: &DataDir) -> io::Result<CliListener> {
    todo!()
}

/// Retries `bind_ui` every `REBIND_EVERY` while the address is in use.
pub async fn rebind_ui(addr: SocketAddr) -> io::Result<TcpListener> {
    todo!()
}

/// Accept loop: one hyper `http1` connection per stream, router state `Conn` per connection.
pub async fn serve_ui(
    l: TcpListener,
    router: Router<Conn>,
    app: std::sync::Arc<App>,
) -> io::Result<()> {
    todo!()
}

/// Accept loop with peer pid per connection.
pub async fn serve_cli(
    l: CliListener,
    router: Router<Conn>,
    app: std::sync::Arc<App>,
) -> io::Result<()> {
    todo!()
}
