//! `pernix project` through the binary (project-store D9): rulings JSON and actors, refusal
//! exit codes, the charter conflict lines and their resolve command, an older daemon.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::support::world::{REPO, RepoRow, fixture, orca_world};
use common::support::{Daemon, SeqEntropy, outside_peer};
use common::{WORKER, WORKTREE, claim_env, env_ref, expect, fm_env, pernix, start_world_with};
use pernix_model::wire::RulingView;
use serde_json::{Value, json};

const KEY: &str = "project-1";
/// Orca project with no repo.
const EMPTY: &str = "empty-p";

/// `REPO` in Orca project `KEY`; project `EMPTY` holds no repo.
fn in_project(d: &Daemon) {
    let mut p = fixture("project.list.json");
    p["projects"][0]["sourceRepoIds"] = json!([REPO]);
    p["projects"][1]["displayName"] = json!(EMPTY);
    p["projects"][1]["sourceRepoIds"] = json!([]);
    std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).expect("projects");
}

/// Waits until the daemon serves `KEY` (Orca projects read).
fn served(d: &Daemon, fakes: &Path) {
    let t0 = Instant::now();
    while pernix(d, fakes, &["project", "show", "--project", KEY], &[])
        .status
        .code()
        != Some(0)
    {
        assert!(t0.elapsed() < Duration::from_secs(10), "{KEY} never served");
        expect(d, fakes, &[], &["orca", "read-now"], 0);
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// [`start_world_with`] with `REPO` in `KEY`, served.
fn world(tag: &str) -> (Daemon, PathBuf, PathBuf) {
    let (d, fakes, _orca, main) = start_world_with(tag, |d, _| in_project(d));
    served(&d, &fakes);
    (d, fakes, main)
}

/// Claim env of the worker terminal (a plain agent).
fn worker() -> Vec<(&'static str, String)> {
    let mut e = claim_env(WORKER);
    // `start_world` moved the worker terminal into Orca worktree `r1::/wt/one`.
    e[2].1 = format!("r1::{WORKTREE}");
    e
}

fn p<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut v = args.to_vec();
    v.extend(["--project", KEY]);
    v
}

fn file(d: &Daemon, name: &str, text: &str) -> String {
    let f = d.scratch.root.join(name);
    std::fs::write(&f, text).expect("file");
    f.to_str().expect("utf-8").to_owned()
}

/// R2.9, R11.6: `rulings --json` is `RulingView[]`, active only; `--all` adds retired ones with
/// retirer and time.
#[test]
fn rulings_json_active_default_all_flag() {
    let (d, fakes, _) = world("cli-proj-rulings");
    let run = |args: &[&str]| expect(&d, &fakes, &[], &p(args), 0);
    assert_eq!(run(&["--json", "project", "rulings"]), "[]\n");
    let first = run(&[
        "--json",
        "project",
        "ruling",
        "add",
        "--quote",
        "Ship small",
        "--given",
        "2026-11-23T00:00:00Z",
    ]);
    let first: Value = serde_json::from_str(&first).expect("json");
    let gone = first["id"].as_str().expect("id").to_owned();
    let qf = file(&d, "quote.txt", "Keep\n  it exact");
    assert_eq!(
        run(&[
            "project",
            "ruling",
            "add",
            "--quote-file",
            &qf,
            "--item",
            "it_0123456789"
        ]),
        "Saved.\n"
    );
    assert_eq!(run(&["project", "ruling", "retire", &gone]), "Saved.\n");

    let out = run(&["--json", "project", "rulings"]);
    let v = roundtrip!(Vec<RulingView<'_>>, out);
    let rows = v.as_array().expect("rows");
    assert_eq!(rows.len(), 1, "{v}");
    assert_eq!(rows[0]["quote"], "Keep\n  it exact");
    assert_eq!(rows[0]["source"], "thread");
    assert_eq!(rows[0]["item"], "it_0123456789");
    assert!(rows[0].get("retiredBy").is_none());

    let out = run(&["--json", "project", "rulings", "--all"]);
    let v = roundtrip!(Vec<RulingView<'_>>, out);
    let rows = v.as_array().expect("rows");
    assert_eq!(rows.len(), 2, "{v}");
    let old = rows
        .iter()
        .find(|r| r["id"] == gone.as_str())
        .expect("retired");
    assert_eq!(old["quote"], "Ship small");
    assert_eq!(old["source"], "verbal");
    assert_eq!(old["given"], first_given(&d, &fakes, &gone));
    assert_eq!(old["retiredBy"], "human", "{old}");
    assert!(old["retiredAt"].as_i64().is_some(), "{old}");

    let text = run(&["project", "rulings", "--all"]);
    assert!(
        text.lines().any(|l| l.starts_with(&format!(
            "{gone}  given 2026-11-23T00:00:00Z  verbal  by human at "
        )) && l.contains("  retired by human at ")),
        "{text}"
    );
    assert!(text.contains("\n  Keep\n    it exact\n"), "{text}");
}

/// `given` of ruling `id` from history: the `--given` time.
fn first_given(d: &Daemon, fakes: &Path, id: &str) -> Value {
    let h = expect(d, fakes, &[], &p(&["--json", "project", "history"]), 0);
    let h: Value = serde_json::from_str(&h).expect("json");
    let row = h
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["kind"] == "ruling-added" && r["id"] == id)
        .expect("ruling-added row");
    // 2026-11-23T00:00:00Z
    assert_eq!(row["ruling"]["given"], json!(1_795_392_000_000_i64));
    row["ruling"]["given"].clone()
}

/// R2.9, R11.6: every CLI actor reads the project: the human, the foreman, a plain agent.
#[test]
fn rulings_read_by_every_cli_actor() {
    let (d, fakes, main) = world("cli-proj-readers");
    let fm = fm_env(&d, None);
    expect(
        &d,
        &fakes,
        &env_ref(&fm),
        &p(&["project", "ruling", "add", "--quote", "Foreman heard it"]),
        0,
    );
    let human = expect(&d, &fakes, &[], &p(&["--json", "project", "rulings"]), 0);
    assert!(human.contains("Foreman heard it"), "{human}");
    for env in [fm, worker()] {
        let env = env_ref(&env);
        assert_eq!(
            expect(&d, &fakes, &env, &p(&["--json", "project", "rulings"]), 0),
            human
        );
        for verb in ["show", "charter", "context", "history"] {
            expect(&d, &fakes, &env, &p(&["project", verb]), 0);
        }
    }
    // D9: without `--project`, the project of the repo at the current directory.
    let o = in_dir(&d, &fakes, &main, &["--json", "project", "rulings"]);
    assert_eq!(o.0, Some(0), "{}", o.2);
    assert_eq!(o.1, human);
    let o = in_dir(&d, &fakes, &d.scratch.root, &["project", "rulings"]);
    assert_eq!(o.0, Some(2), "{}", o.2);
    assert!(o.2.contains("pass --project <key>"), "{}", o.2);
}

/// `pernix --data-dir <data> <args>` run in `dir`, cleared env: (code, stdout, stderr).
fn in_dir(d: &Daemon, fakes: &Path, dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let home = d.scratch.root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let o = Command::new(env!("CARGO_BIN_EXE_pernix"))
        .arg("--data-dir")
        .arg(&d.data)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", fakes)
        .output()
        .expect("run pernix");
    let s = |b: Vec<u8>| String::from_utf8(b).expect("utf-8");
    (o.status.code(), s(o.stdout), s(o.stderr))
}

/// R11.2: refusals keep the existing exit codes; nothing is written on any of them.
#[test]
fn project_refusal_exit_codes() {
    let (d, fakes, _) = world("cli-proj-refuse");
    let fm = fm_env(&d, None);
    let ag = worker();
    let (fm, ag) = (env_ref(&fm), env_ref(&ag));
    let code = |env: &[(&str, &str)], args: &[&str], want: i32| {
        let o = pernix(&d, &fakes, &p(args), env);
        assert_eq!(
            o.status.code(),
            Some(want),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stderr).expect("utf-8")
    };
    let c1 = file(&d, "c1.md", "# Goal\n");
    // Rule 10: the charter is human only; agents other than the foreman add no ruling.
    let e = code(
        &fm,
        &[
            "project", "charter", "edit", "--file", &c1, "--base", "none",
        ],
        10,
    );
    assert!(e.starts_with("rule: "), "{e}");
    code(&ag, &["project", "ruling", "add", "--quote", "q"], 10);
    code(
        &ag,
        &[
            "project",
            "context",
            "add",
            "--path",
            "docs/a.md",
            "--why",
            "w",
        ],
        10,
    );
    // Saved once; a save from a stale base is a store conflict naming the current version.
    assert_eq!(
        expect(
            &d,
            &fakes,
            &[],
            &p(&[
                "project", "charter", "edit", "--file", &c1, "--base", "none"
            ]),
            0
        ),
        "Saved.\n"
    );
    let e = code(
        &[],
        &[
            "project", "charter", "edit", "--file", &c1, "--base", "none",
        ],
        11,
    );
    assert!(
        e.starts_with("store: the charter changed since you opened it; current version 1 (pe_"),
        "{e}"
    );
    // Usage 2: malformed item or key, parsed locally (F13).
    code(
        &[],
        &["project", "ruling", "add", "--quote", "q", "--item", "nope"],
        2,
    );
    // Bad request 15: absolute path.
    code(
        &[],
        &[
            "project", "context", "add", "--path", "/etc/x", "--why", "w",
        ],
        15,
    );
    code(
        &[],
        &[
            "project", "context", "add", "--link", "ftp://x", "--why", "w",
        ],
        15,
    );
    let o = pernix(&d, &fakes, &["project", "show", "--project", "a b"], &[]);
    assert_eq!(o.status.code(), Some(2));
    // Not found 16: unknown ruling, context or project.
    code(&[], &["project", "ruling", "retire", "pe_0000000000"], 16);
    code(&[], &["project", "context", "rm", "pe_0000000000"], 16);
    let o = pernix(&d, &fakes, &["project", "show", "--project", "nope"], &[]);
    assert_eq!(o.status.code(), Some(16));
    // Unavailable 18: no open repo of the project.
    let o = pernix(
        &d,
        &fakes,
        &[
            "project",
            "ruling",
            "add",
            "--quote",
            "q",
            "--project",
            EMPTY,
        ],
        &[],
    );
    assert_eq!(
        o.status.code(),
        Some(18),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    // Usage 2 and local 5: nothing sent.
    code(&[], &["project", "charter", "edit", "--file", &c1], 2);
    code(
        &[],
        &["project", "charter", "edit", "--file", &c1, "--base", "x"],
        2,
    );
    code(
        &[],
        &[
            "project",
            "ruling",
            "add",
            "--quote",
            "q",
            "--given",
            "2026-11-23",
        ],
        2,
    );
    let gone = d.scratch.root.join("gone.md");
    code(
        &[],
        &[
            "project",
            "charter",
            "edit",
            "--file",
            gone.to_str().unwrap(),
            "--base",
            "none",
        ],
        5,
    );

    let v = expect(&d, &fakes, &[], &p(&["--json", "project", "show"]), 0);
    let v: Value = serde_json::from_str(&v).expect("json");
    assert_eq!(v["charter"]["version"], 1);
    assert_eq!(
        (v["rulings"].clone(), v["context"].clone()),
        (json!([]), json!([]))
    );
    let h = expect(&d, &fakes, &[], &p(&["--json", "project", "history"]), 0);
    assert_eq!(
        serde_json::from_str::<Value>(&h)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

// ---- two clones ----

/// Daemon over a clone of `bare` (`first`: the clone that makes `main`) bound to `alice`, `REPO` in `KEY`, push on, served.
fn clone_daemon(tag: &str, bare: &Path, seed: u64, first: bool) -> (Daemon, PathBuf) {
    let mut d = Daemon::new(tag);
    d.procs = Some(outside_peer());
    // Distinct ids from the other clone's daemon.
    d.entropy = std::sync::Arc::new(SeqEntropy::new(seed));
    let main = if first {
        d.scratch.clone(bare, "main")
    } else {
        // `Scratch::clone` would commit its README a second time.
        let main = d.scratch.root.join("main");
        let (src, dst) = (bare.to_string_lossy(), main.to_string_lossy());
        d.scratch.ok(&d.scratch.root, &["clone", "-q", &src, &dst]);
        d.scratch
            .ok(&main, &["config", "--local", "user.name", "Scratch"]);
        d.scratch.ok(
            &main,
            &["config", "--local", "user.email", "scratch@example.invalid"],
        );
        main
    };
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    orca_world(
        &d,
        &["a1"],
        &[RepoRow {
            id: REPO,
            path: &main,
            kind: "git",
        }],
    );
    in_project(&d);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    served(&d, &fakes);
    common::expect_fetched(&d, &fakes, &["repo", "push", REPO, "on"]);
    (d, fakes)
}

/// Syncs `d` until `done` holds (the clock past every due time each round).
fn sync_until(d: &Daemon, fakes: &Path, what: &str, done: &dyn Fn() -> bool) {
    let t0 = Instant::now();
    while !done() {
        assert!(t0.elapsed() < Duration::from_secs(20), "timed out: {what}");
        d.clock.advance(30 * 60_000);
        expect(d, fakes, &[], &["repo", "sync", REPO], 0);
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn show(d: &Daemon, fakes: &Path) -> Value {
    serde_json::from_str(&expect(
        d,
        fakes,
        &[],
        &p(&["--json", "project", "show"]),
        0,
    ))
    .expect("json")
}

/// R1.3, D4: after two clones saved from the same version, `show` and `charter` name each
/// conflict (version, rev, who, when) and print the resolve command; running it settles them.
#[test]
fn cli_show_names_conflict_and_resolve_command() {
    let s = common::support::Scratch::new("cli-proj-two");
    let bare = s.bare("remote.git");
    let (a, fa) = clone_daemon("cli-proj-a", &bare, 0xa11ce, true);
    let (b, fb) = clone_daemon("cli-proj-b", &bare, 0xb0b, false);
    let edit = |d: &Daemon, f: &Path, text: &str| {
        let c = file(d, "c.md", text);
        let args = p(&["project", "charter", "edit", "--file", &c, "--base", "none"]);
        assert_eq!(expect(d, f, &[], &args, 0), "Saved.\n");
    };
    edit(&a, &fa, "from a\n");
    edit(&b, &fb, "from b\n");
    let pushed = |d: &Daemon| {
        let o = d
            .scratch
            .git(&bare, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
        o.status.success()
    };
    sync_until(&a, &fa, "A pushed", &|| pushed(&a));
    sync_until(&b, &fb, "B merged A", &|| {
        show(&b, &fb)["conflicts"]
            .as_array()
            .is_some_and(|c| !c.is_empty())
    });

    let v = show(&b, &fb);
    let cur = v["charter"]["rev"].as_str().expect("rev").to_owned();
    let lose = &v["conflicts"][0];
    let rev = lose["rev"].as_str().expect("rev");
    let at = lose["at"].as_i64().expect("at");
    let line = format!(
        "conflict: version 1 ({rev}) saved by human at {} is not in the current charter",
        utc(at)
    );
    let resolve =
        format!("resolve: pernix project charter edit --base {cur} --resolves {rev} --file <f>");
    for verb in ["show", "charter"] {
        let text = expect(&b, &fb, &[], &p(&["project", verb]), 0);
        let lines: Vec<&str> = text.lines().collect();
        let n = lines.len();
        assert!(n >= 2, "{text}");
        assert_eq!(
            lines[n - 2..],
            [line.as_str(), resolve.as_str()],
            "{verb}: {text}"
        );
    }
    assert!(
        expect(&b, &fb, &[], &p(&["project", "show"]), 0)
            .contains(&format!("charter version 1 ({cur}) saved by human at ")),
    );

    // The printed command, with a file for `<f>`, settles the conflict.
    let merged = file(&b, "merged.md", "merged\n");
    let cmd = resolve.strip_prefix("resolve: pernix ").expect("prefix");
    let mut args: Vec<&str> = cmd
        .split(' ')
        .map(|w| if w == "<f>" { merged.as_str() } else { w })
        .collect();
    args.extend(["--project", KEY]);
    assert_eq!(expect(&b, &fb, &[], &args, 0), "Saved.\n");
    let v = show(&b, &fb);
    assert_eq!(v["conflicts"], json!([]), "{v}");
    assert_eq!(v["charter"]["version"], 2);
    let text = expect(&b, &fb, &[], &p(&["project", "charter"]), 0);
    assert_eq!(text, "merged\n");
    drop((a, b));
}

/// `YYYY-MM-DDTHH:MM:SSZ` of epoch ms, as the CLI prints it.
fn utc(ms: i64) -> String {
    pernix_cli::out::utc(pernix_model::Millis(ms))
}

// ---- older daemon ----

/// R12.2: a daemon without the project routes answers `not-found` `route`; the CLI names it.
#[cfg(unix)]
#[test]
fn older_daemon_project_verb_line() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;

    let s = common::support::Scratch::new("cli-proj-old");
    let data = s.root.join("data");
    std::fs::create_dir_all(data.join("run")).expect("run dir");
    std::fs::write(data.join("cli.token"), "ab".repeat(32)).expect("token");
    let l = UnixListener::bind(data.join("run").join("pernixd.sock")).expect("bind stub");
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { return };
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut b = [0u8; 4096];
                loop {
                    let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
                        match c.read(&mut b) {
                            Ok(n) if n > 0 => buf.extend_from_slice(&b[..n]),
                            _ => return,
                        }
                        continue;
                    };
                    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
                    buf.drain(..end + 4);
                    let body = if head.starts_with("GET /healthz ") {
                        r#"{"app":"pernix","version":"0.9.0","protocol":12,"pid":1,"boot":"1","ui":"ok"}"#
                    } else {
                        r#"{"kind":"not-found","detail":{"not-found":{"id":"route"}},"message":"not found"}"#
                    };
                    let status = if head.starts_with("GET /healthz ") {
                        "200 OK"
                    } else {
                        "404 Not Found"
                    };
                    let r = format!(
                        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    if c.write_all(r.as_bytes()).is_err() {
                        return;
                    }
                }
            });
        }
    });
    let home = s.root.join("home");
    let fakes = s.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes");
    for args in [
        &["project", "show", "--project", KEY][..],
        &["project", "history", "--project", KEY],
        &["project", "ruling", "add", "--quote", "q", "--project", KEY],
    ] {
        let o = common::run_pernix(&data, &home, &fakes, args, &[], b"");
        assert_eq!(o.status.code(), Some(16), "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&o.stderr),
            "pernixd 0.9.0 does not know pernix project; upgrade pernixd\n",
            "{args:?}"
        );
        assert!(o.stdout.is_empty());
    }
}

/// F5: `history` reads every page (the CLI asks 20 rows a page) and prints all rows, newest first.
#[test]
fn history_cli_reads_all_pages() {
    let (d, fakes, _) = world("cli-proj-pages");
    for i in 0..45 {
        let q = format!("r{i}");
        expect(
            &d,
            &fakes,
            &[],
            &p(&["project", "ruling", "add", "--quote", &q]),
            0,
        );
    }
    let out = expect(&d, &fakes, &[], &p(&["--json", "project", "history"]), 0);
    let rows: Value = serde_json::from_str(&out).expect("json");
    let rows = rows.as_array().expect("rows");
    assert_eq!(rows.len(), 45);
    let mut ids: Vec<&str> = rows.iter().map(|r| r["id"].as_str().expect("id")).collect();
    let at: Vec<i64> = rows.iter().map(|r| r["at"].as_i64().expect("at")).collect();
    assert!(at.windows(2).all(|w| w[0] >= w[1]), "{at:?}");
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 45);
    let text = expect(&d, &fakes, &[], &p(&["project", "history"]), 0);
    assert_eq!(text.lines().count(), 45, "{text}");
}

/// F5: 50 saves of a 64 KiB charter stay readable through `history --json`.
#[test]
fn history_reply_size_linear_in_text() {
    let (d, fakes, _) = world("cli-proj-size");
    let mut base = "none".to_owned();
    for i in 0..50 {
        let mut text = format!("v{i:02}\n");
        text.push_str(&"x".repeat(65536 - text.len()));
        let f = file(&d, "charter.md", &text);
        let out = expect(
            &d,
            &fakes,
            &[],
            &p(&[
                "--json", "project", "charter", "edit", "--file", &f, "--base", &base,
            ]),
            0,
        );
        let v: Value = serde_json::from_str(&out).expect("json");
        base = v["id"].as_str().expect("id").to_owned();
    }
    let out = expect(&d, &fakes, &[], &p(&["--json", "project", "history"]), 0);
    let rows: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(rows.as_array().expect("rows").len(), 50);
}

/// Review 2 F1: 25 saves of a 64 KiB charter of `&` (5x HTML growth) page under the reply cap.
#[test]
fn history_escape_heavy_charter_pages() {
    let (d, fakes, _) = world("cli-proj-escape");
    let mut base = "none".to_owned();
    for i in 0..25 {
        let mut text = format!("v{i:02}\n");
        text.push_str(&"&".repeat(65536 - text.len()));
        let f = file(&d, "charter.md", &text);
        let out = expect(
            &d,
            &fakes,
            &[],
            &p(&[
                "--json", "project", "charter", "edit", "--file", &f, "--base", &base,
            ]),
            0,
        );
        let v: Value = serde_json::from_str(&out).expect("json");
        base = v["id"].as_str().expect("id").to_owned();
    }
    let out = expect(&d, &fakes, &[], &p(&["--json", "project", "history"]), 0);
    let rows: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(rows.as_array().expect("rows").len(), 25);
}

/// F13: a malformed `--project` or `--item` fails locally with exit 2 and sends nothing.
#[test]
fn project_bad_key_exits_2_sends_nothing() {
    let (d, fakes, _) = world("cli-proj-badkey");
    for args in [
        vec![
            "project",
            "ruling",
            "add",
            "--quote",
            "q",
            "--project",
            "a b",
        ],
        vec!["project", "show", "--project", "a b"],
        p(&[
            "project", "ruling", "add", "--quote", "q", "--item", "it_bad",
        ]),
    ] {
        let o = pernix(&d, &fakes, &args, &[]);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
    }
    assert_eq!(
        expect(&d, &fakes, &[], &p(&["--json", "project", "rulings"]), 0),
        "[]\n"
    );
    let h = expect(&d, &fakes, &[], &p(&["--json", "project", "history"]), 0);
    assert_eq!(h, "[]\n");
}

/// it_2bee73ab1e point 4: a note refused for its size names the field and its limit.
#[test]
fn note_size_refusal_names_field_and_limit() {
    let (d, fakes, _) = world("cli-proj-note-limit");
    let fm = fm_env(&d, None);
    let fm = env_ref(&fm);
    let (long_title, long_text, long_machine) = ("t".repeat(121), "x".repeat(2049), "m".repeat(65));
    let cases = [
        (
            vec![
                "project",
                "context",
                "note",
                "--title",
                &long_title,
                "--text",
                "x",
            ],
            "bad-request: title: one line of at most 120 bytes",
        ),
        (
            vec![
                "project", "context", "note", "--title", "t", "--text", &long_text,
            ],
            "bad-request: text: 1 to 2048 bytes, not blank",
        ),
        (
            vec![
                "project",
                "context",
                "note",
                "--title",
                "t",
                "--text",
                "x",
                "--machine",
                &long_machine,
            ],
            "bad-request: machine: one line of at most 64 bytes",
        ),
    ];
    for (args, want) in cases {
        let o = pernix(&d, &fakes, &p(&args), &fm);
        let err = String::from_utf8(o.stderr).expect("utf-8");
        assert_eq!(o.status.code(), Some(15), "{args:?}: {err}");
        assert_eq!(err.trim_end(), want, "{args:?}");
    }
}

/// it_3402bde059: the foreman adds, changes, reads and removes a note; the list shows titles
/// only, `show` and `--full` the text. Prints each command for the PR evidence (`--nocapture`).
#[test]
fn notes_add_change_show_remove() {
    let (d, fakes, _) = world("cli-proj-notes");
    let fm = fm_env(&d, None);
    let fm = env_ref(&fm);
    let run = |args: &[&str], want: i32| {
        let o = pernix(&d, &fakes, &p(args), &fm);
        let (out, err) = (
            String::from_utf8(o.stdout).expect("utf-8"),
            String::from_utf8(o.stderr).expect("utf-8"),
        );
        eprintln!(
            "$ pernix {}\n{out}{err}(exit {:?})",
            args.join(" "),
            o.status.code()
        );
        assert_eq!(o.status.code(), Some(want), "{args:?}: {err}");
        out
    };
    let added = |out: &str| -> String {
        let v: Value = serde_json::from_str(out).expect("json");
        v["id"].as_str().expect("id").to_owned()
    };
    let first = added(&run(
        &[
            "--json",
            "project",
            "context",
            "note",
            "--title",
            "pnpm does not start",
            "--text",
            "Run bin/pnpm.mjs\nwith node 22.",
        ],
        0,
    ));
    run(
        &[
            "project",
            "context",
            "add",
            "--path",
            "docs/a.md",
            "--why",
            "design",
        ],
        0,
    );
    let list = run(&["project", "context"], 0);
    assert!(
        list.contains(&format!("{first}  note  pnpm does not start  by ")),
        "{list}"
    );
    assert!(!list.contains("node 22"), "{list}");
    let second = added(&run(
        &[
            "--json",
            "project",
            "context",
            "note",
            "--title",
            "pnpm does not start",
            "--text",
            "Run bin/pnpm.mjs with node 22.",
            "--machine",
            "mac-1",
            "--replaces",
            &first,
        ],
        0,
    ));
    let list = run(&["project", "context", "--full"], 0);
    assert!(!list.contains(&first), "{list}");
    assert!(
        list.contains("note  pnpm does not start  [machine mac-1]"),
        "{list}"
    );
    assert!(
        list.contains("    Run bin/pnpm.mjs with node 22.\n"),
        "{list}"
    );
    let one = run(&["project", "context", "show", &second], 0);
    assert!(
        one.starts_with(&format!("{second}  note  ")) && one.ends_with("node 22.\n"),
        "{one}"
    );
    // The replaced note is gone; a second change of it is refused.
    run(&["project", "context", "show", &first], 2);
    run(
        &[
            "project",
            "context",
            "note",
            "--title",
            "t",
            "--text",
            "x",
            "--replaces",
            &first,
        ],
        16,
    );
    run(
        &["project", "context", "note", "--title", "t", "--text", " "],
        15,
    );
    run(&["project", "context", "rm", &second], 0);
    assert!(!run(&["project", "context"], 0).contains("note"));
    // The 31st note is refused with the cap named.
    for n in 0..30 {
        let t = format!("note {n}");
        let o = pernix(
            &d,
            &fakes,
            &p(&["project", "context", "note", "--title", &t, "--text", "x"]),
            &fm,
        );
        assert_eq!(o.status.code(), Some(0), "{n}");
    }
    let o = pernix(
        &d,
        &fakes,
        &p(&["project", "context", "note", "--title", "t", "--text", "x"]),
        &fm,
    );
    let e = String::from_utf8(o.stderr).expect("utf-8");
    eprintln!(
        "$ pernix project context note --title t --text x  (31st)\n{e}(exit {:?})",
        o.status.code()
    );
    assert_eq!(o.status.code(), Some(15), "{e}");
    assert!(
        e.contains("bad-request: the project holds 30 notes: merge or remove one first"),
        "{e}"
    );
}

/// it_59e90fcbf6: the foreman sets a project entry on the human's word; the global entry
/// (machine-local) is set by the foreman on the human's word too.
#[test]
fn role_agent_writes() {
    let (d, fakes, _) = world("cli-role-agents");
    let fm = fm_env(&d, None);
    let fm = env_ref(&fm);
    // `settings` takes no `--project`.
    let run = |args: &[&str]| {
        let args = if args[0] == "project" {
            p(args)
        } else {
            args.to_vec()
        };
        let o = pernix(&d, &fakes, &args, &fm);
        let (out, err) = (
            String::from_utf8(o.stdout).expect("utf-8"),
            String::from_utf8(o.stderr).expect("utf-8"),
        );
        eprintln!(
            "$ pernix {}\n{out}{err}(exit {:?})",
            args.join(" "),
            o.status.code()
        );
        (o.status.code(), out, err)
    };
    let (code, _, err) = run(&[
        "project",
        "role-agent",
        "qa",
        "--agent",
        "claude",
        "--quote",
        "q",
    ]);
    assert_eq!(code, Some(0), "{err}");
    // Global: the foreman needs the human's words.
    let (code, _, err) = run(&["settings", "role-agent", "qa", "--agent", "claude"]);
    assert_eq!(code, Some(10), "{err}");
    let (code, out, err) = run(&[
        "settings",
        "role-agent",
        "qa",
        "--agent",
        "claude",
        "--model",
        "sonnet",
        "--quote",
        "use sonnet for qa",
    ]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("qa  claude sonnet -  set "), "{out}");
    assert!(out.contains("quote \"use sonnet for qa\""), "{out}");
    let (_, out, _) = run(&["settings", "role-agents"]);
    assert!(out.contains("qa  claude sonnet -"), "{out}");
    // A later change replaces the entry; the earlier one stays readable with its quote.
    let (code, _, err) = run(&[
        "settings",
        "role-agent",
        "qa",
        "--unset",
        "--quote",
        "drop it",
    ]);
    assert_eq!(code, Some(0), "{err}");
    let (_, out, _) = run(&["settings", "role-agents"]);
    let (now, history) = out.split_once("history:\n").expect("history");
    assert!(now.starts_with("qa  unset  set "), "{now}");
    assert_eq!(now.lines().count(), 1, "{now}");
    let lines: Vec<&str> = history.lines().collect();
    assert_eq!(lines.len(), 2, "{history}");
    assert!(
        lines[0].contains("quote \"use sonnet for qa\""),
        "{history}"
    );
    assert!(lines[1].contains("quote \"drop it\""), "{history}");
}

/// it_59e90fcbf6: the foreman sets a project entry on the human's word, and reads it back.
#[test]
fn project_role_agent_set_and_read() {
    let (d, fakes, _) = world("cli-role-agents-on");
    let fm = fm_env(&d, None);
    let fm = env_ref(&fm);
    let o = pernix(
        &d,
        &fakes,
        &p(&[
            "project",
            "role-agent",
            "qa",
            "--agent",
            "claude",
            "--quote",
            "q",
        ]),
        &fm,
    );
    assert_eq!(o.status.code(), Some(0));
    let v: Value = serde_json::from_str(&expect(
        &d,
        &fakes,
        &[],
        &p(&["--json", "project", "show"]),
        0,
    ))
    .expect("json");
    assert_eq!(v["roleAgents"][0]["entry"]["agent"], "claude");
}

/// pause-agents R7: the foreman pauses two projects on the human's quote, both pauses show in
/// `project show --json`, a resume lifts one, a second pause of a paused project exits 10, and
/// the foreman without a quote exits 10.
#[test]
fn foreman_pauses_and_resumes_projects() {
    let (d, fakes, _) = world("cli-pauses");
    let fm = fm_env(&d, None);
    let fm = env_ref(&fm);
    expect(
        &d,
        &fakes,
        &fm,
        &[
            "project",
            "pause",
            "--project",
            KEY,
            "--project",
            EMPTY,
            "--reason",
            "Orca Restart",
            "--quote",
            "pause both",
        ],
        0,
    );
    let shown = |key: &str| -> Value {
        serde_json::from_str(&expect(
            &d,
            &fakes,
            &[],
            &["--json", "project", "show", "--project", key],
            0,
        ))
        .expect("json")
    };
    let v = shown(KEY);
    assert_eq!(v["pause"]["project"], KEY, "{v}");
    assert_eq!(v["pause"]["by"], "foreman", "{v}");
    assert_eq!(v["pause"]["reason"], "Orca Restart", "{v}");
    assert_eq!(shown(EMPTY)["pause"]["project"], EMPTY);

    expect(
        &d,
        &fakes,
        &fm,
        &[
            "project",
            "resume",
            "--project",
            KEY,
            "--quote",
            "resume it",
        ],
        0,
    );
    let v = shown(KEY);
    assert!(v.get("pause").is_none(), "{v}");
    assert_eq!(shown(EMPTY)["pause"]["project"], EMPTY);

    expect(
        &d,
        &fakes,
        &[],
        &["project", "pause", "--project", EMPTY],
        10,
    );
    let o = pernix(&d, &fakes, &["project", "pause", "--project", KEY], &fm);
    assert_eq!(o.status.code(), Some(10));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("with --quote"), "{err}");
}
