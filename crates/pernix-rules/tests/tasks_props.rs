//! Parser property (spec-engine R1.6): never panics, and every task line, field and body
//! line it read survives a re-render and re-parse.

use pernix_model::FILE_MAX;
use pernix_rules::render::task_block;
use pernix_rules::tasks::{Task, parse, parse_bytes, validate};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: 256,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5441_534b),
        ..ProptestConfig::default()
    }
}

/// Lines biased toward the grammar: task lines, fields, body, headings, prose, blanks.
fn line() -> impl Strategy<Value = String> {
    let text = "[ -~\t\u{a0}\u{3000}é]{0,40}";
    prop_oneof![
        ("[ xX\\-]", "[0-9.a]{0,6}", text).prop_map(|(m, c, t)| format!("- [{m}] {c} {t}")),
        (
            "[ \t]{1,4}",
            prop::sample::select(vec![
                "Deps",
                "Files",
                "Agent",
                "Verify",
                "Isolation",
                "Other"
            ]),
            text
        )
            .prop_map(|(i, f, v)| format!("{i}- {f}:{v}")),
        ("[ \t]{1,4}", text).prop_map(|(i, t)| format!("{i}{t}")),
        Just("## Heading".to_string()),
        Just("---".to_string()),
        Just(String::new()),
        text.prop_map(|t| t),
    ]
}

fn doc() -> impl Strategy<Value = String> {
    (
        prop::collection::vec(line(), 0..400),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(lines, crlf, bom)| {
            let mut s = String::from(if bom { "\u{feff}" } else { "" });
            s.push_str(&lines.join(if crlf { "\r\n" } else { "\n" }));
            s.truncate(s.floor_char_boundary(64 * 1024));
            s
        })
}

/// What a task carries apart from its position and tick.
fn shape<'a>(t: &Task<'a>) -> Task<'a> {
    Task {
        line: 0,
        ticked: false,
        ..t.clone()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn parse_never_panics_and_round_trips(src in doc(), raw in prop::collection::vec(any::<u8>(), 0..2048)) {
        let _ = parse_bytes(&raw).map(|p| validate(&p, None));
        let p = parse(&src);
        let _ = validate(&p, None);
        let mut out = String::new();
        for t in &p.tasks {
            task_block(t, &mut out);
        }
        let again = parse(&out);
        prop_assert!(again.issues.is_empty(), "{:?}", again.issues);
        let a: Vec<Task<'_>> = p.tasks.iter().map(shape).collect();
        let b: Vec<Task<'_>> = again.tasks.iter().map(shape).collect();
        prop_assert_eq!(a, b);
    }
}

#[test]
fn parse_at_attachment_cap() {
    let block = "- [x] 12.3 A task title with some words\n  - Deps: 1, 2.1\n  - Files: src/a.rs\n  - body line of the task\n";
    let cap = usize::try_from(FILE_MAX).unwrap();
    let src = block.repeat(cap / block.len());
    assert!(src.len() <= cap && src.len() + block.len() > cap);
    let p = parse(&src);
    assert_eq!(p.tasks.len(), cap / block.len());
    let check = validate(&p, None);
    assert!(check.errors() > 0, "duplicates and unknown deps are listed");
}
