//! `orca` CLI fallback: the crate's only process spawner (R5, P1 D4). Task 8 fills the bodies.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 8 implements, task 10 uses

use std::path::PathBuf;
use std::time::Duration;

use crate::CliEnv;
use crate::error::ReadError;
use crate::method::Method;

/// Stdout cap per CLI child.
pub const MAX_STDOUT: usize = 16 << 20;

/// A successful CLI read: the envelope `result` bytes inside the reused stdout buffer.
#[derive(Debug)]
pub struct CliReply<'a> {
    pub result: &'a [u8],
    /// The CLI rejected `--full` and the call was rerun without it (R5.5).
    pub rejected_full: bool,
    pub wall_ms: u32,
}

pub struct Cli {
    configured: Option<PathBuf>,
    resolved: Option<PathBuf>,
    env: CliEnv,
    timeout: Duration,
    out: Vec<u8>,
}

impl Cli {
    pub fn new(configured: Option<PathBuf>, env: CliEnv, timeout: Duration) -> Cli {
        todo!()
    }

    /// Runs the table argv + `--json` (+ `--full` when `full`, + `--cursor=<v>`).
    pub fn run(
        &mut self,
        method: Method,
        full: bool,
        cursor: Option<&[u8]>,
    ) -> Result<CliReply<'_>, ReadError> {
        todo!()
    }

    /// Recorder only: raw stdout of the table argv.
    #[cfg(feature = "record")]
    pub fn run_raw(&mut self, method: Method, full: bool) -> Result<Vec<u8>, ReadError> {
        todo!()
    }
}
