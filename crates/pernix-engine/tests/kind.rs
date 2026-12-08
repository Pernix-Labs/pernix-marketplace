//! Event summaries name what changed (R6-1).

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use pernix_engine::kind::summary;
use pernix_model::{Ci, GitSha, ItemType, Op, PrVerdict, Status, Verdict};
use rules::fixture;

/// R6-1: field, PR and review events name what changed, not only their kind.
#[test]
fn field_pr_review_summaries() {
    let mut item = fixture(ItemType::Task, Status::Pr);
    item.title = "T".into();
    let sha = GitSha::parse(&"4b81a449".repeat(5)).unwrap();
    let cases = [
        (Op::Push(sha), "T: pushed 4b81a44"),
        (
            Op::Branch {
                from: None,
                to: "feat/x".into(),
            },
            "T: branch feat/x",
        ),
        (
            Op::QaDeclared {
                from: None,
                to: true,
            },
            "T: qa yes",
        ),
        (
            Op::QaDeclared {
                from: Some(true),
                to: false,
            },
            "T: qa no",
        ),
        (
            Op::PrOpened {
                number: 15,
                head: sha,
            },
            "T: pr #15 opened",
        ),
        (
            Op::PrCi {
                head: sha,
                ci: Ci::Green,
                checks: None,
                run_url: None,
            },
            "T: ci Green at 4b81a44",
        ),
        (Op::PrConflict(true), "T: pr conflict"),
        (Op::PrConflict(false), "T: pr conflict cleared"),
        (Op::PrVerdict(PrVerdict::Approved), "T: pr verdict Approved"),
        (Op::MergeGranted, "T: merge granted"),
        (Op::MergeRevoked, "T: merge revoked"),
        (Op::Cleanup, "T: cleanup"),
        (Op::ReviewOpened { round: 2 }, "T: review round 2 opened"),
        (
            Op::ReviewReport {
                round: 2,
                verdict: Verdict::Pass,
            },
            "T: review round 2 pass",
        ),
        (
            Op::ReviewReport {
                round: 3,
                verdict: Verdict::ChangesRequested,
            },
            "T: review round 3 changes requested",
        ),
    ];
    let mut out = String::new();
    for (op, want) in cases {
        summary(&item, &op, &mut out);
        assert_eq!(out, want, "{op:?}");
    }
}
