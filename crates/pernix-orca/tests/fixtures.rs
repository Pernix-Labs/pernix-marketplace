//! R10.7 fixture check: every file under `tests/fixtures/orca/` is free of home paths, auth
//! tokens, the current user name, token-like strings and denylisted real values. The rules are
//! the recorder's own (`sanitize.rs`), not a copy.

mod support;

#[allow(dead_code)] // the check uses a subset of the sanitizer
#[path = "../src/bin/record-orca-fixtures/sanitize.rs"]
mod sanitize;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).expect("read fixtures dir") {
        let p = e.expect("dir entry").path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// The whole file as one JSON value, else one per line (`.ndjson`, `.txt`).
fn parse(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str::<Value>(&text).unwrap_or_else(|_| {
        let lines = text.lines().filter(|l| !l.trim().is_empty());
        lines
            .map(|l| {
                serde_json::from_str::<Value>(l)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            })
            .collect()
    })
}

/// Every key and string value.
fn strings<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(m) => {
            for (k, x) in m {
                out.push(k);
                strings(x, out);
            }
        }
        _ => {}
    }
}

/// Problems in one parsed file. `hashes_ok`: the denylist's own salt and hashes are hex by design.
fn check(
    v: &Value,
    user: &str,
    salt: &str,
    deny: &BTreeSet<String>,
    hashes_ok: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut ss = Vec::new();
    strings(v, &mut ss);
    for s in ss {
        let lower = s.to_ascii_lowercase();
        for bad in ["/users/", "/home/", r"c:\users\"] {
            if lower.contains(bad) {
                out.push(format!("home path {bad}"));
            }
        }
        if lower.contains("authtoken") {
            out.push("authToken".into());
        }
        if user.len() >= 3 && !sanitize::user_hits(s, user).is_empty() {
            out.push("current user name".into());
        }
        if sanitize::token_like(s)
            && !(hashes_ok && s.len() >= 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            out.push(format!("token-like string of {} chars", s.len()));
        }
    }
    if !hashes_ok {
        out.extend(
            sanitize::leaks(v, salt, deny)
                .into_iter()
                .map(|at| format!("denylisted value at {at}")),
        );
    }
    out
}

fn denylist(dir: &Path) -> (String, BTreeSet<String>) {
    let v = parse(&dir.join("denylist.json"));
    let salt = v["salt"].as_str().expect("denylist salt").to_owned();
    let hashes = v["hashes"].as_array().expect("denylist hashes");
    (
        salt,
        hashes
            .iter()
            .filter_map(|h| h.as_str().map(str::to_owned))
            .collect(),
    )
}

fn current_user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default()
}

#[test]
fn every_fixture_is_sanitized() {
    let dir = support::fixtures_dir();
    let (salt, deny) = denylist(&dir);
    assert!(!deny.is_empty(), "denylist is empty");
    let user = current_user();
    let mut all = Vec::new();
    files(&dir, &mut all);
    assert!(
        all.len() > 20,
        "expected the recorded set, found {} files",
        all.len()
    );
    // R14.3: the synthetic DAG and dispose fixtures too.
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dag"),
        &mut all,
    );
    // watch-doorbell: the synthetic send receipts; non-JSON ones are checked as one string.
    let bell = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bell");
    let mut bells = Vec::new();
    files(&bell, &mut bells);
    assert_eq!(bells.len(), 5, "bell fixtures");
    let mut bad = Vec::new();
    for p in &bells {
        let text = fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let v = serde_json::from_str(&text).unwrap_or(Value::String(text));
        for problem in check(&v, &user, &salt, &deny, false) {
            bad.push(format!("{}: {problem}", p.display()));
        }
    }
    for p in &all {
        let is_deny = p.file_name().is_some_and(|n| n == "denylist.json");
        for problem in check(&parse(p), &user, &salt, &deny, is_deny) {
            bad.push(format!(
                "{}: {problem}",
                p.strip_prefix(&dir).unwrap_or(p).display()
            ));
        }
    }
    assert!(bad.is_empty(), "unsanitized fixtures:\n{}", bad.join("\n"));
}

#[test]
fn check_catches_each_rule() {
    let salt = "salt";
    let deny: BTreeSet<_> = [sanitize::hash(salt, "secret-repo")].into();
    let hit = |v: Value| check(&v, "alice", salt, &deny, false);
    assert!(hit(serde_json::json!({"ok": "seg-1"})).is_empty());
    for v in [
        serde_json::json!({"path": "/Users/x/y"}),
        serde_json::json!({"path": "/home/x"}),
        serde_json::json!({"path": r"C:\USERS\x"}),
        serde_json::json!({"authToken": "x"}),
        serde_json::json!({"note": "by alice"}),
        // synthetic, split so secret scanners do not flag the repo
        serde_json::json!({"k": concat!("ghp", "_9fK2mQ7xLp4Rz8Vt1Nw3Yb6Hc0Jd5Ae")}),
        serde_json::json!({"repo": "secret-repo"}),
    ] {
        assert!(!hit(v.clone()).is_empty(), "missed {v}");
    }
    // the denylist's own hex is exempt only there
    let hex = sanitize::hash(salt, "x");
    assert!(check(&serde_json::json!([hex]), "alice", salt, &deny, true).is_empty());
    assert!(!check(&serde_json::json!([hex]), "alice", salt, &deny, false).is_empty());
}

/// Home dir names allowed after `/Users/`, `/home/`, `C:\Users\` in source: the bare rule
/// literal (empty name) and synthetic sample users.
const SAMPLE_USERS: &[&str] = &["", "alice", "sample", "u", "x"];

/// Common words the recording happened to denylist (free text, branch pieces); they also occur
/// in ordinary source, so the source check skips their hashes.
const GENERIC_WORDS: &[&str] = &[
    "delete", "hour", "memory", "needs", "pull", "session", "size", "success", "tmp", "under",
    "updates",
];

/// Problems in one line of crate source: real home paths, the current user name, denylisted
/// real values (whole line, pieces and alphanumeric runs, via `sanitize::leaks`).
fn check_source(line: &str, user: &str, salt: &str, deny: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    let lower = line.to_ascii_lowercase().replace(r"\\", r"\");
    for bad in ["/users/", "/home/", r"c:\users\"] {
        for (i, _) in lower.match_indices(bad) {
            let rest = &lower[i + bad.len()..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c)))
                .unwrap_or(rest.len());
            if !SAMPLE_USERS.contains(&&rest[..end]) {
                out.push(format!("home path {bad}<non-sample user>"));
            }
        }
    }
    if user.len() >= 3 && !sanitize::user_hits(line, user).is_empty() {
        out.push("current user name".into());
    }
    if !sanitize::leaks(&Value::String(line.to_owned()), salt, deny).is_empty() {
        out.push("denylisted value".into());
    }
    out
}

#[test]
fn crate_source_has_no_recording_machine_values() {
    let (salt, mut deny) = denylist(&support::fixtures_dir());
    for w in GENERIC_WORDS {
        deny.remove(&sanitize::hash(&salt, w));
    }
    let user = current_user();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    files(&root.join("src"), &mut all);
    files(&root.join("tests"), &mut all);
    let mut bad = Vec::new();
    for p in &all {
        let text = fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        for (n, line) in text.lines().enumerate() {
            for problem in check_source(line, &user, &salt, &deny) {
                let rel = p.strip_prefix(root).unwrap_or(p).display();
                bad.push(format!("{rel}:{}: {problem}", n + 1));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "recording-machine values in source:\n{}",
        bad.join("\n")
    );
}

#[test]
fn source_check_catches_each_rule() {
    let salt = "salt";
    let deny: BTreeSet<_> = [sanitize::hash(salt, "secret-repo")].into();
    let hit = |l: &str| check_source(l, "bob", salt, &deny);
    for ok in [
        r#"for bad in ["/users/", "/home/", r"c:\users\"] {"#,
        r#"Sanitizer::new("/Users/sample", "sample")"#,
        r#"json!({"path": "C:\\Users\\x"})"#,
        "let snapshot = bobby;",
    ] {
        assert!(hit(ok).is_empty(), "false hit on {ok}");
    }
    // built at runtime so this file's own text holds no non-sample home path
    for bad in [
        format!(r#"Sanitizer::new("/Users/{}", "z")"#, "carol"),
        format!("cwd /home/{}/x", "dave"),
        format!(r#""C:\\Users\\{}\\src""#, "Erin"),
        "owner bob at host".into(),
        r#""/tmp/secret-repo/x""#.into(),
    ] {
        assert!(!hit(&bad).is_empty(), "missed {bad}");
    }
}
