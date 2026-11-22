//! The only `std::process` user (AM3, DC7): `gh`, `git config --local --get`, URL opener.

use std::ffi::OsStr;
use std::io;
use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;

use crate::Env;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prog {
    Gh,
    Git,
    /// `open` (macOS), `xdg-open` (Linux), `rundll32` (Windows).
    Opener,
}

impl Prog {
    pub const ALL: [Prog; 3] = [Prog::Gh, Prog::Git, Prog::Opener];
}

/// Absolute path of `prog` from `PATH` entries only (Windows: `<name>.exe`).
pub fn which(prog: Prog, env: &Env) -> Option<PathBuf> {
    let _ = (prog, env);
    todo!("task 8")
}

/// Runs `prog` with null stdin, `env_add` on top of a cleared env; killed after `timeout`.
pub fn run(
    prog: Prog,
    args: &[&OsStr],
    env_add: &[(&str, &OsStr)],
    timeout: Duration,
    env: &Env,
) -> io::Result<Output> {
    let _ = (prog, args, env_add, timeout, env);
    todo!("task 8")
}

/// Spawns the opener on `url`, no wait.
pub fn open_url(url: &str, env: &Env) -> io::Result<()> {
    let _ = (url, env);
    todo!("task 8")
}
