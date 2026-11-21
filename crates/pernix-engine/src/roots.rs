//! `<data>/repos`: last known `(orca repo id, path)` lines, used when Orca is not answering at start (R12.2).
#![allow(
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 4"
)]

use std::io;
use std::path::PathBuf;

use crate::core::DataDir;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub orca_id: Box<str>,
    pub path: PathBuf,
}

/// Missing file -> empty.
pub fn load(data: &DataDir) -> io::Result<Vec<Root>> {
    todo!()
}

/// tmp + rename.
pub fn save(data: &DataDir, roots: &[Root]) -> io::Result<()> {
    todo!()
}
