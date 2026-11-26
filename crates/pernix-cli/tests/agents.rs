//! `pernix agents` (assignee-start R2.2): one plain line per matrix agent; `--json` decodes to
//! `AgentMatrixView`.

mod common;

use std::fmt::Write as _;

use common::{expect, world};
use pernix_engine::rules::matrix::Matrix;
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
    let matrix = Matrix::placeholder();
    let mut want = String::new();
    for a in matrix.agents() {
        let models: Vec<&str> = a.models.iter().map(|m| m.id.as_str()).collect();
        let rec: Vec<&str> = a
            .models
            .iter()
            .filter(|m| m.recommended)
            .map(|m| m.id.as_str())
            .collect();
        // Wire until task 10.3: agent efforts = union of its models' efforts.
        let mut efforts = Vec::new();
        for e in a.models.iter().flat_map(|m| m.efforts.iter()) {
            if !efforts.contains(e) {
                efforts.push(*e);
            }
        }
        let _ = write!(
            want,
            "{}  models: {}  efforts: {}",
            a.name,
            models.join(" "),
            names(&efforts)
        );
        if !rec.is_empty() {
            let _ = write!(want, "  recommended for orchestration: {}", rec.join(" "));
        }
        want.push('\n');
    }
    assert!(
        want.contains("recommended for orchestration: opus-5.5"),
        "{want}"
    );
    assert_eq!(expect(&d, &fakes, &[], &["agents"], 0), want);

    let out = expect(&d, &fakes, &[], &["--json", "agents"], 0);
    let v = roundtrip!(AgentMatrixView<'_>, out);
    let got: Vec<&str> = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    let want: Vec<&str> = matrix.agents().iter().map(|a| a.name.as_str()).collect();
    assert_eq!(got, want, "matrix order");
    for (a, e) in v["agents"].as_array().unwrap().iter().zip(matrix.agents()) {
        assert!(a.get("stages").is_none(), "{a}");
        let rec: Vec<bool> = a["models"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["recommended"].as_bool().unwrap())
            .collect();
        let want: Vec<bool> = e.models.iter().map(|m| m.recommended).collect();
        assert_eq!(rec, want, "{a}");
    }
}
