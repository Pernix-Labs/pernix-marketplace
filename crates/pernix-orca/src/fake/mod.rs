//! Fake Orca runtime for tests (R10.1, R10.2). Task 7 fills the bodies.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 7 implements

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::method::Method;

#[cfg(windows)]
pub mod pipe_server;
mod script;
mod server;

pub use script::Script;

/// Discovery file + socket/pipe server thread serving fixtures and scripts.
pub struct FakeRuntime {
    dir: PathBuf,
    shared: Arc<Mutex<server::Shared>>,
    thread: Option<JoinHandle<()>>,
}

impl FakeRuntime {
    /// Temp user-data dir with `orca-runtime.json`; serves `<fixtures>/<method>.json` by default.
    pub fn start(fixtures: &Path) -> FakeRuntime {
        todo!()
    }

    /// User-data dir to put in `Config.user_data_dir`.
    pub fn user_data_dir(&self) -> &Path {
        &self.dir
    }

    /// Queues `script` for the next call of `method` (FIFO, then the default fixture).
    pub fn script(&self, method: Method, script: Script) {
        todo!()
    }

    /// Every `(method name, params)` received, in order.
    pub fn calls(&self) -> Vec<(Box<str>, Box<[u8]>)> {
        todo!()
    }

    pub fn set_runtime_id(&self, id: &str) {
        todo!()
    }

    /// Patched into `status.get` results.
    pub fn set_app_version(&self, version: &str) {
        todo!()
    }

    pub fn reject_token(&self, reject: bool) {
        todo!()
    }

    /// Stops answering; connections fail until `resume`.
    pub fn stop(&self) {
        todo!()
    }

    pub fn resume(&self) {
        todo!()
    }

    /// Rewrites `orca-runtime.json` with the current runtime id and a fresh token.
    pub fn rewrite_discovery(&self) {
        todo!()
    }
}
