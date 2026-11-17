//! Runtime discovery like the Orca CLI (R1.1-R1.3, DD7). Task 5 fills the bodies.
#![allow(dead_code, unused_variables)] // stub: task 5 implements, tasks 6, 7, 10 use

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::route::Reason;

/// Auth token, pre-escaped for the request line once at discovery (DD5). Never formatted.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Box<[u8]>);

impl Secret {
    pub fn new(escaped: Box<[u8]>) -> Secret {
        Secret(escaped)
    }

    /// Escaped bytes for the request line only.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Operating system whose default user-data dir applies (`metadata.js` `getPlatformUserDataPath`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    #[cfg(target_os = "macos")]
    pub const CURRENT: Os = Os::Mac;
    #[cfg(windows)]
    pub const CURRENT: Os = Os::Windows;
    #[cfg(not(any(target_os = "macos", windows)))]
    pub const CURRENT: Os = Os::Linux;
}

/// First local transport of the discovery file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    Unix(PathBuf),
    /// NUL-terminated UTF-16 pipe name, cached for `CreateFileW` (DD6).
    Pipe(Box<[u16]>),
}

#[derive(Clone, Debug)]
pub struct Discovery {
    pub runtime_id: Box<str>,
    pub token: Secret,
    pub endpoint: Endpoint,
    /// The resolved user-data dir came from `ORCA_USER_DATA_PATH` (passed on to the CLI child).
    pub via_env: bool,
}

/// User-data dir: caller path, else `ORCA_USER_DATA_PATH`, else the `os` default from `env`.
pub fn user_data_dir(
    configured: Option<&Path>,
    os: Os,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<(PathBuf, bool), Reason> {
    todo!()
}

/// Reads and parses `orca-runtime.json` in `dir`; unix endpoints pass the trust check.
pub fn read(dir: &Path, via_env: bool) -> Result<Discovery, Reason> {
    todo!()
}
