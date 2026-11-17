// Graph edges fixed by design.md; used by later specs.
use pernix_api as _;
use pernix_engine as _;
use pernix_orca as _;
use pernix_store as _;
use pernix_svc as _;

use std::io::Write;
use std::process::ExitCode;

const VERSION_LINE: &str = concat!("pernixd ", env!("CARGO_PKG_VERSION"), "\n");

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (Some(a), None) if a == "--version" || a == "-V" => {
            match std::io::stdout().lock().write_all(VERSION_LINE.as_bytes()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        }
        _ => {
            let _ = std::io::stderr().write_all(b"usage: pernixd --version\n");
            ExitCode::from(2)
        }
    }
}
