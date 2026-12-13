//! An item abandoned as superseded reads `replaced by <id>` in `item list` and `item show`; a
//! dropped one keeps `abandoned`. Both outcomes reach the board JSON entry.

mod common;

use common::{expect, world};
use serde_json::Value;

#[test]
fn superseded_item_reads_replaced_by_and_dropped_keeps_abandoned() {
    let (d, fakes) = world("cli-replaced", &[]);
    let desc = d.scratch.root.join("desc.md");
    std::fs::write(&desc, "d").unwrap();
    let desc = desc.to_str().unwrap().to_owned();
    let run = |args: &[&str]| expect(&d, &fakes, &[], args, 0);
    let create = |title: &str| -> String {
        let out = run(&[
            "--json",
            "item",
            "create",
            "--type",
            "task",
            "--title",
            title,
            "--project",
            "proj",
            "--repo",
            "r1",
            "--description-file",
            &desc,
            "--qa",
            "yes",
        ]);
        let v: Value = serde_json::from_str(&out).unwrap();
        v["item"].as_str().unwrap().to_owned()
    };
    let (old, new, plain) = (create("Old"), create("New"), create("Plain"));
    run(&[
        "item",
        "move",
        &old,
        "--to",
        "abandoned",
        "--superseded-by",
        &new,
        "--reason",
        "Merged",
    ]);
    run(&[
        "item",
        "move",
        &plain,
        "--to",
        "abandoned",
        "--reason",
        "Not needed",
    ]);

    let list = run(&["item", "list"]);
    let line = |id: &str| list.lines().find(|l| l.starts_with(id)).unwrap().to_owned();
    assert!(line(&old).contains(&format!("replaced by {new}")), "{list}");
    assert!(!line(&old).contains("abandoned"), "{list}");
    assert!(line(&plain).contains("abandoned"), "{list}");
    assert!(!line(&plain).contains("replaced"), "{list}");

    let shown = run(&["item", "show", &old]);
    assert!(
        shown
            .lines()
            .next()
            .unwrap()
            .contains(&format!("replaced by {new}")),
        "{shown}"
    );

    let board: Value = serde_json::from_str(&run(&["--json", "item", "list"])).unwrap();
    let outcome = |id: &str| {
        board["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap()["outcome"]
            .clone()
    };
    assert_eq!(outcome(&old), serde_json::json!({ "superseded": new }));
    assert_eq!(outcome(&plain), "dropped");
}
