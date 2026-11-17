// Graph edges fixed by design.md; used by later specs.
use pernix_model as _;
use pernix_orca as _;
use pernix_svc as _;

use std::io::Write;
use std::process::ExitCode;

const VERSION_LINE: &str = concat!("pernix ", env!("CARGO_PKG_VERSION"), "\n");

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
            let _ = std::io::stderr().write_all(b"usage: pernix --version\n");
            ExitCode::from(2)
        }
    }
}
