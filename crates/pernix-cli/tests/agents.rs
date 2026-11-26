//! `pernix agents` (assignee-start R2.2): one plain line per matrix agent; `--json` decodes to
//! `AgentMatrixView`.

mod common;

use std::fmt::Write as _;

use common::{expect, world};
use pernix_engine::rules::matrix::MATRIX;
use pernix_model::wire::AgentMatrixView;

/// Kebab names of unit enum values, space-joined; `none` when empty.
fn names<T: serde::Serialize>(v: &[T]) -> String {
    let n: Vec<String> = v
        .iter()
        .map(|x| {
            serde_json::to_value(x)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    if n.is_empty() {
        "none".into()
    } else {
        n.join(" ")
    }
}

#[test]
fn agents_plain_and_json() {
    let (d, fakes) = world("cli-agents", &[]);
    let mut want = String::new();
    for a in MATRIX {
        let models: Vec<&str> = a.models.iter().map(|m| m.name).collect();
        let _ = writeln!(
            want,
            "{}  models: {}  efforts: {}  stages: {}",
            a.name,
            models.join(" "),
            names(a.efforts),
            names(a.stages)
        );
    }
    assert_eq!(expect(&d, &fakes, &[], &["agents"], 0), want);

    let out = expect(&d, &fakes, &[], &["--json", "agents"], 0);
    let v = roundtrip!(AgentMatrixView<'_>, out);
    let got: Vec<&str> = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    let want: Vec<&str> = MATRIX.iter().map(|a| a.name).collect();
    assert_eq!(got, want, "matrix order");
}
