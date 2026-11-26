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

fn scan(dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).expect("read dir") {
        let p = e.expect("entry").path();
        if p.is_dir() {
            scan(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            let src = std::fs::read_to_string(&p).expect("read source");
            out.extend(offenders(&src, &p.display().to_string()));
        }
    }
}

#[test]
fn engine_and_api_spawn_nothing() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for c in ["pernix-engine", "pernix-api"] {
        scan(&crates.join(c).join("src"), &mut found);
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
