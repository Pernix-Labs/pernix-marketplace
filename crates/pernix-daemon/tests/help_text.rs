//! R3.10, R15.2 to R15.5: the text Help runs with is part A of the approved instructions, word for word.

use std::path::Path;

mod support;

#[cfg(unix)]
#[allow(dead_code)]
#[path = "support/help_world.rs"]
mod help_world;
#[cfg(unix)]
use help_world::World;

#[cfg(unix)]
use serde_json::{Value, json};
#[cfg(unix)]
use support::peer_json;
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

/// Each page the text lists is a route of the web app.
#[test]
fn listed_pages_are_routes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let text = read_lf(&root.join("src/pernix/help/AGENTS.md"));
    let routes = read_lf(&root.join("web/src/routes.ts"));
    let pages: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("- `/")?.split('`').next())
        .collect();
    assert!(!pages.is_empty(), "no page found in the text");
    for page in pages {
        let path = format!("path: \"/{}\",", page.replace("<item id>", ":id"));
        assert!(routes.contains(&path), "no route of routes.ts: /{page}");
    }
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

/// R3.10, R15.2: with the real text and a folder under the scratch HOME, the lane runs turns and
/// still makes no folder, no Orca entry, no terminal and no list before setup.
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn lane_makes_nothing_before_setup() {
    let mut w = World::new("help-text-lane");
    w.d.help_text = Some(include_str!("../../../src/pernix/help/AGENTS.md"));
    let folder = w.d.scratch.root.join("home").join(".pernix-help");
    w.move_folder(folder.clone(), folder.clone());
    w.look(2_100).await;
    let turns = w.d.running.as_ref().expect("running").help_progress().0;
    assert!(turns > 0, "the lane ran no turn");
    assert!(w.writes().is_empty(), "{:?}", w.writes());
    assert!(!folder.exists(), "help folder made before setup");
    let list = std::fs::read_to_string(w.d.data.join("help").join("terminals.json"))
        .unwrap_or_else(|_| r#"{"v":1,"terminals":[]}"#.to_owned());
    let list: Value = serde_json::from_str(&list).expect("terminals list");
    assert_eq!(list["terminals"], json!([]), "{list}");
    assert_eq!(w.help().await["state"], "not-set-up");
}

/// R3.3, R15.2: the real pernixd answers the state of Help before setup, with its own text.
#[cfg(unix)]
#[test]
fn pernixd_answers_help_not_set_up_with_its_text() {
    let s = Scratch::new("help-text-answer");
    let data = s.root.join("data");
    let mut p = Proc::spawn(&s, &data, &[]);
    p.wait_up();
    let v = peer_json(&data, "/api/help");
    assert_eq!(v["state"], "not-set-up", "{v}");
    assert_eq!(v["text"], "Set up Help.", "{v}");
    assert!(!s.root.join("home").join(".pernix-help").exists());
}
