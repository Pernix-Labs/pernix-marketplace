//! AM3 spawn set through the binary (design "Spawn sites"): login and open runs record only
//! `gh`, `git -C <path> config --local --get <key>` and opener lines; every other form records
//! nothing. Every persona is on `PATH`, so any stray spawn of these names would be logged.

mod common;

use std::path::Path;

use common::support::world::{REPO, RepoRow, orca_world};
use common::support::{Daemon, outside_peer};
use common::{calls, expect, pernix, world};
use pernix_cli::forms::FORMS;
use serde_json::{Value, json};

const PERSONAS: [&str; 5] = ["gh", "git", "open", "xdg-open", "rundll32"];
const STATUS: &str = "auth status --hostname github.com --json hosts";

fn write(fakes: &Path, prog: &str, rules: &[String]) {
    std::fs::write(fakes.join(format!("{prog}.script")), rules.concat()).unwrap();
}

/// One of the three AM3 shapes, else `false`.
fn allowed(l: &Value, clone: &str) -> bool {
    let args: Vec<&str> = l["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    match (l["prog"].as_str().unwrap(), args.as_slice()) {
        ("gh", ["auth", "status" | "token", ..] | ["api", ..]) => true,
        ("git", ["-C", path, "config", "--local", "--get", _]) => *path == clone,
        ("open" | "xdg-open", [url]) => url.starts_with("http://127.0.0.1:"),
        ("rundll32", ["url.dll,FileProtocolHandler", url]) => url.starts_with("http://127.0.0.1:"),
        _ => false,
    }
}

#[test]
fn login_and_open_spawn_only_the_am3_set() {
    let mut d = Daemon::new("cli-spawned");
    d.procs = Some(outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    orca_world(
        &d,
        &["a1"],
        &[RepoRow {
            id: REPO,
            path: &main,
            kind: "git",
        }],
    );
    d.start();
    let fakes = d.scratch.root.join("fakes");
    common::fakes(&fakes, &PERSONAS);
    let hosts = json!({"hosts": {"github.com": [
        {"state": "success", "active": true, "host": "github.com", "login": "alpha"},
        {"state": "success", "active": false, "host": "github.com", "login": "beta"}]}});
    write(
        &fakes,
        "gh",
        &[
            format!("{STATUS}\t0\t{hosts}\n"),
            "auth token --hostname github.com --user alpha\t0\tfake-token-alpha\n".into(),
            "auth token --hostname github.com --user beta\t0\tfake-token-beta\n".into(),
            "api repos/acme/widget --jq .permissions.push\t0\tfalse\n".into(),
        ],
    );
    let clone = main.display().to_string();
    write(
        &fakes,
        "git",
        &[format!(
            "-C {clone} config --local --get remote.origin.url\t0\thttps://github.com/acme/widget.git\n"
        )],
    );

    // Every spawning path: s2 miss, s3 for both accounts, s4; `logins set`; `open`.
    // The machine line follows (R5.6, pinned in `login.rs`).
    assert!(
        expect(&d, &fakes, &[], &["repo", "login", REPO], 0)
            .starts_with(&format!("{REPO}: bound to alpha (own logins: alpha)\n"))
    );
    expect(&d, &fakes, &[], &["logins", "set"], 0);
    let before = calls(&fakes).len();
    expect(&d, &fakes, &[], &["open"], 0);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while calls(&fakes).len() == before && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    let c = calls(&fakes);
    for l in &c {
        assert!(allowed(l, &clone), "outside the AM3 set: {l}");
    }
    let progs: std::collections::BTreeSet<&str> =
        c.iter().map(|l| l["prog"].as_str().unwrap()).collect();
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "rundll32"
    } else {
        "xdg-open"
    };
    assert_eq!(progs, ["gh", "git", opener].into_iter().collect(), "{c:?}");
    // git: user.name, remote url. gh: status, 2 x (token, api), status (`logins set`). opener.
    assert_eq!(c.len(), 2 + 6 + 1, "{c:?}");
}

#[test]
fn every_other_form_spawns_nothing() {
    let (d, fakes) = world("cli-spawned-none", &["a1"]);
    common::fakes(&fakes, &PERSONAS);
    let id = {
        let v: Value = serde_json::from_str(&expect(
            &d,
            &fakes,
            &[],
            &[
                "--json",
                "item",
                "create",
                "--type",
                "one-off",
                "--title",
                "Quiet",
                "--project",
                "proj",
                "--repo",
                REPO,
            ],
            0,
        ))
        .unwrap();
        v["item"].as_str().unwrap().to_owned()
    };
    let spawning: [&[&str]; 3] = [&["open"], &["repo", "login"], &["logins", "set"]];
    let mut seen: Vec<&[&str]> = Vec::new();
    for f in FORMS {
        if spawning.contains(&f.words) || seen.contains(&f.words) {
            continue;
        }
        seen.push(f.words);
        let mut args: Vec<&str> = f.words.to_vec();
        if f.route.is_some() {
            args.push(&id); // any exit code: only spawns matter
        }
        pernix(&d, &fakes, &args, &[]);
        assert!(
            !fakes.join("calls.jsonl").exists(),
            "pernix {args:?} spawned: {:?}",
            calls(&fakes)
        );
    }
    // The spawning forms in their non-spawning variants.
    for args in [
        &["repo", "login", REPO][..],
        &["repo", "login", REPO, "--login", "alice"],
        &["logins", "set", "alice"],
        &["open", "--no-browser"],
    ] {
        expect(&d, &fakes, &[], args, 0);
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!fakes.join("calls.jsonl").exists(), "{:?}", calls(&fakes));
    assert!(seen.len() > 40, "{} forms", seen.len());
}
