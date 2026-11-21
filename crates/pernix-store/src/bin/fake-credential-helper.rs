//! Fake git credential helper for tests (R13.4): appends its argv and env to
//! `<own dir>/<own file name>.record`, reads the request, answers no credential.

use std::io::{Read, Write};

fn main() {
    let mut record = std::env::current_exe().expect("own path").into_os_string();
    record.push(".record");
    let mut text = Vec::new();
    for a in std::env::args_os() {
        writeln!(text, "arg {}", a.to_string_lossy()).expect("vec write");
    }
    for (k, v) in std::env::vars_os() {
        writeln!(text, "env {}={}", k.to_string_lossy(), v.to_string_lossy()).expect("vec write");
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&record)
        .and_then(|mut f| f.write_all(&text))
        .expect("write record");
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
}
