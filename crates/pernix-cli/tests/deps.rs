//! R16.4: `pernix` links only the allowed crates (no api, engine, store, axum, hyper, tokio);
//! `pernix-rules` is allowed since spec-engine (design "Architecture": pure, no I/O).

const ALLOWED: [&str; 9] = [
    "clap",
    "getrandom",
    "pernix-model",
    "pernix-orca",
    "pernix-rules",
    "pernix-svc",
    "serde",
    "serde_json",
    "sha2",
];

/// Keys of the `[dependencies]` table of a Cargo manifest.
fn dependency_keys(manifest: &str) -> Vec<&str> {
    let mut keys: Vec<&str> = manifest
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != "[dependencies]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim()))
        .collect();
    keys.sort_unstable();
    keys
}

#[test]
fn normal_dependencies_are_the_allowed_set() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("read Cargo.toml");
    assert_eq!(dependency_keys(&manifest), ALLOWED);
}

#[test]
fn parser_reads_only_the_dependencies_table() {
    let m = "[package]\nname = \"x\"\n\n[dependencies]\n# c\nb = 1\na = { path = \"a\" }\n\n[dev-dependencies]\nz = 1\n";
    assert_eq!(dependency_keys(m), ["a", "b"]);
}
