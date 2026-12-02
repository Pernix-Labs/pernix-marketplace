//! Fake `git upload-pack` for tests (design C9): std only, wired per clone through
//! `remote.origin.uploadpack`. The last argv is the repo path.
//!
//! No `<repo>/fake-remote.port`: runs `git upload-pack <args>` with inherited stdio and env and
//! exits with its code. Port file present: connects to `127.0.0.1:<port>`, writes `started\n`
//! and blocks on one line. `go` passes through as above. `fail`, EOF, a read error or a refused
//! connect print `fatal: fake remote refused` and exit 128. No sleep and no timeout here: the
//! test releases the fake, and closing its sockets releases it on every exit path.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let repo = PathBuf::from(args.last().expect("repo path argument"));
    if let Ok(port) = std::fs::read_to_string(repo.join("fake-remote.port"))
        && !gate(port.trim())
    {
        eprintln!("fatal: fake remote refused");
        return ExitCode::from(128);
    }
    let status = Command::new("git")
        .arg("upload-pack")
        .args(&args)
        .status()
        .expect("spawn git upload-pack");
    ExitCode::from(status.code().map_or(128, |c| c as u8))
}

/// True when the test answers `go`.
fn gate(port: &str) -> bool {
    let Ok(mut s) = TcpStream::connect(format!("127.0.0.1:{port}")) else {
        return false;
    };
    if s.write_all(b"started\n").is_err() {
        return false;
    }
    let mut line = String::new();
    matches!(BufReader::new(s).read_line(&mut line), Ok(n) if n > 0) && line.trim() == "go"
}
