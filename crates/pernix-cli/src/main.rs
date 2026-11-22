// Graph edges fixed by design.md; used by later specs.
use pernix_model as _;
use pernix_orca as _;
use pernix_svc as _;

use std::io::Write;
use std::process::ExitCode;

const VERSION_LINE: &str = concat!("pernix ", env!("CARGO_PKG_VERSION"), "\n");

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if let (Some(a), None) = (args.next(), args.next())
        && (a == "--version" || a == "-V")
    {
        return match std::io::stdout().lock().write_all(VERSION_LINE.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    // Unlocked handles: the watchdog's `exit(3)` flushes stdout and must not wait on a held lock.
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    let code = pernix_cli::run(
        std::env::args_os(),
        &pernix_cli::Env::from_os(),
        &mut out,
        &mut err,
    );
    let _ = out.flush();
    ExitCode::from(code)
}
