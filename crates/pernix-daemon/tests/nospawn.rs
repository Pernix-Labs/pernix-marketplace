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

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for c in daemon_closure() {
        let check: fn(&str, &str) -> Vec<String> = match c.as_str() {
            "pernix-engine" | "pernix-api" | "pernix-daemon" => |s, f| orca_write_names(s, f, true),
            _ => |s, f| orca_write_names(s, f, false),
        };
        scan(&crates.join(&c).join("src"), check, &mut found);
    }
    assert!(
        found.is_empty(),
        "daemon-side sources name an Orca write:\n{}",
        found.join("\n")
    );
}
