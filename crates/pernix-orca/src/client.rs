//! NDJSON client: request build, envelope parse, retry once (R1.4, R2, DD5). Task 6 fills the bodies.
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg
)] // stub: task 6 implements, task 10 uses

use std::path::PathBuf;
use std::time::Duration;

use crate::discovery::Discovery;
use crate::error::ReadError;
use crate::method::Method;

/// Dynamic part of a request's params.
#[derive(Clone, Copy, Debug)]
pub enum Param<'a> {
    None,
    /// `terminal.show` handle; validated `term_` + UUID before sending (R3.4).
    Handle(&'a str),
    /// Escaped JSON string span from the previous page's cursor, sent verbatim.
    Cursor(&'a [u8]),
}

/// A successful call: the `result` value's bytes inside the reused response buffer.
#[derive(Debug)]
pub struct Reply<'a> {
    pub result: &'a [u8],
    /// `_meta.runtimeId` differed from the known one (retried; caller re-probes, R6.7).
    pub runtime_changed: bool,
}

pub struct Client {
    dir: PathBuf,
    via_env: bool,
    disc: Option<Discovery>,
    next_id: u64,
    /// Reused request line (256 B initial, DD4).
    req: Vec<u8>,
    /// Reused response buffer (1 MiB initial, DD4).
    resp: Vec<u8>,
}

impl Client {
    /// `dir` = resolved user-data dir; allocates the reusable buffers.
    pub fn new(dir: PathBuf, via_env: bool) -> Client {
        todo!()
    }

    /// Current discovery, if the last (re)discovery succeeded.
    pub fn discovery(&self) -> Option<&Discovery> {
        self.disc.as_ref()
    }

    /// Re-reads the discovery file.
    pub fn rediscover(&mut self) -> Result<(), ReadError> {
        todo!()
    }

    /// One call with rediscover-and-retry once (R1.4) within `timeout`.
    pub fn call(
        &mut self,
        method: Method,
        param: Param<'_>,
        timeout: Duration,
    ) -> Result<Reply<'_>, ReadError> {
        todo!()
    }

    /// Recorder only: `params` is a whole JSON object sent verbatim.
    #[cfg(feature = "record")]
    pub fn call_raw(&mut self, method: Method, params: &[u8]) -> Result<&[u8], ReadError> {
        todo!()
    }
}
