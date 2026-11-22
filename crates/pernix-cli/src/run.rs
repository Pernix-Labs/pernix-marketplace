//! Executes a `Plan`: key derivation (DC10), file refs (DC11), composite failure report (R5.2).

use std::io::Write;

use getrandom as _; // base keys (DC10)

use crate::Env;
use crate::build::Plan;
use crate::cli::Global;

/// Runs every step in order; returns the exit code.
pub fn execute(
    plan: &Plan,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let _ = (plan, global, env, out, err);
    todo!("task 7")
}
