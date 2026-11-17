use std::io::Write;
use std::process::ExitCode;

const USAGE: &[u8] = b"usage: cargo xtask <command>\ncommands: (none yet)\n";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (Some(a), None) if a == "--help" || a == "-h" => {
            match std::io::stdout().lock().write_all(USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        }
        _ => {
            let _ = std::io::stderr().write_all(USAGE);
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_matches_plugin() {
        assert_eq!(
            include_str!("../../src/pernix/VERSION").trim(),
            env!("CARGO_PKG_VERSION")
        );
    }
}
