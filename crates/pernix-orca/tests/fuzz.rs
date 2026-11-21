//! DD2 robustness over the recorded fixtures: proptest mutations (flip, insert, delete, truncate,
//! duplicate a span) of every 1.4.259 and drift fixture through the scanner, both envelope parses
//! and both schema passes. Never panics; every outcome is typed; check and build agree.

mod support;

use std::fs;
use std::path::PathBuf;

use pernix_orca::Method;
use pernix_orca::fake::parse_all;
use proptest::prelude::*;
use proptest::sample::Index;
use serde_json::Value;

/// One fuzz input: the method whose schema reads it, its bytes, and whether it is a CLI envelope.
struct Input {
    name: String,
    method: Method,
    bytes: Vec<u8>,
    cli: bool,
}

fn method(name: &str) -> Method {
    match name.trim_end_matches(".concise") {
        "status" => Method::CliStatus,
        n => Method::from_name(n).unwrap_or_else(|_| panic!("unmapped fixture {n}")),
    }
}

fn inputs() -> Vec<Input> {
    let root = support::fixtures_dir();
    let mut out = Vec::new();
    let read = |p: PathBuf| fs::read(p).unwrap();
    for (dir, cli) in [("1.4.259", false), ("1.4.259/cli", true)] {
        for e in fs::read_dir(root.join(dir)).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_stem().unwrap().to_str().unwrap().to_owned();
            if !p.is_file() || name == "manifest" {
                continue;
            }
            let m = method(&name);
            let bytes = if m == Method::TerminalShow {
                // `{handle: result}`: each recorded show result.
                let v: Value = serde_json::from_slice(&read(p)).unwrap();
                for (h, r) in v.as_object().unwrap() {
                    out.push(Input {
                        name: format!("{dir}/{name}[{h}]"),
                        method: m,
                        bytes: serde_json::to_vec(r).unwrap(),
                        cli,
                    });
                }
                continue;
            } else {
                read(p)
            };
            out.push(Input {
                name: format!("{dir}/{name}"),
                method: m,
                bytes,
                cli,
            });
        }
    }
    let drift = |f: &str| read(root.join("drift").join(f));
    for (f, m, cli) in [
        ("ps-no-agentwait.json", Method::WorktreePs, false),
        ("worker-null-dispatch.json", Method::WorkerList, false),
        ("worker-after-restart.json", Method::WorkerList, false),
        ("terminal-placeholder.json", Method::TerminalList, false),
        ("truncated.json", Method::TerminalList, false),
        ("error-method_not_found.json", Method::RepoList, false),
        ("error-unauthorized.json", Method::StatusGet, false),
        (
            "error-terminal_handle_stale.json",
            Method::TerminalShow,
            false,
        ),
        ("cli-rejects-full.txt", Method::Inbox, true),
    ] {
        out.push(Input {
            name: format!("drift/{f}"),
            method: m,
            bytes: drift(f),
            cli,
        });
    }
    let wrong: Value = serde_json::from_slice(&drift("wrong-type.json")).unwrap();
    for (n, v) in wrong.as_object().unwrap() {
        out.push(Input {
            name: format!("drift/wrong-type.json[{n}]"),
            method: method(n),
            bytes: serde_json::to_vec(v).unwrap(),
            cli: false,
        });
    }
    for (i, line) in String::from_utf8(drift("keepalive.ndjson"))
        .unwrap()
        .lines()
        .enumerate()
    {
        out.push(Input {
            name: format!("drift/keepalive.ndjson:{i}"),
            method: Method::StatusGet,
            bytes: line.as_bytes().to_vec(),
            cli: false,
        });
    }
    out
}

/// Check and build agree on each path (outcomes 2/3 socket, 4/5 CLI; see `parse_all`).
fn agree(r: &[Result<(), pernix_orca::ErrorKind>]) -> Result<(), String> {
    if r.len() != 6 {
        return Err(format!("{} outcomes", r.len()));
    }
    for (c, b) in [(2, 3), (4, 5)] {
        if r[c].is_ok() != r[b].is_ok() {
            return Err(format!("check {:?} vs build {:?}", r[c], r[b]));
        }
    }
    Ok(())
}

/// Unmutated: the recorded inputs read as their method on their own path (the fuzz starts from
/// meaningful documents), concise CLI views excepted (scenario 4: `Shape`).
#[test]
fn recorded_inputs_parse() {
    let all = inputs();
    assert!(all.len() > 30, "{}", all.len());
    for i in &all {
        let r = parse_all(i.method, &i.bytes);
        agree(&r).unwrap_or_else(|e| panic!("{}: {e}", i.name));
        if i.name.starts_with("1.4.259") && !i.name.contains("concise") {
            let ok = if i.cli { &r[4] } else { &r[2] };
            assert!(ok.is_ok(), "{}: {ok:?}", i.name);
            assert_eq!(r[1].is_ok(), i.cli, "{}: CLI envelope", i.name);
        }
    }
}

#[derive(Clone, Debug)]
enum Op {
    Flip(Index, u8),
    Insert(Index, u8),
    Delete(Index, usize),
    Truncate(Index),
    Duplicate(Index, usize, Index),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (any::<Index>(), 1..=255u8).prop_map(|(i, b)| Op::Flip(i, b)),
        (any::<Index>(), any::<u8>()).prop_map(|(i, b)| Op::Insert(i, b)),
        (any::<Index>(), 1..64usize).prop_map(|(i, n)| Op::Delete(i, n)),
        any::<Index>().prop_map(Op::Truncate),
        (any::<Index>(), 1..256usize, any::<Index>()).prop_map(|(a, n, b)| Op::Duplicate(a, n, b)),
    ]
}

fn apply(bytes: &mut Vec<u8>, op: &Op) {
    let len = bytes.len();
    if len == 0 {
        return;
    }
    match op {
        Op::Flip(i, b) => bytes[i.index(len)] ^= b,
        Op::Insert(i, b) => bytes.insert(i.index(len + 1), *b),
        Op::Delete(i, n) => {
            let at = i.index(len);
            bytes.drain(at..(at + n).min(len));
        }
        Op::Truncate(i) => bytes.truncate(i.index(len)),
        Op::Duplicate(a, n, b) => {
            let at = a.index(len);
            let span = bytes[at..(at + n).min(len)].to_vec();
            let to = b.index(len + 1);
            bytes.splice(to..to, span);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn mutated_fixtures_never_panic(pick in any::<Index>(), ops in prop::collection::vec(op(), 1..5)) {
        let all = inputs();
        let i = &all[pick.index(all.len())];
        let mut bytes = i.bytes.clone();
        for o in &ops {
            apply(&mut bytes, o);
        }
        let r = parse_all(i.method, &bytes);
        prop_assert!(agree(&r).is_ok(), "{}: {:?} after {:?}", i.name, agree(&r), ops);
    }
}
