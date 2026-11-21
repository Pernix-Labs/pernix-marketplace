//! Own-login set: union of open repos' logins and `<data>/logins` (one lowercase login per line).
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use std::io;

use crate::core::DataDir;

#[derive(Debug, Default)]
pub struct Logins {
    /// `<data>/logins` lines.
    file: Vec<Box<str>>,
    /// `file` plus every open repo's `login()`, sorted, deduplicated.
    own: Vec<Box<str>>,
}

impl Logins {
    pub fn load(data: &DataDir) -> io::Result<Logins> {
        todo!()
    }

    /// Replaces the file set (tmp + rename) and recomputes `own`.
    pub fn set(&mut self, data: &DataDir, logins: &[Box<str>], repos: &[&str]) -> io::Result<()> {
        todo!()
    }

    /// Recomputes `own` after the repo set changed.
    pub fn union(&mut self, repos: &[&str]) {
        todo!()
    }

    pub fn own(&self) -> &[Box<str>] {
        todo!()
    }
}
