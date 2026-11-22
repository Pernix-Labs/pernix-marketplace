//! Login resolution, storage §5 steps 2-4 (R12, design "Login resolution").

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Output;

use crate::exit::Local;
use crate::spawn::Prog;

/// Runs a program; `spawn::run` in production, scripted in unit tests.
pub trait Spawn {
    fn run(
        &mut self,
        prog: Prog,
        args: &[&OsStr],
        env_add: &[(&str, &OsStr)],
    ) -> io::Result<Output>;
}

/// One `gh auth status` account, in gh order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub login: Box<str>,
    pub active: bool,
}

/// Every github.com account `gh` knows.
pub fn accounts(sp: &mut dyn Spawn) -> Result<Vec<Account>, Local> {
    let _ = sp;
    todo!("task 8")
}

/// Login for the repo checked out at `repo`: s2 user.name, s3 push permission, s4 active.
pub fn resolve(sp: &mut dyn Spawn, repo: &Path) -> Result<Box<str>, Local> {
    let _ = (sp, repo);
    todo!("task 8")
}
