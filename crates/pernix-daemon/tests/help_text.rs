//! R3.10, R15.2 to R15.5: the text Help runs with is part A of the approved instructions, word for word.

use std::path::Path;

mod support;

use support::{Proc, Scratch};

fn read_lf(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// The lines between the part A and part B headings, trimmed, with one line end.
fn part_a(doc: &str) -> String {
    let lines: Vec<&str> = doc.lines().collect();
    let head = lines
        .iter()
        .position(|l| l.starts_with("## Part A"))
        .expect("part A heading");
    let tail = lines
        .iter()
        .position(|l| l.starts_with("## Part B"))
        .expect("part B heading");
    format!("{}\n", lines[head + 1..tail].join("\n").trim())
}

#[test]
fn agents_md_is_part_a_word_for_word() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let doc = read_lf(
        &root
            .join("docs")
            .join("specs")
            .join("2027-01-01-help-chats")
            .join("help-instructions.md"),
    );
    let agents = read_lf(
        &root
            .join("src")
            .join("pernix")
            .join("help")
            .join("AGENTS.md"),
    );
    assert_eq!(agents, part_a(&doc));
}

/// R3.10: a daemon process with Help not set up makes no help folder under its scratch HOME.
#[test]
fn pernixd_without_setup_makes_no_help_folder() {
    let s = Scratch::new("help-text-nosetup");
    let data = s.root.join("data");
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    assert!(!s.root.join("home").join(".pernix-help").exists());
}
