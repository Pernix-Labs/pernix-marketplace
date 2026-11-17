//! The only process spawner of the store: resolves `git`, fixed flags and env, timeouts,
//! busy retry, stdin feeding (D1). Implemented by task 2.

use std::ffi::OsString;

/// Env overrides for every git child; tests inject a scratch HOME and config (R18).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitEnv {
    /// Start from an empty env instead of the user's.
    pub clear: bool,
    pub set: Vec<(OsString, OsString)>,
    pub remove: Vec<OsString>,
}
