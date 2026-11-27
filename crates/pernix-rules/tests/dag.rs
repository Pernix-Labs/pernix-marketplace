//! DAG core (spec-engine C4): decide table, coord machine with cap and grants, DQ4 / DD2,
//! override rules (R5.5, R8, R11, RG7).

mod support;

use pernix_model::*;
use pernix_rules::dag::{
    Decision, Orphan, RoundStep, VerdictStep, decide, decide_orphan, round_step, verdict_step,
};
use pernix_rules::{Applied, apply};
use support::*;

struct Run {
    item: Item,
    board: VecBoard,
    n: u32,
}

impl Run {
    /// Spec item In Progress, coord 1 standard verify, coord 2 `Verify: none`.
    fn new() -> Self {
        let mut item = fixture(ItemType::Spec, Status::InProgress);
        let mut d = dag(&[("1", false), ("2", false)]);
        d.coords[1].verify = VerifyMode::None;
        item.dag = Some(Box::new(d));
        Self {
            item,
            board: VecBoard::default(),
            n: 0,
        }
    }

    fn send(&mut self, actor: &Actor, c: DagCommand) -> Result<Applied, RuleError> {
        self.n += 1;
        let k = format!("d{}", self.n);
        apply(
            &mut self.item,
            cmd(&k, CommandKind::Dag(Box::new(c))),
            actor,
            &ctx(&self.board),
        )
    }

    fn ok(&mut self, c: DagCommand) -> u16 {
        self.send(&as_(), c).unwrap().count
    }

    /// Asserts a refusal and that the item did not change.
    fn refused(&mut self, actor: &Actor, c: DagCommand) -> RuleError {
        let before = self.item.clone();
        let e = self.send(actor, c).unwrap_err();
        assert_eq!(self.item, before);
        e
    }

    fn coord(&self, c: &str) -> &DagCoord {
        let d = self.item.dag.as_deref().unwrap();
        d.coords.iter().find(|x| x.coord.as_str() == c).unwrap()
    }

    fn last_changes(&self, n: usize) -> Vec<DagChange> {
        let h = self.item.history.as_slice();
        h[h.len() - n..]
            .iter()
            .map(|e| match &e.op {
                Op::Dag(c) => (**c).clone(),
                o => panic!("{o:?}"),
            })
            .collect()
    }
}

fn round(c: &str, s: u8, t: Option<u8>) -> DagCommand {
    DagCommand::Round {
        coord: coord(c),
        sha: sha(s),
        verify_task: t.map(task),
    }
}

fn reject(c: &str, t: Option<u8>) -> DagCommand {
    DagCommand::Verdict {
        coord: coord(c),
        verdict: DagVerdict::Reject,
        requests: Some("1. fix it".into()),
        rework_task: t.map(task),
    }
}

fn approve(c: &str) -> DagCommand {
    DagCommand::Verdict {
        coord: coord(c),
        verdict: DagVerdict::Approve,
        requests: None,
        rework_task: None,
    }
}

fn over(c: &str, reason: &str) -> DagCommand {
    DagCommand::Override {
        coord: coord(c),
        reason: reason.into(),
    }
}

fn dag_err(e: RuleError) -> DagRefusal {
    match e {
        RuleError::Dag(r) => *r,
        e => panic!("{e:?}"),
    }
}

#[test]
fn decide_table() {
    let prev = dag_coord("1", false); // spec_hash 1
    let mut removed = prev.clone();
    removed.removed = true;
    use Decision as D;
    let cases: [(Option<&DagCoord>, u64, Option<&str>, D); 11] = [
        (None, 1, None, D::Create),
        (None, 1, Some("completed"), D::Create),
        (Some(&removed), 1, Some("completed"), D::Reintroduce),
        (Some(&prev), 1, Some("dispatched"), D::Unchanged),
        (Some(&prev), 2, Some("completed"), D::WarnCompleted),
        (Some(&prev), 2, Some("dispatched"), D::WarnDispatched),
        (Some(&prev), 2, Some("pending"), D::Replace),
        (Some(&prev), 2, Some("ready"), D::Replace),
        (Some(&prev), 2, Some("blocked"), D::Replace),
        (Some(&prev), 2, Some("running?"), D::WarnUnknown),
        (Some(&prev), 2, None, D::WarnUnknown),
    ];
    for (p, h, s, want) in cases {
        assert_eq!(decide(p, h, s), want, "{h} {s:?}");
    }
    use Orphan as O;
    for (s, want) in [
        (Some("completed"), O::KeptCompleted),
        (Some("dispatched"), O::WarnDispatched),
        (Some("pending"), O::Block),
        (Some("ready"), O::Block),
        (Some("blocked"), O::Block),
        (Some("Completed"), O::WarnUnknown),
        (None, O::WarnUnknown),
    ] {
        assert_eq!(decide_orphan(s), want, "{s:?}");
    }
}

#[test]
fn coord_machine_cap_and_grants() {
    let mut r = Run::new();
    let c1 = coord("1");
    // Verify none: impl-done approves with no task; a task there means the plan moved.
    assert_eq!(
        round_step(&r.item, coord("2"), &sha(1)).unwrap(),
        RoundStep::Approve
    );
    assert_eq!(
        dag_err(r.refused(&as_(), round("2", 1, Some(9)))),
        DagRefusal::PlanChanged
    );
    assert_eq!(r.ok(round("2", 1, None)), 1);
    assert!(r.coord("2").approved);
    assert_eq!(
        dag_err(r.refused(&as_(), approve("2"))),
        DagRefusal::VerifyNone { coord: coord("2") }
    );

    // Standard: verify before impl-done has no round.
    assert_eq!(
        dag_err(r.refused(&as_(), approve("1"))),
        DagRefusal::NoRound { coord: c1 }
    );
    assert_eq!(
        round_step(&r.item, c1, &sha(1)).unwrap(),
        RoundStep::Mint { round: 1 }
    );
    assert_eq!(
        dag_err(r.refused(&as_(), round("1", 1, None))),
        DagRefusal::PlanChanged
    );
    assert_eq!(r.ok(round("1", 1, Some(1))), 1);
    assert_eq!(
        round_step(&r.item, c1, &sha(1)).unwrap(),
        RoundStep::Replay {
            verify_task: Some(task(1))
        }
    );
    // Rejects 1 and 2 mint rework (Verdict + Rework, one commit).
    for (n, s, t) in [(1u8, 2u8, 10u8), (2, 3, 11)] {
        assert_eq!(
            verdict_step(&r.item, c1, DagVerdict::Reject, Some("x")).unwrap(),
            VerdictStep::Mint { n }
        );
        assert_eq!(r.ok(reject("1", Some(t))), 2);
        let changes = r.last_changes(2);
        assert!(matches!(
            changes[0],
            DagChange::Verdict {
                verdict: DagVerdict::Reject,
                ..
            }
        ));
        assert_eq!(
            changes[1],
            DagChange::Rework {
                coord: c1,
                n,
                task: task(t)
            }
        );
        assert_eq!(
            (r.coord("1").rework, r.coord("1").rework_task),
            (n, Some(task(t)))
        );
        assert_eq!(r.ok(round("1", s, Some(s))), 1);
    }
    // Reject without requests is refused.
    let mut empty = reject("1", Some(12));
    if let DagCommand::Verdict { requests, .. } = &mut empty {
        *requests = Some("  \n".into());
    }
    assert_eq!(
        dag_err(r.refused(&as_(), empty)),
        DagRefusal::RequestsMissing
    );
    // Third reject: escalate, no task.
    assert_eq!(
        verdict_step(&r.item, c1, DagVerdict::Reject, Some("x")).unwrap(),
        VerdictStep::Escalate { rejects: 3 }
    );
    assert_eq!(
        dag_err(r.refused(&as_(), reject("1", Some(12)))),
        DagRefusal::PlanChanged
    );
    assert_eq!(r.ok(reject("1", None)), 2);
    assert_eq!(
        r.last_changes(1),
        [DagChange::Escalated {
            coord: c1,
            rejects: 3
        }]
    );
    assert_eq!(r.coord("1").escalated, Some(NOW));
    assert_eq!(pernix_rules::dag::escalated_since(&r.item), Some(NOW));
    // Escalated: every event refused.
    for c in [round("1", 4, Some(4)), reject("1", Some(13)), approve("1")] {
        assert_eq!(
            dag_err(r.refused(&as_(), c)),
            DagRefusal::CoordEscalated { coord: c1 }
        );
    }
    // Override: one grant; the resent reject of the escalating round mints rework 3 only.
    assert_eq!(r.send(&fm(), over("1", "one more try")).unwrap().count, 1);
    assert_eq!((r.coord("1").escalated, r.coord("1").grants), (None, 1));
    assert_eq!(
        verdict_step(&r.item, c1, DagVerdict::Reject, Some("x")).unwrap(),
        VerdictStep::Mint { n: 3 }
    );
    assert_eq!(r.ok(reject("1", Some(14))), 1);
    assert_eq!(
        r.last_changes(1),
        [DagChange::Rework {
            coord: c1,
            n: 3,
            task: task(14)
        }]
    );
    // Grant used: the next reject at the new cap (3) escalates again.
    assert_eq!(r.ok(round("1", 5, Some(5))), 1);
    assert_eq!(
        verdict_step(&r.item, c1, DagVerdict::Reject, Some("x")).unwrap(),
        VerdictStep::Escalate { rejects: 4 }
    );
    // Approve ends it; an approved coord takes a new sha (old parity), stays approved.
    assert_eq!(r.ok(approve("1")), 1);
    assert!(r.coord("1").approved);
    assert_eq!(r.ok(round("1", 6, Some(6))), 1);
    assert!(r.coord("1").approved);
    assert_eq!(r.coord("1").rounds.len(), 5);
}

#[test]
fn repeat_reject_without_grant_changes_nothing() {
    let mut r = Run::new();
    let c1 = coord("1");
    r.ok(round("1", 1, Some(1)));
    r.ok(reject("1", Some(10)));
    // A repeat on the judged latest round: Replay, nothing changes, no second task.
    assert_eq!(
        verdict_step(&r.item, c1, DagVerdict::Reject, Some("x")).unwrap(),
        VerdictStep::Replay {
            verdict: DagVerdict::Reject
        }
    );
    let before = r.item.clone();
    assert_eq!(r.ok(reject("1", None)), 0);
    assert_eq!(r.ok(reject("1", Some(10))), 0);
    assert_eq!(r.ok(approve("1")), 0);
    assert_eq!(r.item, before);
    // A repeat that minted another task is refused, so the CLI reports it unrecorded.
    assert_eq!(
        dag_err(r.refused(&as_(), reject("1", Some(11)))),
        DagRefusal::PlanChanged
    );
    // Impl-done replay of a sha with a round: nothing changes.
    assert_eq!(r.ok(round("1", 1, Some(1))), 0);
    assert_eq!(r.ok(round("1", 1, None)), 0);
    assert_eq!(r.item, before);
    // Escalated with no grant: the resent reject is refused, nothing changes.
    r.ok(round("1", 2, Some(2)));
    r.ok(reject("1", Some(12)));
    r.ok(round("1", 3, Some(3)));
    r.ok(reject("1", None));
    assert!(r.coord("1").escalated.is_some());
    assert_eq!(
        dag_err(r.refused(&as_(), reject("1", Some(13)))),
        DagRefusal::CoordEscalated { coord: c1 }
    );
    assert_eq!(r.coord("1").rework, 2);
}

#[test]
fn override_needs_fm_or_h_and_reason() {
    let mut r = Run::new();
    r.ok(round("1", 1, Some(1)));
    r.ok(reject("1", Some(10)));
    // Not escalated yet.
    assert_eq!(
        dag_err(r.refused(&fm(), over("1", "why"))),
        DagRefusal::NotEscalated { coord: coord("1") }
    );
    r.ok(round("1", 2, Some(2)));
    r.ok(reject("1", Some(11)));
    r.ok(round("1", 3, Some(3)));
    r.ok(reject("1", None));
    assert_eq!(
        r.refused(&as_(), over("1", "why")),
        RuleError::ActorNotAllowed {
            role: Role::AS,
            action: Action::SpecDagOverride
        }
    );
    assert!(matches!(
        r.refused(&fm(), over("1", " ")),
        RuleError::Text(_)
    ));
    assert_eq!(r.send(&H, over("1", "human says go")).unwrap().count, 1);
    assert_eq!(
        r.last_changes(1),
        [DagChange::Override {
            coord: coord("1"),
            reason: "human says go".into()
        }]
    );
    // Same key twice replays the first result (R11.2).
    let k = cmd("same", CommandKind::Dag(Box::new(over("1", "again"))));
    let mut esc = r.item.clone();
    esc.dag.as_deref_mut().unwrap().coords[0].escalated = Some(NOW);
    let first = apply(&mut esc, k.clone(), &fm(), &ctx(&r.board)).unwrap();
    let second = apply(&mut esc, k, &fm(), &ctx(&r.board)).unwrap();
    assert!(!first.replayed && second.replayed);
    assert_eq!(esc.dag.as_deref().unwrap().coords[0].grants, 2);

    // SpecDag: AS or FM, Spec only, In Progress, materialized, known, not removed.
    assert_eq!(
        r.refused(&ag(), round("1", 9, Some(9))),
        RuleError::ActorNotAllowed {
            role: Role::AG,
            action: Action::SpecDag
        }
    );
    r.send(&fm(), round("1", 9, Some(9))).unwrap();
    assert_eq!(
        dag_err(r.refused(&as_(), round("7", 1, Some(1)))),
        DagRefusal::UnknownCoord { coord: coord("7") }
    );
    r.item.dag.as_deref_mut().unwrap().coords[1].removed = true;
    assert_eq!(
        dag_err(r.refused(&as_(), round("2", 1, None))),
        DagRefusal::CoordRemoved { coord: coord("2") }
    );
    r.item.dag = None;
    assert_eq!(
        dag_err(r.refused(&as_(), round("1", 1, Some(1)))),
        DagRefusal::NotMaterialized
    );
    r.item.status = Status::CodeReview;
    assert_eq!(
        r.refused(&as_(), round("1", 1, Some(1))),
        RuleError::WrongStage {
            action: Action::SpecDag,
            status: Status::CodeReview
        }
    );
    let mut one = Run::new();
    one.item.ty = ItemType::OneOff;
    assert_eq!(
        one.refused(&as_(), round("1", 1, Some(1))),
        RuleError::SpecOnly {
            action: Action::SpecDag
        }
    );
}

#[test]
fn materialize_records_and_unchanged_is_noop() {
    let mut r = Run::new();
    r.item.dag = None;
    let result = |d: Dag| {
        DagCommand::Materialize(Box::new(MaterializeResult {
            dag: d,
            created: 2,
            replaced: 0,
            orphaned: 0,
            unchanged: 0,
            warned: 0,
        }))
    };
    let d = dag(&[("1", false), ("2", false)]);
    assert_eq!(r.ok(result(d.clone())), 1);
    assert_eq!(r.item.dag.as_deref(), Some(&d));
    assert!(matches!(
        r.last_changes(1)[0],
        DagChange::Materialized { created: 2, .. }
    ));
    let before = r.item.clone();
    assert_eq!(r.ok(result(d)), 0);
    assert_eq!(r.item, before);
}

#[test]
fn topo_kahn_ties_in_document_order() {
    use pernix_rules::dag::topo;
    use pernix_rules::tasks::parse;
    let p = parse(
        "- [ ] 1 a\n- [ ] 3 c\n  - Deps: 2\n- [ ] 2 b\n- [ ] 4 d\n- [ ] 5 e\n  - Deps: 1, 3\n",
    );
    let order: Vec<&str> = topo(&p).into_iter().map(|i| p.tasks[i].coord).collect();
    assert_eq!(order, ["1", "2", "3", "4", "5"]);
    // A cycle is left out; unknown deps are ignored.
    let p = parse("- [ ] 1 a\n  - Deps: 2\n- [ ] 2 b\n  - Deps: 1\n- [ ] 3 c\n  - Deps: 9\n");
    let order: Vec<&str> = topo(&p).into_iter().map(|i| p.tasks[i].coord).collect();
    assert_eq!(order, ["3"]);
}

/// F4: a reject on a round after approval reopens the coord (rework branch).
#[test]
fn reject_after_approval_reopens_coord() {
    let mut r = Run::new();
    r.ok(round("2", 1, None));
    r.ok(round("1", 1, Some(1)));
    r.ok(approve("1"));
    assert!(pernix_rules::dag::dag_complete(&r.item).is_ok());
    r.ok(round("1", 2, Some(2)));
    assert_eq!(r.ok(reject("1", Some(10))), 2);
    assert!(!r.coord("1").approved);
    assert!(pernix_rules::dag::dag_complete(&r.item).is_err());
}

/// F4: a reject on a round after approval reopens the coord (escalation branch).
#[test]
fn escalating_reject_after_approval_reopens_coord() {
    let mut r = Run::new();
    r.ok(round("2", 1, None));
    for (s, t) in [(1u8, 10u8), (2, 11)] {
        r.ok(round("1", s, Some(s)));
        r.ok(reject("1", Some(t)));
    }
    r.ok(round("1", 3, Some(3)));
    r.ok(approve("1"));
    assert!(pernix_rules::dag::dag_complete(&r.item).is_ok());
    r.ok(round("1", 4, Some(4)));
    assert_eq!(
        verdict_step(&r.item, coord("1"), DagVerdict::Reject, Some("x")).unwrap(),
        VerdictStep::Escalate { rejects: 3 }
    );
    r.ok(reject("1", None));
    assert!(r.coord("1").escalated.is_some());
    assert!(!r.coord("1").approved);
    assert!(pernix_rules::dag::dag_complete(&r.item).is_err());
}

/// F5: verifier requests over the 16 KiB cap are refused at the rules, nothing changes.
#[test]
fn requests_over_cap_refused() {
    let max = pernix_rules::dag::TEXT_MAX;
    assert_eq!(max, 16 << 10);
    let mut r = Run::new();
    r.ok(round("1", 1, Some(1)));
    let with = |n: usize| {
        let mut c = reject("1", Some(10));
        if let DagCommand::Verdict { requests, .. } = &mut c {
            *requests = Some("x".repeat(n).into());
        }
        c
    };
    assert_eq!(
        r.refused(&as_(), with(max + 1)),
        RuleError::Text(text::TextError::TooLong {
            field: text::TextField::Body,
            max
        })
    );
    assert_eq!(r.ok(with(max)), 2);
}
