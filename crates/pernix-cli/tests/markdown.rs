//! Rendered markdown is the daemon's, byte for byte (R10.2, R10.3): `pernix render`,
//! `pernix item render` and `item show --html` against what the UI listener serves.

mod common;

use common::support::Daemon;
use common::support::world::{human, ok, one_repo, seed_session};
use common::{expect, pernix};
use serde_json::{Value, json};

/// The P5 sanitizer corpus (`crates/pernix-api/src/markdown.rs` `sanitizer_corpus`), same inputs.
const CORPUS: [&str; 25] = [
    "<script>alert(1)</script>",
    "x <script>alert(1)</script> y",
    "<img src=x onerror=alert(1)>",
    "inline <img src=x onerror=alert(1)> html",
    "[a](javascript:alert(1))",
    "[a](JaVaScRiPt:alert(1))",
    "[a](<java\tscript:alert(1)>)",
    "[a](javascript&#58;alert(1))",
    "[a](javascript&colon;alert(1))",
    "[a](data:text/html,<script>alert(1)</script>)",
    "[a](vbscript:msgbox(1))",
    "![i](javascript:alert(1))",
    "![i](data:image/png;base64,AAAA)",
    "![i](vbscript:x)",
    "<javascript:alert(1)>",
    "[r]\n\n[r]: javascript:alert(1)",
    "| a | b |\n|---|---|\n| <script>x</script> | <img src=x onerror=alert(1)> |",
    "| a |\n|---|\n| [x](javascript:alert(1)) |",
    "t[^1]\n\n[^1]: <script>alert(1)</script> <b onclick=x>b</b>",
    "t[^1]\n\n[^1]: [x](data:text/html,x)",
    "<div onmouseover=\"x\">\n\n*md*\n\n</div>",
    "<!-- comment --><iframe src=javascript:x></iframe>",
    "`<script>` and ```\n<script>\n```",
    "[![i](javascript:x)](javascript:y)",
    "&lt;script&gt;",
];

/// Line-span fixture (P5 `line_spans`), plus an item image reference.
const SPANS: &str = "# H\n\n- a\n- b\n\n| x |\n|---|\n| 1 |\n\n```\ncode\n```\n\n---\n\npara\nmore\n\nr[^1]\n\n[^1]: note\n";

#[test]
fn cli_html_equals_ui_html() {
    let mut d = Daemon::new("cli-md");
    d.procs = Some(common::support::outside_peer());
    one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).unwrap();
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let ui = human(&d, &session);
    let run = |args: &[&str]| expect(&d, &fakes, &[], args, 0);

    let desc = files.join("desc.md");
    std::fs::write(&desc, SPANS).unwrap();
    let v: Value = serde_json::from_str(&run(&[
        "--json",
        "item",
        "create",
        "--type",
        "one-off",
        "--title",
        "Md",
        "--project",
        "proj",
        "--repo",
        "r1",
        "--description-file",
        desc.to_str().unwrap(),
    ]))
    .unwrap();
    let id = v["item"].as_str().unwrap().to_owned();

    let image = format!("{SPANS}\n![p](at_00000000aa)\n");
    let inputs: Vec<&str> = CORPUS
        .iter()
        .copied()
        .chain([SPANS, image.as_str()])
        .collect();
    for (i, src) in inputs.iter().enumerate() {
        let f = files.join(format!("c{i}.md"));
        std::fs::write(&f, src).unwrap();
        let fp = f.to_str().unwrap();

        // `pernix render` (with and without `--item`) == `POST /api/render` on the UI listener.
        for item in [None, Some(id.as_str())] {
            let mut args = vec!["render", fp];
            if let Some(x) = item {
                args.extend(["--item", x]);
            }
            let cli = pernix(&d, &fakes, &args, &[]);
            assert_eq!(cli.status.code(), Some(0), "{src:?}");
            let r =
                rt.block_on(ui.post_json("/api/render", &json!({"markdown": src, "item": item})));
            let want = ok(&r)["html"].as_str().unwrap().to_owned();
            assert_eq!(cli.stdout, want.as_bytes(), "render {src:?}");
            let j: Value = serde_json::from_slice(
                &pernix(&d, &fakes, &[&["--json"][..], &args].concat(), &[]).stdout,
            )
            .unwrap();
            assert_eq!(j["html"], want.as_str());
            assert!(!want.contains("data-sl"), "no marks without lines: {want}");
        }

        // `pernix item render` == `.../rendered` on the UI listener.
        let v: Value = serde_json::from_str(&run(&["--json", "item", "attach", &id, fp])).unwrap();
        let at = v["itemView"]["attachments"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|a| a["name"] == format!("c{i}.md"))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let cli = pernix(
            &d,
            &fakes,
            &["item", "render", &id, &format!("c{i}.md")],
            &[],
        );
        assert_eq!(cli.status.code(), Some(0));
        let r = rt.block_on(ui.get(&format!("/api/items/{id}/attachments/{at}/rendered")));
        let want = ok(&r)["html"].as_str().unwrap().to_owned();
        assert_eq!(cli.stdout, want.as_bytes(), "item render {src:?}");
        // R6.5: per-line marks reach the CLI (`SPANS` has list items, rows and code lines).
        if src.starts_with(SPANS) {
            for mark in [
                "<li data-sl=\"3-3\">",
                "<tr data-sl=\"8-8\">",
                "<span data-sl=\"11-11\">",
            ] {
                assert!(want.contains(mark), "{mark} missing in {want}");
            }
        }
    }

    // `item show --html` prints `description_html` unchanged; default prints the source.
    let r = rt.block_on(ui.get(&format!("/api/items/{id}")));
    let want = ok(&r)["descriptionHtml"].as_str().unwrap().to_owned();
    assert!(want.contains("<h1>"), "{want}");
    let html = run(&["item", "show", &id, "--html"]);
    assert!(html.contains(&format!("\nDescription\n{want}")), "{html}");
    let src = run(&["item", "show", &id]);
    assert!(src.contains(&format!("\nDescription\n{SPANS}")), "{src}");
    assert!(!src.contains("<h1>"));
    d.stop();
}
