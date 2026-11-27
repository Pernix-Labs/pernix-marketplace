//! `pernix agents` (assignee-start R2.2, R12.6): one plain line per matrix agent, a source
//! header when the matrix is not fresh; `--json` decodes to `AgentMatrixView`.

mod common;

use common::{agents_until, expect, refuse_catalog, refused_reason, world, world_with};
use pernix_model::wire::AgentMatrixView;

#[test]
fn agents_plain_and_json() {
    let (d, fakes) = world("cli-agents", &[]);
    let v = agents_until(&d, &fakes, "orca");
    assert_eq!(v["source"], "orca", "{v}");
    assert_eq!(
        expect(&d, &fakes, &[], &["agents"], 0),
        "claude  models: opus-5.5 (low medium high) sonnet-5.5 (low medium high)  \
         recommended for orchestration: opus-5.5\n"
    );

    let out = expect(&d, &fakes, &[], &["--json", "agents"], 0);
    let v = roundtrip!(AgentMatrixView<'_>, out);
    let got: Vec<&str> = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(got, ["claude"], "matrix order");
    let a = &v["agents"][0];
    assert!(a.get("stages").is_none(), "{a}");
    let rec: Vec<bool> = a["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["recommended"].as_bool().unwrap())
        .collect();
    assert_eq!(rec, [true, false], "{a}");
    assert!(v["reason"].is_null() && v["readAt"].is_i64(), "{v}");
}

#[test]
fn agents_fallback_line() {
    let (d, fakes) = world_with("cli-agents-fallback", &[], refuse_catalog);
    let v = agents_until(&d, &fakes, "agents-only");
    assert_eq!(v["source"], "agents-only", "{v}");
    let out = expect(&d, &fakes, &[], &["agents"], 0);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    let header = lines[0];
    assert!(header.starts_with("source: agents-only (read "), "{out}");
    assert!(
        header.ends_with(&format!(" ago): {}", refused_reason("claude"))),
        "{out}"
    );
    assert_eq!(lines[1], "claude  agent only, no model/effort choice");
}
