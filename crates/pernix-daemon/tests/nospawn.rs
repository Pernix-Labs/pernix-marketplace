//! The engine and the api spawn no process (P1 D4, R12.8): no `std::process` in their sources
//! except `std::process::id()` (reads the own pid, spawns nothing), no `tokio::process`, no
//! `Command::new`. Spawning stays in `pernix-store` (git, CI recorder `gh`) and `pernix-orca` (orca CLI).

use std::path::Path;

/// `file:line: text` for every spawn-capable use in `src`.
fn offenders(src: &str, file: &str) -> Vec<String> {
    src.lines()
        .enumerate()
        .filter(|(_, l)| {
            let code = l.split("//").next().unwrap_or("");
            let std_process = code
                .match_indices("std::process")
                .any(|(i, m)| !code[i + m.len()..].starts_with("::id()"));
            std_process || code.contains("tokio::process") || code.contains("Command::new")
        })
        .map(|(n, l)| format!("{file}:{}: {}", n + 1, l.trim()))
        .collect()
}

fn scan(dir: &Path, check: fn(&str, &str) -> Vec<String>, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).expect("read dir") {
        let p = e.expect("entry").path();
        if p.is_dir() {
            scan(&p, check, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            let src = std::fs::read_to_string(&p).expect("read source");
            out.extend(check(&src, &p.display().to_string()));
        }
    }
}

#[test]
fn engine_and_api_spawn_nothing() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for c in ["pernix-engine", "pernix-api"] {
        scan(&crates.join(c).join("src"), offenders, &mut found);
    }
    assert!(
        found.is_empty(),
        "process use in engine/api:\n{}",
        found.join("\n")
    );
}

#[test]
fn scanner_catches_spawns() {
    for bad in [
        "use std::process::Command;",
        "let c = std::process::Command::new(\"git\");",
        "use std::process;",
        "std::process::exit(1);",
        "let c = tokio::process::Command::new(\"orca\");",
        "let c = Command::new(\"gh\");",
    ] {
        assert_eq!(offenders(bad, "x.rs").len(), 1, "{bad}");
    }
    for fine in [
        "let me = std::process::id();",
        "// std::process::Command is not used here",
        "format!(\"{}\", std::process::id())",
    ] {
        assert!(offenders(fine, "x.rs").is_empty(), "{fine}");
    }
}

/// `pernix-*` packages a manifest links into its binaries: `[dependencies]`, `[build-dependencies]`
/// and `[target.<spec>.dependencies]` (`<spec>` bare, `'…'` or `"…"`), plus their `[….x]` table
/// forms, never `[dev-dependencies]`. A `package = "…"` rename names the package, not the key.
fn normal_deps(manifest: &str) -> Vec<String> {
    // Header -> the part after `dependencies` (`""` or `".key"`) when the section links.
    fn linked(h: &str) -> Option<&str> {
        let h = match h.strip_prefix("target.") {
            Some(t) => match t.chars().next() {
                Some(q @ ('\'' | '"')) => t[1..].split_once(q)?.1.strip_prefix('.')?,
                _ => t.split_once('.')?.1,
            },
            None => h,
        };
        h.strip_prefix("dependencies")
            .or_else(|| h.strip_prefix("build-dependencies"))
    }
    let package = |v: &str| {
        v.split(['{', ',', '}']).find_map(|kv| {
            let v = kv
                .trim()
                .strip_prefix("package")?
                .trim_start()
                .strip_prefix('=')?;
            Some(v.trim().trim_matches(['"', '\'']).to_string())
        })
    };
    let (mut list, mut table, mut out) = (false, false, Vec::new());
    for l in manifest.lines() {
        let l = l.split('#').next().unwrap_or("").trim();
        if let Some(h) = l.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            let rest = linked(h.trim());
            list = rest == Some("");
            table = false;
            if let Some(key) = rest.and_then(|r| r.strip_prefix('.')) {
                out.push(key.trim_matches(['"', '\'']).to_string());
                table = true;
            }
        } else if table {
            if let (Some(p), Some(last)) = (package(l), out.last_mut()) {
                *last = p;
            }
        } else if list && !l.is_empty() {
            let (key, value) = l.split_once('=').unwrap_or((l, ""));
            let key = key
                .split('.')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(['"', '\'']);
            out.push(package(value).unwrap_or_else(|| key.to_string()));
        }
    }
    out.retain(|n| n.starts_with("pernix-"));
    out
}

/// Every crate `pernixd` can link: the normal-dependency closure of daemon, api and engine.
fn daemon_closure() -> Vec<String> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut seen: Vec<String> = ["pernix-daemon", "pernix-api", "pernix-engine"]
        .map(String::from)
        .into();
    let mut i = 0;
    while let Some(c) = seen.get(i) {
        let manifest =
            std::fs::read_to_string(crates.join(c).join("Cargo.toml")).expect("read manifest");
        for d in normal_deps(&manifest) {
            if !seen.contains(&d) {
                seen.push(d);
            }
        }
        i += 1;
    }
    seen
}

#[test]
fn daemon_dependency_graph_excludes_writer() {
    let parsed = normal_deps(
        "[package]\nname = \"x\"\n[dependencies]\npernix-a = { path = \"../a\" }\nserde = \"1\"\n\
         [target.'cfg(unix)'.dependencies]\npernix-b.workspace = true\n[build-dependencies]\npernix-c = \"1\"\n\
         [dev-dependencies]\npernix-dev = { path = \"../dev\" }\n[dependencies.pernix-d]\npath = \"../d\"\n\
         [dev-dependencies.pernix-dev2]\npath = \"../dev2\"\n",
    );
    assert_eq!(parsed, ["pernix-a", "pernix-b", "pernix-c", "pernix-d"]);
    for (manifest, want) in [
        (
            "[target.\"cfg(unix)\".dependencies]\npernix-cli = { path = \"../cli\" }\n",
            &["pernix-cli"][..],
        ),
        (
            "[dependencies] # linked\npernix-cli = { path = \"../cli\" }\n",
            &["pernix-cli"],
        ),
        (
            "[dependencies]\nx = { package = \"pernix-cli\", path = \"../cli\" }\n",
            &["pernix-cli"],
        ),
        (
            "[dependencies.x]\npackage = \"pernix-cli\"\npath = \"../cli\"\n",
            &["pernix-cli"],
        ),
    ] {
        assert_eq!(normal_deps(manifest), want, "{manifest}");
    }

    let closure = daemon_closure();
    for must in ["pernix-orca", "pernix-store", "pernix-model"] {
        assert!(
            closure.iter().any(|c| c == must),
            "walk missed {must}: {closure:?}"
        );
    }
    assert!(
        !closure.iter().any(|c| c == "pernix-cli"),
        "pernixd links the worker-start writer crate pernix-cli: {closure:?}"
    );
}

/// `file:line: text` naming the writer in `src`.
fn writer_names(src: &str, file: &str, strict: bool) -> Vec<String> {
    src.lines()
        .enumerate()
        .filter(|(_, l)| {
            l.contains("orca_write")
                || l.contains("worker_start(")
                || (strict && l.contains("worker-start"))
        })
        .map(|(n, l)| format!("{file}:{}: {}", n + 1, l.trim()))
        .collect()
}

#[test]
fn daemon_sources_never_name_worker_start() {
    // Rule (coordinator msg_d869adb5fec2, narrows C12): whole closure fails on `orca_write` and the writer call `worker_start(`,
    // the matrix field `worker_start` stays allowed; engine, api and daemon also fail on `worker-start` anywhere.
    assert_eq!(writer_names("orca_write::run()", "x.rs", false).len(), 1);
    assert_eq!(
        writer_names("let r = worker_start(&exe, &a, t);", "x.rs", false).len(),
        1
    );
    assert_eq!(
        writer_names("// calls orca worker-start", "x.rs", true).len(),
        1
    );
    for fine in [
        "worker_start: m.worker_start,",
        "pub worker_start: Option<&'a str>,",
    ] {
        assert!(writer_names(fine, "x.rs", true).is_empty(), "{fine}");
    }
    assert!(writer_names("// orca worker-start", "x.rs", false).is_empty());

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for c in daemon_closure() {
        let check: fn(&str, &str) -> Vec<String> = match c.as_str() {
            "pernix-engine" | "pernix-api" | "pernix-daemon" => |s, f| writer_names(s, f, true),
            _ => |s, f| writer_names(s, f, false),
        };
        scan(&crates.join(&c).join("src"), check, &mut found);
    }
    assert!(
        found.is_empty(),
        "daemon-side sources name the writer:\n{}",
        found.join("\n")
    );
}

/// Quoted Orca write verbs (doorbell S1 C1, C2): orchestration writes and the `terminal` /
/// `worktree` write subcommands, as argv literals.
const WRITE_VERBS: [&str; 18] = [
    "\"send\"",
    "\"reply\"",
    "\"ask\"",
    "\"check\"",
    "\"task-create\"",
    "\"task-update\"",
    "\"worker-start\"",
    "\"worker-release\"",
    "\"run-create\"",
    "\"gate-resolve\"",
    "\"create\"",
    "\"split\"",
    "\"close\"",
    "\"rename\"",
    "\"focus\"",
    "\"rm\"",
    "\"hide\"",
    "\"unhide\"",
];

/// The doorbell, the one Orca CLI write site (C1); the only file allowed `"send"`.
const BELL: &str = "pernix-orca/src/bell.rs";
/// Help's Orca writes (ADR 0001): the only other file with Orca CLI writes. Exactly these verbs,
/// and `repo add` as one line; no `orchestration`.
const HELP: &str = "pernix-orca/src/help.rs";
const HELP_VERBS: [&str; 4] = ["\"create\"", "\"send\"", "\"hide\"", "\"unhide\""];
const REPO_ADD: &str = "\"repo\", \"add\"";

/// `file:line: text` for every quoted write verb in the linked part of `src` (up to its first
/// `#[cfg(test)]`); `"send"` is allowed in [`BELL`] only, and [`HELP_VERBS`], `repo add` and no
/// `orchestration` in [`HELP`] only.
fn write_verbs(src: &str, file: &str) -> Vec<String> {
    let path = file.replace('\\', "/");
    let (bell, help) = (path.ends_with(BELL), path.ends_with(HELP));
    src.lines()
        .take_while(|l| l.trim() != "#[cfg(test)]")
        .enumerate()
        .filter(|(_, l)| {
            let verb = WRITE_VERBS.iter().any(|v| {
                l.contains(v) && !(bell && *v == "\"send\"") && !(help && HELP_VERBS.contains(v))
            });
            verb || (!help && l.contains(REPO_ADD)) || (help && l.contains("orchestration"))
        })
        .map(|(n, l)| format!("{file}:{}: {}", n + 1, l.trim()))
        .collect()
}

/// Files of `src` (linked part) holding a quoted `"send"`.
fn send_sites(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .filter(|(_, src)| {
            src.lines()
                .take_while(|l| l.trim() != "#[cfg(test)]")
                .any(|l| l.contains("\"send\""))
        })
        .map(|(f, _)| f.replace('\\', "/"))
        .collect()
}

/// Every `.rs` under `dir`, as (path, text); `skip` = a path part left out (`src/bin`).
fn sources(dir: &Path, skip: Option<&str>, out: &mut Vec<(String, String)>) {
    for e in std::fs::read_dir(dir).expect("read dir") {
        let p = e.expect("entry").path();
        let name = p.display().to_string().replace('\\', "/");
        if skip.is_some_and(|s| name.ends_with(s)) {
            continue;
        }
        if p.is_dir() {
            sources(&p, skip, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push((name, std::fs::read_to_string(&p).expect("read source")));
        }
    }
}

/// Linked sources of the crates the write rules hold strictly: engine, api, daemon, and
/// pernix-orca without `src/bin/` (fake-orca, test only).
fn strict_sources() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    for c in daemon_closure() {
        match c.as_str() {
            "pernix-engine" | "pernix-api" | "pernix-daemon" => {
                sources(&crates.join(&c).join("src"), None, &mut out);
            }
            "pernix-orca" => sources(&crates.join(&c).join("src"), Some("/src/bin"), &mut out),
            _ => {}
        }
    }
    out
}

/// C1 and ADR 0001: `crates/pernix-orca/src/bell.rs` and `help.rs` are the only daemon-side files
/// with an Orca write verb. `"send"` is the doorbell's, and `help.rs` may name only its own verbs.
#[test]
fn only_bell_and_help_write_to_orca() {
    // Self-test: a planted second site fails, so does any other verb, even in the bell or help.
    let planted = [
        (format!("x/{BELL}"), "let a = [\"send\"];\n".to_owned()),
        (
            format!("x/{HELP}"),
            "let a = [\"create\", \"send\"];\n".to_owned(),
        ),
        (
            "x/pernix-api/src/other.rs".into(),
            "[\"orchestration\", \"send\"]\n".into(),
        ),
    ];
    assert_eq!(send_sites(&planted).len(), 3);
    assert_eq!(write_verbs(&planted[2].1, &planted[2].0).len(), 1);
    assert!(write_verbs(&planted[0].1, &planted[0].0).is_empty());
    assert!(write_verbs(&planted[1].1, &planted[1].0).is_empty());
    assert_eq!(write_verbs("[\"send\", \"reply\"]", BELL).len(), 1);
    assert_eq!(write_verbs("\"check\"", "x.rs").len(), 1);
    assert!(write_verbs("#[cfg(test)]\n\"check\"", "x.rs").is_empty());
    assert_eq!(write_verbs("\"close\"", &format!("x/{HELP}")).len(), 1);
    assert_eq!(
        write_verbs("[\"orchestration\", \"x\"]", &format!("x/{HELP}")).len(),
        1
    );
    assert_eq!(write_verbs("[\"repo\", \"add\"]", "x.rs").len(), 1);
    assert!(write_verbs("[\"repo\", \"add\"]", &format!("x/{HELP}")).is_empty());
    assert_eq!(write_verbs("\"hide\"", "x.rs").len(), 1);

    let files = strict_sources();
    let sites = send_sites(&files);
    assert!(
        sites.len() == 2
            && sites.iter().any(|f| f.ends_with(BELL))
            && sites.iter().any(|f| f.ends_with(HELP)),
        "Orca send sites: {sites:?}"
    );
    let found: Vec<String> = files.iter().flat_map(|(f, s)| write_verbs(s, f)).collect();
    assert!(
        found.is_empty(),
        "daemon-side sources name an Orca write verb:\n{}",
        found.join("\n")
    );
}

/// C3: `pernix-orca` links `pernix-rules` for `HelpCommand` only (ADR 0001), so it cannot name
/// an item type outside `help.rs`.
#[test]
fn bell_crate_links_no_model() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pernix-orca/Cargo.toml");
    let deps = normal_deps(&std::fs::read_to_string(manifest).expect("read manifest"));
    assert_eq!(deps, ["pernix-rules"], "pernix-orca links {deps:?}");
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../pernix-orca/src"),
        Some("/src/bin"),
        &mut files,
    );
    let named: Vec<String> = files
        .iter()
        .filter(|(f, _)| !f.ends_with(HELP))
        .flat_map(|(f, s)| {
            s.lines()
                .enumerate()
                .filter(|(_, l)| l.contains("pernix_rules") || l.contains("pernix_model"))
                .map(move |(n, l)| format!("{f}:{}: {}", n + 1, l.trim()))
        })
        .collect();
    assert!(named.is_empty(), "item types outside help.rs:\n{named:?}");
}

/// The doorbell lane: the one file that calls `bell::ring`, `bell::cli` and `bell_job` (C4).
const LANE: &str = "pernix-api/src/bell.rs";
/// The one place outside the lane that names the production ring: `serve` spawning the lane.
const SERVE: &str = "pernix-api/src/lib.rs";
const SERVE_RING: &str = "bell::orca_ring(&p.orca)";

/// `file:line: text` for every C4 breach in `src`.
fn ring_names(src: &str, file: &str) -> Vec<String> {
    let f = file.replace('\\', "/");
    if f.ends_with(LANE) {
        return Vec::new();
    }
    let engine = f.contains("pernix-engine/");
    let mut out = Vec::new();
    let mut serve_rings = 0;
    // A `use` statement naming a `bell` module, gathered across lines: (first line, text).
    let mut stmt: Option<(usize, String)> = None;
    for (n, l) in src.lines().enumerate() {
        let code = l.split("//").next().unwrap_or("");
        let hit = |why: &str| format!("{f}:{}: {why}: {}", n + 1, l.trim());
        if f.ends_with(SERVE) && code.contains(SERVE_RING) {
            serve_rings += 1;
            if serve_rings > 1 {
                out.push(hit("second production ring"));
            }
            continue;
        }
        if ["orca_ring", "bell::cli", "bell::ring"]
            .iter()
            .any(|w| code.contains(w))
            || (!engine && code.contains("bell_job"))
        {
            out.push(hit("doorbell send named"));
            continue;
        }
        let t = code.trim_start();
        if stmt.is_none() && (t.starts_with("use ") || t.contains(" use ")) {
            stmt = Some((n, String::new()));
        }
        if let Some((first, text)) = &mut stmt {
            text.push_str(code);
            text.push(' ');
            if code.contains(';') {
                // A `ring`/`cli` import, a glob or a renamed bell module reach the send unnamed.
                let words: Vec<&str> = text
                    .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '*'))
                    .collect();
                let bell = words.iter().position(|w| *w == "bell");
                if bell.is_some_and(|b| {
                    words[b..]
                        .iter()
                        .any(|w| ["ring", "cli", "as"].contains(w) || w.contains('*'))
                }) {
                    out.push(format!(
                        "{f}:{}: doorbell send imported: {}",
                        *first + 1,
                        text.trim()
                    ));
                }
                stmt = None;
            }
        }
    }
    out
}

/// C4: only the api bell lane calls `bell::ring`, `bell::cli` and `bell_job` (the engine
/// defines `bell_job`; `pernix-orca` defines `ring` and `cli`), and only `serve` names the lane's
/// production ring, once. No route or handler reaches the send by another name or an import.
#[test]
fn ring_only_from_lane() {
    // Self-test: planted handlers reaching the send by any path fail.
    let api = "x/pernix-api/src/routes.rs";
    for planted in [
        "let mut r = crate::bell::orca_ring(cfg);",
        "let r = orca_ring;",
        "let mut c = pernix_orca::bell::cli(cfg);",
        "let o = pernix_engine::pernix_orca::bell::ring(&mut c, &r, &[]);",
        "use pernix_orca::bell::{cli, ring};",
        "use pernix_engine::pernix_orca::bell::{\n    Outcome,\n    ring,\n};",
        "use pernix_orca::bell::ring as knock;",
        "use pernix_orca::bell as b;",
        "use pernix_orca::bell::*;",
        "pub use crate::bell::orca_ring;",
        "let j = c.bell_job(now);",
    ] {
        assert_eq!(ring_names(planted, api).len(), 1, "missed: {planted}");
    }
    let serve = format!("x/{SERVE}");
    assert!(ring_names(&format!("    {SERVE_RING},"), &serve).is_empty());
    assert_eq!(
        ring_names(&format!("{SERVE_RING},\n{SERVE_RING},"), &serve).len(),
        1
    );
    assert_eq!(ring_names("let r = bell::orca_ring(cfg);", &serve).len(), 1);
    let engine = "x/pernix-engine/src/core.rs";
    assert!(ring_names("pub fn bell_job(&mut self) {}", engine).is_empty());
    assert!(
        ring_names(
            "use pernix_orca::bell::{Code, Mailbox, Outcome, Ring};",
            engine
        )
        .is_empty()
    );
    assert!(ring_names("pub ring: pernix_orca::bell::Ring,", engine).is_empty());
    assert!(ring_names("bell::ring(&mut c, r, &[])", &format!("x/{LANE}")).is_empty());

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    // Every crate but `pernix-orca`, which defines `ring` and `cli`.
    for e in std::fs::read_dir(&crates).expect("crates") {
        let src = e.expect("entry").path().join("src");
        if src.is_dir() && !src.starts_with(crates.join("pernix-orca")) {
            sources(&src, None, &mut files);
        }
    }
    let lane = files
        .iter()
        .find(|(f, _)| f.ends_with(LANE))
        .expect("lane source");
    for call in ["bell::ring(", "bell::cli(", "bell_job("] {
        assert!(lane.1.contains(call), "{LANE}: the lane must hold {call}");
    }
    let found: Vec<String> = files.iter().flat_map(|(f, s)| ring_names(s, f)).collect();
    assert!(
        found.is_empty(),
        "doorbell send reachable outside the lane:\n{}",
        found.join("\n")
    );
}

/// `file:line: text` naming an Orca write in `src` (spec-engine "No Orca write from pernixd" 2):
/// the writer modules and calls anywhere; with `strict`, the Orca verbs too.
fn orca_write_names(src: &str, file: &str, strict: bool) -> Vec<String> {
    const CALLS: [&str; 7] = [
        "orca_write",
        "orca_worker",
        "task_create(",
        "task_update_blocked(",
        "worker_release(",
        "terminal_close(",
        "worktree_rm(",
    ];
    const VERBS: [&str; 5] = [
        "task-create",
        "task-update",
        "worker-release",
        "terminal close",
        "worktree rm",
    ];
    src.lines()
        .enumerate()
        .filter(|(_, l)| {
            CALLS.iter().any(|n| l.contains(n)) || (strict && VERBS.iter().any(|n| l.contains(n)))
        })
        .map(|(n, l)| format!("{file}:{}: {}", n + 1, l.trim()))
        .collect()
}

#[test]
fn daemon_sources_never_name_orca_writes() {
    for bad in [
        "use pernix_cli::orca_worker;",
        "let t = task_create(&exe, &f, &[], k)?;",
        "task_update_blocked(&exe, &t, k)",
        "orca_worker::worker_release(&exe, d)",
        "terminal_close(&exe, h)",
        "worktree_rm(&exe, w, true)",
    ] {
        assert_eq!(orca_write_names(bad, "x.rs", false).len(), 1, "{bad}");
    }
    for verb in [
        "// orca orchestration task-create",
        "\"task-update\"",
        "worker-release",
        "orca terminal close",
        "orca worktree rm",
    ] {
        assert_eq!(orca_write_names(verb, "x.rs", true).len(), 1, "{verb}");
        assert!(orca_write_names(verb, "x.rs", false).is_empty(), "{verb}");
    }
    for fine in ["let created = 3;", "task_list(", "worker_show("] {
        assert!(orca_write_names(fine, "x.rs", true).is_empty(), "{fine}");
    }

    // Doorbell C2: the quoted write verbs join the strict rule; pernix-orca is strict too,
    // except `src/bin/` (fake-orca), `"send"` in the bell and `HELP_VERBS` in `help.rs`.
    assert_eq!(write_verbs("\"worker-start\"", "x.rs").len(), 1);

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for c in daemon_closure() {
        let check: fn(&str, &str) -> Vec<String> = match c.as_str() {
            "pernix-engine" | "pernix-api" | "pernix-daemon" => |s, f| orca_write_names(s, f, true),
            _ => |s, f| orca_write_names(s, f, false),
        };
        scan(&crates.join(&c).join("src"), check, &mut found);
    }
    for (f, s) in strict_sources() {
        found.extend(orca_write_names(&s, &f, true));
        found.extend(write_verbs(&s, &f));
    }
    found.sort();
    found.dedup();
    assert!(
        found.is_empty(),
        "daemon-side sources name an Orca write:\n{}",
        found.join("\n")
    );
}

/// The Help lane, the one file that names `pernix_orca::help` (ADR 0001, design section 1).
const HELP_LANE: &str = "pernix-api/src/help.rs";

/// `file:line: text` for every use of the Help writes module in `src` outside the lane.
fn help_names(src: &str, file: &str) -> Vec<String> {
    let f = file.replace('\\', "/");
    if f.ends_with(HELP_LANE) {
        return Vec::new();
    }
    src.lines()
        .enumerate()
        .filter(|(_, l)| {
            let code = l.split("//").next().unwrap_or("");
            code.contains("pernix_orca::help")
                || (code.contains("pernix_orca::{")
                    && code
                        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .any(|w| w == "help"))
        })
        .map(|(n, l)| format!("{f}:{}: {}", n + 1, l.trim()))
        .collect()
}

#[test]
fn only_the_help_lane_calls_help_writes() {
    let routes = "x/pernix-api/src/routes.rs";
    assert_eq!(
        help_names("use pernix_orca::help::create;", routes).len(),
        1
    );
    assert_eq!(
        help_names("use pernix_orca::{help, Config};", routes).len(),
        1
    );
    assert!(help_names("use pernix_orca::help::create;", &format!("x/{HELP_LANE}")).is_empty());
    assert!(help_names("// pernix_orca::help", routes).is_empty());

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for e in std::fs::read_dir(&crates).expect("crates") {
        let src = e.expect("entry").path().join("src");
        if src.is_dir() {
            sources(&src, None, &mut files);
        }
    }
    let found: Vec<String> = files.iter().flat_map(|(f, s)| help_names(s, f)).collect();
    assert!(
        found.is_empty(),
        "Help writes used outside the lane:\n{}",
        found.join("\n")
    );
}
