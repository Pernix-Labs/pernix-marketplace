use std::io::Write;
use std::process::{Command, ExitCode};

const USAGE: &[u8] = b"usage: cargo xtask <command>\ncommands:\n  gen-ts  regenerate web/src/api from the pernix-model wire types\n";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (Some(a), None) if a == "--help" || a == "-h" => {
            match std::io::stdout().lock().write_all(USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        }
        (Some(a), None) if a == "gen-ts" => gen_ts(),
        _ => {
            let _ = std::io::stderr().write_all(USAGE);
            ExitCode::from(2)
        }
    }
}

/// Runs the ignored `write_ts` test of `crates/pernix-model/tests/ts.rs`.
fn gen_ts() -> ExitCode {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .args([
            "test",
            "--quiet",
            "--locked",
            "--package",
            "pernix-model",
            "--features",
            "ts",
            "--test",
            "ts",
            "--",
            "--ignored",
            "--exact",
            "write_ts",
        ])
        .status();
    match status {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "xtask: cannot run cargo: {e}");
            ExitCode::FAILURE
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
