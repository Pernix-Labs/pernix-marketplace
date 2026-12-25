//! Pause line on stderr (pause-agents C6, R3.7): written once, exit code unchanged. Own test
//! binary: the line is a process static.

use std::ffi::OsString;

fn usage_error() -> (u8, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = ["pernix", "--no-such-flag"].map(OsString::from);
    let code = pernix_cli::run(args, &pernix_cli::Env::default(), &mut out, &mut err);
    (code, String::from_utf8(err).unwrap())
}

#[test]
fn pause_line_keeps_the_exit_code() {
    const LINE: &str = "Agents are paused in proj: Orca Restart. Wait for resume.";
    let (before, err) = usage_error();
    assert!(!err.contains(LINE));
    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nPernix-Paused: {LINE}\r\n\r\n");
    pernix_cli::http::parse_head(head.as_bytes()).unwrap();
    let (after, err) = usage_error();
    assert_eq!(after, before);
    assert_eq!(err.matches(LINE).count(), 1);
    assert!(err.ends_with(&format!("{LINE}\n")));
}
