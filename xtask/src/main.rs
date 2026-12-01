mod perf;
mod release;

use std::ffi::OsString;
use std::io::Write;
use std::process::{Command, ExitCode};

const USAGE: &[u8] = b"usage: cargo xtask <command>\ncommands:\n  gen-ts  regenerate web/src/api from the pernix-model wire types\n  tag-check <tag>  fail unless <tag> is v<workspace version>\n  dist --target <triple> --version <X.Y.Z> --out <dir>  release-build pernix, pernixd into <dir>\n  sums --version <X.Y.Z> --dir <dir> [--target <triple>]...  write <dir>/SHA256SUMS\n  manifest --sums <file> --version <X.Y.Z> --url-base <url> --out <file> [--target <triple>]... | --empty --out <file>  write the plugin manifest\n  perf  release gate on the dev Mac: perf.yml's perf, web perf and long soak commands, ceilings enforced\n";

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [a] if a == "--help" || a == "-h" => match std::io::stdout().lock().write_all(USAGE) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        [a] if a == "gen-ts" => gen_ts(),
        [a] if a == "perf" => match perf::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(m) => {
                let _ = writeln!(std::io::stderr(), "xtask: {m}");
                ExitCode::FAILURE
            }
        },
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
    const COMMITTED: &str = include_str!("../../src/pernix/bin/manifest.txt");

    /// Manifest version as (major, minor, patch), or the first bad line (design `manifest.txt`).
    fn parse(m: &str) -> Result<(u64, u64, u64), String> {
        let mut lines = m.split_terminator('\n');
        if lines.next() != Some("format 1") {
            return Err("format".into());
        }
        let v = lines
            .next()
            .and_then(|l| l.strip_prefix("version "))
            .ok_or("version")?;
        let n: Vec<u64> = v
            .split('.')
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(|_| v)?;
        let [a, b, c] = n[..] else {
            return Err(v.into());
        };
        for l in lines {
            let ok = match l.split(' ').collect::<Vec<_>>()[..] {
                ["asset", t, bin, name, sha, url] => {
                    [t, bin, name, url]
                        .iter()
                        .all(|f| !f.is_empty() && !f.contains(char::is_whitespace))
                        && sha.len() == 64
                        && sha
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                }
                _ => false,
            };
            if !ok {
                return Err(l.into());
            }
        }
        Ok((a, b, c))
    }

    #[test]
    fn committed_manifest_parses() {
        parse(COMMITTED).unwrap();
        parse(include_str!("../../tests/fixtures/release/manifest.txt")).unwrap();
        let bad_hex = format!(
            "format 1\nversion 0.1.0\nasset t pernix n {} https://x\n",
            "A".repeat(64)
        );
        assert!(parse(&bad_hex).is_err());
        assert!(parse("format 2\nversion 0.1.0\n").is_err());
        assert!(parse("format 1\nversion 0.1.0\nextra\n").is_err());
    }

    #[test]
    fn manifest_version_not_above_workspace() {
        let ws = parse(&format!(
            "format 1\nversion {}\n",
            env!("CARGO_PKG_VERSION")
        ))
        .unwrap();
        assert!(parse(COMMITTED).unwrap() <= ws);
        assert_eq!(parse("format 1\nversion 0.0.0\n"), Ok((0, 0, 0)));
    }
}
