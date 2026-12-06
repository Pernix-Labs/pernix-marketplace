//! Notes and Request Changes through the binary (R9, K25, ruling H3): add/edit/delete, the
//! `design.md:3` / `design.md:7-9` lines, newest version by name, `--version`, terminal item.

mod common;

use common::{expect, pernix, world};
use serde_json::Value;

#[test]
fn notes_lines_versions_and_request_changes() {
    let (d, fakes) = world("cli-notes", &[]);
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let file = |name: &str, body: &str| {
        let p = files.join(name);
        std::fs::write(&p, body).unwrap();
        p.to_str().unwrap().to_owned()
    };
    let run = |args: &[&str]| expect(&d, &fakes, &[], args, 0);
    let json = |args: &[&str]| -> Value {
        serde_json::from_str(&run(&[&["--json"][..], args].concat())).unwrap()
    };

    let desc = file("desc.md", "d");
    let v = json(&[
        "item",
        "create",
        "--type",
        "spec",
        "--title",
        "Notes",
        "--project",
        "proj",
        "--repo",
        "r1",
        "--description-file",
        &desc,
    ]);
    let s = v["item"].as_str().unwrap().to_owned();
    let lines: String = (1..=10).fold(String::new(), |s, n| s + &format!("l{n}\n"));
    let v1_path = file("design.md", &lines);
    let v = json(&["doc", "upload", &s, "design", &v1_path]);
    let v1 = v["itemView"]["docs"][1]["current"]
        .as_str()
        .unwrap()
        .to_owned();
    run(&["doc", "submit", &s, "design"]);

    // Add two notes, edit one, add and delete a third.
    let b3 = file("b3.md", "fix *three*");
    let b79 = file("b79.md", "fix block");
    run(&[
        "item",
        "note",
        &s,
        "design.md",
        "--lines",
        "3",
        "--body-file",
        &b3,
    ]);
    run(&[
        "item",
        "note",
        &s,
        "design.md",
        "--lines",
        "7-9",
        "--body-file",
        &b79,
    ]);
    let tmp = file("tmp.md", "temp");
    let v = json(&[
        "item",
        "note",
        &s,
        "design.md",
        "--lines",
        "1-1",
        "--body-file",
        &tmp,
    ]);
    let temp = v["itemView"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["body"] == "temp")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    run(&["item", "note", &s, "--delete", &temp]);
    let notes = json(&["item", "notes", &s, "design.md"]);
    let first = notes["notes"][0]["id"].as_str().unwrap().to_owned();
    let b3b = file("b3b.md", "fix *three* now");
    run(&["item", "note", &s, "--edit", &first, "--body-file", &b3b]);

    let text = run(&["item", "notes", &s, "design.md"]);
    let got: Vec<&str> = text.lines().collect();
    assert!(got[0].starts_with("design.md:3  #1  human  "), "{text}");
    assert!(got[0].ends_with("  draft"), "{text}");
    assert_eq!(got[1..3], ["> l3", "fix *three* now"], "{text}");
    assert!(got[3].starts_with("design.md:7-9  #2  "), "{text}");
    assert_eq!(got[4..8], ["> l7", "> l8", "> l9", "fix block"], "{text}");
    assert_eq!(got.len(), 8, "{text}");
    let html = run(&["item", "notes", &s, "design.md", "--html"]);
    assert!(html.contains("<em>three</em>"), "{html}");

    // A newer version of the same name wins; `--version` reads the older one.
    let v2_path = files.join("v2").join("design.md");
    std::fs::create_dir_all(v2_path.parent().unwrap()).unwrap();
    std::fs::write(&v2_path, "m1\nm2\n").unwrap();
    let v = json(&["doc", "upload", &s, "design", v2_path.to_str().unwrap()]);
    let v2 = v["itemView"]["docs"][1]["current"]
        .as_str()
        .unwrap()
        .to_owned();
    run(&["doc", "submit", &s, "design"]);
    let b2 = file("b2.md", "second version");
    run(&[
        "item",
        "note",
        &s,
        "design.md",
        "--lines",
        "2",
        "--body-file",
        &b2,
    ]);
    let text = run(&["item", "notes", &s, "design.md"]);
    assert!(text.starts_with("design.md:2  #"), "{text}");
    assert!(text.contains("> m2\nsecond version\n"), "{text}");
    assert!(!text.contains("design.md:3"), "{text}");
    let old = run(&["item", "notes", &s, "design.md", "--version", &v1]);
    assert!(old.starts_with("design.md:3  #1"), "{old}");
    assert!(old.contains("design.md:7-9"), "{old}");

    // R3-3: by attachment id with `--key`, as a reviewer writes them.
    let b1 = file("b1.md", "by id");
    let args = ["--lines", "1-1", "--body-file", &b1, "--key", "k1"];
    run(&[&["item", "note", &s, &v2][..], &args].concat());

    // Request Changes: submission, note count, gate change, read command.
    let text = run(&["item", "request-changes", &s, &v2, "--key", "k2"]);
    assert!(text.contains("submission rc_"), "{text}");
    assert!(text.contains("  notes 2"), "{text}");
    assert!(text.contains("gate design: changes-requested"), "{text}");
    assert!(
        text.contains(&format!("read: pernix item notes {s} design.md")),
        "{text}"
    );
    let sent = run(&["item", "notes", &s, "design.md"]);
    assert!(sent.lines().next().unwrap().ends_with("  sent"), "{sent}");

    // Not a markdown attachment, unknown name.
    let bin = file("x.bin", "bytes");
    run(&["item", "attach", &s, &bin]);
    let o = pernix(&d, &fakes, &["item", "notes", &s, "x.bin"], &[]);
    assert_eq!(o.status.code(), Some(2));
    let o = pernix(&d, &fakes, &["item", "notes", &s, "nope.md"], &[]);
    assert_eq!(o.status.code(), Some(16));
    assert!(String::from_utf8_lossy(&o.stderr).contains("nope.md"));
    // By id, the daemon's refusal is reported as such, never as internal (R3-3).
    let bin_id = json(&["item", "show", &s])["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "x.bin")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (at, code) in [(bin_id.as_str(), 10), ("at_0000000000", 16)] {
        let args = ["item", "note", &s, at, "--lines", "1", "--body-file", &b1];
        let o = pernix(&d, &fakes, &args, &[]);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(!err.contains("internal"), "{err}");
        assert_eq!(o.status.code(), Some(code), "{err}");
    }

    // Terminal item: the rule refuses (exit 10).
    run(&["item", "move", &s, "--to", "abandoned", "--reason", "gone"]);
    let o = pernix(
        &d,
        &fakes,
        &[
            "item",
            "note",
            &s,
            "design.md",
            "--lines",
            "1",
            "--body-file",
            &b2,
        ],
        &[],
    );
    assert_eq!(
        o.status.code(),
        Some(10),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.stdout.is_empty());
    assert!(String::from_utf8_lossy(&o.stderr).starts_with("rule: "));
}
