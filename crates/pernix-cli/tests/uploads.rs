//! Uploads and downloads through the binary (R7.3, R8, K24): caps at and over the limit,
//! magic bytes, SVG, post images with origin, byte-equal download, doc/review/QA reports.

mod common;

use std::path::PathBuf;

use common::support::Daemon;
use common::support::world::handle;
use common::{claim_env, env_ref, expect, pernix, world};
use pernix_model::{FILE_MAX, IMAGE_MAX};
use serde_json::Value;

const A: &str = "a1";
const B: &str = "b2";
const C: &str = "c3";
const D: &str = "d4";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

fn sized(head: &[u8], len: u64) -> Vec<u8> {
    let mut v = head.to_vec();
    v.resize(usize::try_from(len).unwrap(), 0);
    v
}

struct T {
    d: Daemon,
    fakes: PathBuf,
    files: PathBuf,
}

impl T {
    fn new(tag: &str, terms: &[&str]) -> T {
        let (d, fakes) = world(tag, terms);
        let files = d.scratch.root.join("files");
        std::fs::create_dir_all(&files).unwrap();
        T { d, fakes, files }
    }

    fn file(&self, name: &str, body: &[u8]) -> String {
        let p = self.files.join(name);
        std::fs::write(&p, body).unwrap();
        p.to_str().unwrap().to_owned()
    }

    fn json(&self, who: Option<&str>, args: &[&str]) -> Value {
        let env = who.map(claim_env).unwrap_or_default();
        let out = expect(
            &self.d,
            &self.fakes,
            &env_ref(&env),
            &[&["--json"][..], args].concat(),
            0,
        );
        serde_json::from_str(&out).unwrap()
    }

    fn code(&self, args: &[&str]) -> (Option<i32>, String) {
        let o = pernix(&self.d, &self.fakes, args, &[]);
        assert!(o.stdout.is_empty(), "{args:?}");
        (
            o.status.code(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    }

    fn create(&self, ty: &str) -> String {
        let desc = self.file("desc.md", b"d");
        let mut a = vec![
            "item",
            "create",
            "--type",
            ty,
            "--title",
            "Up",
            "--project",
            "proj",
            "--repo",
            "r1",
            "--description-file",
            &desc,
        ];
        if ty == "task" {
            a.extend(["--qa", "yes"]);
        }
        let v = self.json(None, &a);
        v["item"].as_str().unwrap().to_owned()
    }

    /// Staged entries under the clone's git dir.
    fn staging(&self) -> usize {
        let dir = self
            .d
            .scratch
            .root
            .join("main")
            .join(".git")
            .join("pernix")
            .join("staging");
        std::fs::read_dir(dir).map_or(0, Iterator::count)
    }
}

fn attachment<'v>(item: &'v Value, name: &str) -> &'v Value {
    item["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|a| a["name"] == name)
        .unwrap_or_else(|| panic!("no {name} in {item}"))
}

#[test]
fn caps_magic_bytes_svg_and_post_images() {
    let t = T::new("cli-uploads", &[]);
    let x = t.create("task");

    // At the limit: staged. One byte over: too-large before any byte is sent, nothing staged.
    for (name, head, limit) in [
        ("big.png", PNG, IMAGE_MAX),
        ("big.bin", &b"data"[..], FILE_MAX),
    ] {
        let at = t.file(name, &sized(head, limit));
        let s = t.json(None, &["item", "upload", &x, &at]);
        assert_eq!(s["size"], limit, "{name}");
        let before = t.staging();
        let over = t.file(&format!("over-{name}"), &sized(head, limit + 1));
        let (code, err) = t.code(&["item", "upload", &x, &over]);
        assert_eq!(code, Some(17), "{name}: {err}");
        assert!(err.starts_with("too-large: "), "{err}");
        assert_eq!(t.staging(), before, "{name}: nothing staged");
    }

    // `--image` must sniff as an image; SVG is refused everywhere (usage, exit 2).
    let fake = t.file("fake.png", b"not an image");
    let svg = t.file("logo.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
    let before = t.staging();
    for args in [
        &[
            "thread",
            "open",
            &x,
            "--body",
            "b",
            "--image",
            &fake,
            "--no-reply",
        ][..],
        &[
            "thread",
            "open",
            &x,
            "--body",
            "b",
            "--image",
            &svg,
            "--no-reply",
        ],
        &["item", "upload", &x, &svg],
        &["item", "attach", &x, &svg],
    ] {
        let (code, err) = t.code(args);
        assert_eq!(code, Some(2), "{args:?}: {err}");
    }
    assert_eq!(t.staging(), before);

    // A post image joins the item's attachments with its post origin; download is byte-equal.
    let png = sized(PNG, 4096);
    let shot = t.file("shot.png", &png);
    let body = t.file("body.md", b"see *this*");
    let v = t.json(
        None,
        &[
            "thread",
            "open",
            &x,
            "--body-file",
            &body,
            "--image",
            &shot,
            "--no-reply",
        ],
    );
    let item = &v["itemView"];
    let thread = &item["threads"][0];
    assert_eq!(thread["posts"][0]["body"], "see *this*");
    let a = attachment(item, "shot.png");
    assert_eq!(a["origin"]["post"]["thread"], thread["id"]);
    assert_eq!(a["origin"]["post"]["post"], thread["posts"][0]["id"]);
    assert_eq!(thread["posts"][0]["images"][0], a["id"]);
    let out = t.files.join("dl.png");
    expect(
        &t.d,
        &t.fakes,
        &[],
        &[
            "item",
            "download",
            &x,
            "shot.png",
            "-o",
            out.to_str().unwrap(),
        ],
        0,
    );
    assert_eq!(std::fs::read(&out).unwrap(), png);
    let by_id = pernix(
        &t.d,
        &t.fakes,
        &["item", "download", &x, a["id"].as_str().unwrap()],
        &[],
    );
    assert_eq!(by_id.status.code(), Some(0));
    assert_eq!(by_id.stdout, png);

    // `item attach` prints the new attachment id.
    let note = t.file("note.txt", b"plain");
    let text = expect(&t.d, &t.fakes, &[], &["item", "attach", &x, &note], 0);
    let item: Value = serde_json::from_str(&expect(
        &t.d,
        &t.fakes,
        &[],
        &["--json", "item", "show", &x],
        0,
    ))
    .unwrap();
    let at = attachment(&item, "note.txt");
    assert!(text.contains(at["id"].as_str().unwrap()), "{text}");
    assert_eq!(
        at["media"],
        serde_json::json!({"other": "application/octet-stream"})
    );
    assert!(common::calls(&t.fakes).is_empty());
}

#[test]
fn doc_review_and_qa_reports_upload_first() {
    let t = T::new("cli-reports", &[A, B, C, D]);
    let s = t.create("spec");
    let req = t.file("requirements.md", b"r1\nr2\n");
    let v = t.json(None, &["doc", "upload", &s, "requirements", &req]);
    let a = attachment(&v["itemView"], "requirements.md");
    assert_eq!(a["kind"], serde_json::json!({"spec-doc": "requirements"}));
    assert_eq!(a["lines"], 2);
    assert_eq!(v["itemView"]["docs"][0]["current"], a["id"]);

    // Task through Code Review into QA, reports uploaded by each record command.
    let x = t.create("task");
    let tc = t.file("test-cases.md", common::TEST_CASES.as_bytes());
    t.json(None, &["doc", "upload", &x, "test-cases", &tc]);
    t.json(None, &["doc", "submit", &x, "test-cases"]);
    t.json(None, &["doc", "approve", &x, "test-cases"]);
    t.json(
        None,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    t.json(None, &["item", "move", &x, "--to", "planned"]);
    let ha = handle(A);
    t.json(
        None,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000a",
            "--task",
            "task_00000000000a",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    let head = "01".repeat(20);
    t.json(Some(A), &["item", "branch", &x, "feat/up"]);
    t.json(Some(A), &["item", "pushed", &x, &head]);
    t.json(Some(A), &["item", "move", &x, "--to", "code-review"]);
    let rep = t.file("review.md", b"looks good\n");
    let v = t.json(
        Some(B),
        &[
            "review",
            "record",
            &x,
            &rep,
            "--verdict",
            "pass",
            "--head",
            &head,
        ],
    );
    // The daemon names the report by round.
    let r = attachment(&v["itemView"], "review-1.md");
    assert_eq!(r["kind"], serde_json::json!({"review-report": 1}));
    assert_eq!(v["itemView"]["review"]["rounds"][0]["report"], r["id"]);
    t.json(Some(A), &["item", "move", &x, "--to", "qa"]);
    let run = t.file("run.md", b"ran\n");
    let v = t.json(
        Some(D),
        &[
            "qa", "run", &x, &run, "--head", &head, "--case", "TC1=pass", "--case", "TC2=pass",
        ],
    );
    let r = v["itemView"]["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["kind"] == "qa-run")
        .unwrap();
    assert_eq!(v["itemView"]["qa"]["runs"][0]["attachment"], r["id"]);
    assert_eq!(
        v["itemView"]["qa"]["runs"][0]["cases"][0]["outcome"],
        "pass"
    );
}

/// A single-mutation composite whose command is refused after its upload staged: the failure
/// names the staged hash and the key to rerun with (R5.2, DC9).
#[test]
fn refused_command_after_upload_names_the_staged_hash() {
    let t = T::new("cli-staged-report", &[]);
    let x = t.create("task");
    let report = t.file("r.md", b"report\n");
    let o = pernix(
        &t.d,
        &t.fakes,
        &[
            "--key",
            "rev",
            "review",
            "record",
            &x,
            &report,
            "--verdict",
            "pass",
            "--head",
            "0123456789abcdef0123456789abcdef01234567",
        ],
        &[],
    );
    let err = String::from_utf8_lossy(&o.stderr);
    assert_ne!(o.status.code(), Some(0), "{err}");
    assert!(o.stdout.is_empty());
    assert!(
        err.lines()
            .any(|l| l.starts_with("done before the failure: staged sha256:")
                && l.ends_with("; rerun with --key rev")),
        "{err}"
    );
}
