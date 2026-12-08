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
        summary(&item, &[], &op, &mut out);
        assert_eq!(out, want, "{op:?}");
    }
}

/// R7-6: qa, thread and assignment events name what changed, not only their kind.
#[test]
fn qa_thread_assign_summaries() {
    use pernix_model::{
        ActorRef, Assignee, EndReason, Millis, Post, PostId, Thread, ThreadId, ThreadState,
    };
    let mut item = fixture(ItemType::Task, Status::Qa);
    item.title = "T".into();
    item.threads.push(Thread {
        id: ThreadId::from_raw([7; 5]),
        opened_by: ActorRef::Human,
        at: Millis(1),
        state: ThreadState::Open,
        posts: vec![Post {
            id: PostId::from_raw([8; 5]),
            author: ActorRef::Human,
            at: Millis(1),
            body: "question".into(),
            needs_reply: true,
            images: Box::new([]),
            cites: Box::new([]),
        }],
        title: Some("which head?".into()),
    });
    let th = item.threads[0].id;
    let handle = item.actors[0].handle.to_string();
    let att = item.qa.cases.unwrap();
    let cases = [
        (
            Op::QaCases {
                attachment: att,
                paths: Box::new(["a.md".into(), "b.md".into()]),
            },
            "T: qa cases recorded (2)".to_owned(),
        ),
        (Op::QaCaseReview(Verdict::Pass), "T: qa cases pass".into()),
        (
            Op::QaCaseReview(Verdict::ChangesRequested),
            "T: qa cases changes requested".into(),
        ),
        (Op::QaRun { index: 0 }, "T: qa run 1".into()),
        (
            Op::Waiver {
                run: 0,
                case: 0,
                previous: None,
            },
            format!("T: qa run 1 waived {}", item.qa.runs[0].cases[0].case),
        ),
        (
            Op::ThreadOpened {
                thread: th,
                post: item.threads[0].posts[0].id,
            },
            "T: thread opened: which head?".into(),
        ),
        (
            Op::ThreadResolved {
                thread: th,
                note: None,
            },
            "T: thread resolved".into(),
        ),
        (Op::ThreadReopened(th), "T: thread reopened".into()),
        (
            Op::Assignee {
                from: Assignee::None,
                to: Assignee::Agent(0),
            },
            format!("T: assignee {handle}"),
        ),
        (
            Op::Assignee {
                from: Assignee::Agent(0),
                to: Assignee::None,
            },
            "T: assignee cleared".into(),
        ),
        (
            Op::AssignmentStarted { index: 0 },
            format!("T: assignment started by {handle}"),
        ),
        (
            Op::AssignmentEnded {
                index: 0,
                reason: EndReason::Done,
            },
            "T: assignment ended: done".into(),
        ),
        (
            Op::Paused {
                index: 0,
                sha: None,
                note: None,
            },
            "T: assignment paused".into(),
        ),
        (Op::Resumed { index: 0 }, "T: assignment resumed".into()),
    ];
    let mut out = String::new();
    for (op, want) in cases {
        summary(&item, &[], &op, &mut out);
        assert_eq!(out, want, "{op:?}");
    }
}

/// Review F4: a run summary names the run only: the op records no counts, and the
/// current item's outcomes change after the run (a waiver), so they would misstate it.
#[test]
fn qa_run_summary_ignores_current_outcomes() {
    let mut item = fixture(ItemType::Task, Status::Qa);
    item.title = "T".into();
    let mut out = String::new();
    summary(&item, &[], &Op::QaRun { index: 0 }, &mut out);
    assert_eq!(out, "T: qa run 1");
    item.qa.runs[0].cases[0].outcome = pernix_model::CaseOutcome::Blocked;
    summary(&item, &[], &Op::QaRun { index: 0 }, &mut out);
    assert_eq!(out, "T: qa run 1");
}

fn ev(op: Op) -> pernix_model::Event {
    pernix_model::Event {
        seq: 0,
        at: pernix_model::Millis(0),
        actor: pernix_model::ActorRef::System,
        channel: pernix_model::Channel::System,
        key: rules::key("k1"),
        fingerprint: 0,
        op,
    }
}

/// R8-2: the verdict reset and the event that raises waiting-foreman/pr-verdict say so,
/// so the foreman learns it from the watch line; R8-3: not while the PR conflicts.
#[test]
fn verdict_reset_and_ask_lines() {
    let mut item = fixture(ItemType::Task, Status::Pr);
    item.title = "T".into();
    let sha = GitSha::parse(&"4b81a449".repeat(5)).unwrap();
    let green = Op::PrCi {
        head: sha,
        ci: Ci::Green,
        checks: None,
        run_url: None,
    };
    let to_pr = Op::Status {
        from: Status::Qa,
        to: Status::Pr,
        reason: None,
        quote: None,
    };
    let opened = Op::PrOpened {
        number: 15,
        head: sha,
    };
    let h = |ops: &[&Op]| ops.iter().map(|o| ev((*o).clone())).collect::<Vec<_>>();
    let ask = "; waiting for foreman verdict";
    let cases = [
        (
            h(&[&to_pr, &opened]),
            green.clone(),
            format!("T: ci Green at 4b81a44{ask}"),
        ),
        (
            h(&[&to_pr, &opened, &green]),
            green.clone(),
            "T: ci Green at 4b81a44".into(),
        ),
        (
            h(&[&to_pr, &opened, &Op::PrConflict(true)]),
            green.clone(),
            "T: ci Green at 4b81a44".into(),
        ),
        (
            h(&[&to_pr, &opened, &green, &Op::PrConflict(true)]),
            Op::PrConflict(false),
            format!("T: pr conflict cleared{ask}"),
        ),
        (
            h(&[&to_pr, &opened, &green, &Op::PrVerdict(PrVerdict::Changes)]),
            Op::PrConflict(false),
            "T: pr conflict cleared".into(),
        ),
        (
            h(&[&opened, &green]),
            to_pr.clone(),
            format!("T: Qa -> Pr{ask}"),
        ),
        (
            h(&[&to_pr, &opened]),
            Op::PrVerdict(PrVerdict::Pending),
            "T: pr verdict reset to pending".into(),
        ),
    ];
    let mut out = String::new();
    for (before, op, want) in cases {
        summary(&item, &before, &op, &mut out);
        assert_eq!(
            out,
            want,
            "{op:?} after {:?}",
            before.iter().map(|e| &e.op).collect::<Vec<_>>()
        );
    }
}
