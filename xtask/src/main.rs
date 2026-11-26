mod release;

use std::ffi::OsString;
use std::io::Write;
use std::process::{Command, ExitCode};

const USAGE: &[u8] = b"usage: cargo xtask <command>\ncommands:\n  gen-ts  regenerate web/src/api from the pernix-model wire types\n  tag-check <tag>  fail unless <tag> is v<workspace version>\n  dist --target <triple> --version <X.Y.Z> --out <dir>  release-build pernix, pernixd into <dir>\n  sums --version <X.Y.Z> --dir <dir> [--target <triple>]...  write <dir>/SHA256SUMS\n  manifest --sums <file> --version <X.Y.Z> --url-base <url> --out <file> [--target <triple>]... | --empty --out <file>  write the plugin manifest\n";

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [a] if a == "--help" || a == "-h" => match std::io::stdout().lock().write_all(USAGE) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        [a] if a == "gen-ts" => gen_ts(),
        [a, rest @ ..] if release::COMMANDS.iter().any(|c| a == c) => {
            match release::run(&a.to_string_lossy(), rest) {
                Ok(()) => ExitCode::SUCCESS,
                Err(release::Error::Usage) => usage(),
                Err(release::Error::Fail(m)) => {
                    let _ = writeln!(std::io::stderr(), "xtask: {m}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    let _ = std::io::stderr().write_all(USAGE);
    ExitCode::from(2)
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
