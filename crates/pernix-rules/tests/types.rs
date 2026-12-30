//! Item types Spec, Task, Spike (P1): Task QA declaration, Spike report and acceptance,
//! create and EditType defaults, skips rules, flags and fingerprint tags (R1, R2, R4).

mod support;

use pernix_model::*;
use pernix_rules::{Fnv, apply, create, fingerprint, flags, locks};
use support::*;

const TYPES: [ItemType; 3] = [ItemType::Spec, ItemType::Task, ItemType::Spike];

fn try_apply(item: &mut Item, kind: CommandKind, actor: &Actor) -> Result<(), RuleError> {
    try_on(&VecBoard::of(&[&*item]), item, kind, actor)
}

fn try_on(
    b: &VecBoard,
    item: &mut Item,
    kind: CommandKind,
    actor: &Actor,
) -> Result<(), RuleError> {
    let before = item.clone();
    let k = format!("k{}", item.history.len());
    let r = apply(item, cmd(&k, kind), actor, &ctx(b)).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

fn ops(item: &Item, n: usize) -> Vec<Op> {
    let h = item.history.as_slice();
    h[h.len() - n..].iter().map(|e| e.op.clone()).collect()
}

fn declare(needs: bool) -> CommandKind {
    CommandKind::DeclareQa { needs }
}
fn report() -> CommandKind {
    CommandKind::RecordSpikeReport {
        report: NewAttachment {
            name: "report.md".into(),
            media: MediaType::Markdown,
            size: 10,
            hash: ContentHash([3; 32]),
            lines: Some(2),
        },
    }
}
fn accept(reason: Option<&str>) -> CommandKind {
    CommandKind::AcceptSpike {
        no_follow_up: reason.map(Into::into),
    }
}
fn set_skips(skips: Skips) -> CommandKind {
    CommandKind::SetSkips {
        skips,
        reason: "why".into(),
    }
}
fn not_allowed(r: &Result<(), RuleError>, action: Action) -> bool {
    matches!(r, Err(RuleError::ActorNotAllowed { action: a, .. }) if *a == action)
}
fn wrong(action: Action, status: Status) -> Result<(), RuleError> {
    Err(RuleError::WrongStage { action, status })
}
/// A Spike in In Progress with no report yet.
fn fresh_spike() -> Item {
    let mut i = fixture(ItemType::Spike, Status::InProgress);
    i.spike = Some(Box::default());
    i
}

/// R4.2: H and FM declare on a Task; other roles are refused; Spec and Spike are `TaskOnly`.
#[test]
fn declare_qa_actors_and_types() {
    for ty in TYPES {
        for (role, actor) in role_pool() {
            let mut i = fixture(ty, Status::Planned);
            let r = try_apply(&mut i, declare(false), &actor);
            match (ty, role) {
                (ItemType::Task, Role::H | Role::FM) => assert_eq!(r, Ok(()), "{role:?}"),
                (ItemType::Task, _) => assert!(not_allowed(&r, Action::DeclareQa), "{role:?}"),
                _ => assert_eq!(
                    r,
                    Err(RuleError::TaskOnly {
                        action: Action::DeclareQa
                    }),
                    "{ty:?} {role:?}"
                ),
            }
        }
    }
}

/// R4.4: the declaration sets and clears the QA skip bit, with history events.
#[test]
fn declare_qa_sets_and_clears_skip() {
    let mut i = fixture(ItemType::Task, Status::Planned);
    i.needs_qa = None;
    try_apply(&mut i, declare(false), &fm()).unwrap();
    assert_eq!(
        (i.needs_qa, i.skips),
        (Some(false), Skips::NONE.with(Stage::Qa))
    );
    assert_eq!(
        ops(&i, 2),
        [
            Op::QaDeclared {
                from: None,
                to: false
            },
            Op::Skips {
                from: Skips::NONE,
                to: Skips::NONE.with(Stage::Qa),
                reason: "QA declaration".into()
            }
        ]
    );
    try_apply(&mut i, declare(true), &H).unwrap();
    assert_eq!((i.needs_qa, i.skips), (Some(true), Skips::NONE));
    assert!(matches!(ops(&i, 1)[0], Op::Skips { .. }));
    // Same value again: one event, no skips change.
    let n = i.history.len();
    try_apply(&mut i, declare(true), &H).unwrap();
    assert_eq!(i.history.len(), n + 1);
    assert_eq!(
        ops(&i, 1),
        [Op::QaDeclared {
            from: Some(true),
            to: true
        }]
    );
}

/// R4.5: once QA started the declaration is locked, as the QA skip.
#[test]
fn declare_qa_locked_after_qa_started() {
    for status in [Status::InProgress, Status::CodeReview] {
        let mut i = fixture(ItemType::Task, status);
        assert_eq!(try_apply(&mut i, declare(false), &H), Ok(()), "{status:?}");
    }
    for status in [Status::Qa, Status::Pr] {
        let mut i = fixture(ItemType::Task, status);
        assert_eq!(
            try_apply(&mut i, declare(false), &H),
            Err(RuleError::FieldLocked {
                field: Field::NeedsQa,
                status
            })
        );
        assert!(locks(&i).contains(&Field::Skip(Stage::Qa)));
        assert!(locks(&i).contains(&Field::NeedsQa));
    }
    assert!(!locks(&fixture(ItemType::Task, Status::InProgress)).contains(&Field::NeedsQa));
}

/// Ruling "It cannot be skipped": a QA fail:code back to In Progress keeps QA locked.
#[test]
fn declare_qa_locked_after_qa_fail_back_to_in_progress() {
    let mut i = fixture(ItemType::Task, Status::InProgress);
    i.qa = fixture(ItemType::Task, Status::Qa).qa;
    i.qa.runs[0].cases[0].outcome = CaseOutcome::Fail(FailClass::Code);
    assert_eq!(
        try_apply(&mut i, declare(false), &fm()),
        Err(RuleError::FieldLocked {
            field: Field::NeedsQa,
            status: Status::InProgress
        })
    );
    assert!(locks(&i).contains(&Field::NeedsQa));
    assert!(locks(&i).contains(&Field::Skip(Stage::Qa)));
}

/// R4.4: "no" on a Task skipping Code Review and PR would skip everything.
#[test]
fn declare_qa_refuses_all_skipped() {
    let mut i = fixture(ItemType::Task, Status::Planned);
    i.skips = Skips::NONE.with(Stage::CodeReview).with(Stage::Pr);
    assert_eq!(
        try_apply(&mut i, declare(false), &H),
        Err(RuleError::QaByDeclaration)
    );
    assert_eq!(try_apply(&mut i, declare(true), &H), Ok(()));
}

/// R4.3: T5 refuses an undeclared Task; a declared Task and a Spike start.
#[test]
fn t5_needs_qa_declared() {
    let b = VecBoard::default();
    let start = || CommandKind::Start(start_args());
    let mut i = fixture(ItemType::Task, Status::Planned);
    i.needs_qa = None;
    match try_on(&b, &mut i, start(), &H) {
        Err(RuleError::Preconditions(r)) => {
            assert_eq!(r.row, RowId::T5);
            assert_eq!(r.failed, PreSet::of(Pre::QaDeclared));
            assert_eq!(r.primary, PreFailure::QaUndeclared);
        }
        other => panic!("{other:?}"),
    }
    for needs in [true, false] {
        let mut i = fixture(ItemType::Task, Status::Planned);
        i.needs_qa = Some(needs);
        try_on(&b, &mut i, start(), &H).unwrap();
        assert_eq!(i.status, Status::InProgress);
    }
    let mut s = fixture(ItemType::Spike, Status::Planned);
    try_on(&b, &mut s, start(), &H).unwrap();
    assert_eq!(s.status, Status::InProgress);
}

/// R1.6: a Spike's skips are locked, even to the same set; `locks` lists them.
#[test]
fn spike_skips_locked() {
    for status in [Status::Draft, Status::Planned, Status::InProgress] {
        for to in [Skips::ALL, Skips::NONE, Skips::NONE.with(Stage::Pr)] {
            let mut i = fixture(ItemType::Spike, status);
            let r = try_apply(&mut i, set_skips(to), &H);
            assert!(
                matches!(
                    r,
                    Err(RuleError::FieldLocked {
                        field: Field::Skip(_),
                        ..
                    })
                ),
                "{status:?} {to:?}: {r:?}"
            );
        }
        let l = locks(&fixture(ItemType::Spike, status));
        assert!(Stage::ALL.iter().all(|s| l.contains(&Field::Skip(*s))));
    }
}

/// Only a Spike skips every stage: H setting all skips on a Spec is refused; a stored
/// all-skipped Spec can clear a skip.
#[test]
fn spec_never_skips_every_stage() {
    let mut i = fixture(ItemType::Spec, Status::Planned);
    assert_eq!(
        try_apply(&mut i, set_skips(Skips::ALL), &H),
        Err(RuleError::QaByDeclaration)
    );
    i.skips = Skips::ALL;
    let two = Skips::NONE.with(Stage::Qa).with(Stage::Pr);
    assert_eq!(try_apply(&mut i, set_skips(two), &H), Ok(()));
}

/// R4.4: a Task's QA bit moves only by declaration; a Task never skips every stage.
#[test]
fn task_skips_rules() {
    let mut i = fixture(ItemType::Task, Status::Planned);
    assert_eq!(
        try_apply(&mut i, set_skips(Skips::NONE.with(Stage::Qa)), &H),
        Err(RuleError::QaByDeclaration)
    );
    i.needs_qa = Some(false);
    i.skips = Skips::NONE.with(Stage::Qa);
    assert_eq!(
        try_apply(&mut i, set_skips(Skips::ALL), &H),
        Err(RuleError::QaByDeclaration)
    );
    let cr = Skips::NONE.with(Stage::Qa).with(Stage::CodeReview);
    assert_eq!(try_apply(&mut i, set_skips(cr), &H), Ok(()));
    // FM has no report-only exception any more.
    assert_eq!(
        try_apply(&mut i, set_skips(Skips::NONE.with(Stage::Qa)), &fm()),
        Err(RuleError::HumanOnly {
            action: Action::SetSkips
        })
    );
}

/// R2.1: AS and FM (and H, who holds FM) record the report; a new report voids acceptance.
#[test]
fn record_spike_report() {
    for (role, actor) in role_pool() {
        let mut i = fresh_spike();
        let r = try_apply(&mut i, report(), &actor);
        if matches!(role, Role::AS | Role::FM | Role::H) {
            assert_eq!(r, Ok(()), "{role:?}");
            let id = i.spike.as_ref().unwrap().report.unwrap();
            let a = i.attachments.last().unwrap();
            assert_eq!((a.id, a.kind), (id, AttachmentKind::SpikeReport));
            assert_eq!(ops(&i, 1), [Op::SpikeReport(id)]);
        } else {
            assert!(not_allowed(&r, Action::RecordSpikeReport), "{role:?}");
        }
    }
    // A new report replaces the old one and clears the acceptance (fixture is accepted).
    let mut i = fixture(ItemType::Spike, Status::InProgress);
    let old = i.spike.as_ref().unwrap().report;
    try_apply(&mut i, report(), &as_()).unwrap();
    let s = i.spike.as_ref().unwrap();
    assert_ne!(s.report, old);
    assert_eq!(s.accepted, None);
    // Spike only, In Progress only.
    let action = Action::RecordSpikeReport;
    let mut t = fixture(ItemType::Task, Status::InProgress);
    assert_eq!(
        try_apply(&mut t, report(), &fm()),
        wrong(action, Status::InProgress)
    );
    let mut p = fixture(ItemType::Spike, Status::Planned);
    assert_eq!(
        try_apply(&mut p, report(), &fm()),
        wrong(action, Status::Planned)
    );
}

/// R2.2: FM and H accept; others `ActorNotAllowed`; no report is the wrong stage.
#[test]
fn accept_spike() {
    for (role, actor) in role_pool() {
        let mut i = fresh_spike();
        try_apply(&mut i, report(), &as_()).unwrap();
        let r = try_apply(&mut i, accept(None), &actor);
        if matches!(role, Role::FM | Role::H) {
            assert_eq!(r, Ok(()), "{role:?}");
            let a = i.spike.as_ref().unwrap().accepted.clone().unwrap();
            assert_eq!((a.at, a.no_follow_up.as_deref()), (NOW, None));
            assert_eq!(ops(&i, 1), [Op::SpikeAccepted(Box::new(a))]);
        } else {
            assert!(not_allowed(&r, Action::AcceptSpike), "{role:?}");
        }
    }
    let mut i = fresh_spike();
    assert_eq!(
        try_apply(&mut i, accept(None), &H),
        wrong(Action::AcceptSpike, Status::InProgress)
    );
    try_apply(&mut i, report(), &as_()).unwrap();
    assert!(matches!(
        try_apply(&mut i, accept(Some(" ")), &H),
        Err(RuleError::Text(_))
    ));
    try_apply(&mut i, accept(Some("nothing found")), &H).unwrap();
    let a = i.spike.as_ref().unwrap().accepted.as_ref().unwrap();
    assert_eq!(
        (a.by, a.no_follow_up.as_deref()),
        (ActorRef::Human, Some("nothing found"))
    );
    let mut t = fixture(ItemType::Task, Status::InProgress);
    assert_eq!(
        try_apply(&mut t, accept(None), &H),
        wrong(Action::AcceptSpike, Status::InProgress)
    );
}

/// T16 voids a Spike's acceptance, so a restart needs a fresh one; the report stays.
#[test]
fn t16_clears_spike_acceptance() {
    let mut i = fixture(ItemType::Spike, Status::InProgress);
    try_apply(&mut i, mv(Status::Planned), &fm()).unwrap();
    let s = i.spike.as_deref().unwrap();
    assert_eq!((s.report, s.accepted.is_none()), (Some(att(14)), true));
}

/// R1.4: a Spike has no branch or PR.
#[test]
fn spike_records_no_branch_push_or_pr() {
    let mut i = fixture(ItemType::Spike, Status::InProgress);
    let cases = [
        (
            CommandKind::RecordBranch {
                branch: "feat/x".into(),
            },
            Action::RecordBranch,
        ),
        (CommandKind::RecordPush { sha: sha(3) }, Action::RecordPush),
        (CommandKind::RecordPr { number: 3 }, Action::RecordPr),
    ];
    for (kind, action) in cases {
        assert_eq!(
            try_apply(&mut i, kind, &as_()),
            Err(RuleError::SpecOnly { action })
        );
    }
}

/// R1.4, R2.5, R4.1: create defaults per type.
#[test]
fn create_defaults_per_type() {
    let b = VecBoard::default();
    let make = |ty, needs_qa, skips: Option<Skips>| {
        create(
            CreateItem {
                needs_qa,
                skips,
                skips_reason: skips.map(|_| "why".into()),
                ..create_args(ty, Status::Draft)
            },
            key("c1"),
            &H,
            &ctx(&b),
        )
    };
    let s = make(ItemType::Spike, None, None).unwrap();
    assert_eq!(
        (s.skips, s.needs_qa, s.docs.is_none()),
        (Skips::ALL, None, true)
    );
    assert_eq!(s.spike.as_deref(), Some(&SpikeState::default()));
    assert_eq!(s.auto_approve, Some(DocSet::NONE));
    let t = make(ItemType::Task, None, None).unwrap();
    assert_eq!(
        (t.skips, t.needs_qa, t.spike.is_none()),
        (Skips::NONE, None, true)
    );
    let t = make(ItemType::Task, Some(false), None).unwrap();
    assert_eq!(
        (t.skips, t.needs_qa),
        (Skips::NONE.with(Stage::Qa), Some(false))
    );
    assert!(ops(&t, 1).contains(&Op::QaDeclared {
        from: None,
        to: false
    }));
    // The declaration owns the QA bit: other skips keep it.
    let pr = Skips::NONE.with(Stage::Pr);
    let t = make(ItemType::Task, Some(false), Some(pr)).unwrap();
    assert_eq!(t.skips, pr.with(Stage::Qa));
    let t = make(ItemType::Task, Some(true), Some(pr)).unwrap();
    assert_eq!(t.skips, pr);
    // A QA skip without "no", or every stage skipped, is refused.
    let qa = Skips::NONE.with(Stage::Qa);
    assert_eq!(
        make(ItemType::Task, None, Some(qa)),
        Err(RuleError::QaByDeclaration)
    );
    let cr_pr = pr.with(Stage::CodeReview);
    assert_eq!(
        make(ItemType::Task, Some(false), Some(cr_pr)),
        Err(RuleError::QaByDeclaration)
    );
    // `needs_qa` is Task only; Spike stages are fixed.
    for ty in [ItemType::Spec, ItemType::Spike] {
        assert_eq!(
            make(ty, Some(true), None),
            Err(RuleError::TaskOnly {
                action: Action::DeclareQa
            })
        );
    }
    assert!(matches!(
        make(ItemType::Spike, None, Some(pr)),
        Err(RuleError::FieldLocked { .. })
    ));
    let spec = make(ItemType::Spec, None, None).unwrap();
    assert_eq!((spec.needs_qa, spec.spike.is_none()), (None, true));
    // R4.2: only H or FM declares QA, at create as by DeclareQa.
    let by = |actor: Actor| {
        create(
            CreateItem {
                needs_qa: Some(true),
                quote: Some("go".into()),
                // The foreman names a category (R3.6).
                category: Some(Category::Bug),
                ..create_args(ItemType::Task, Status::Draft)
            },
            key("c2"),
            &actor,
            &ctx(&b),
        )
    };
    assert_eq!(
        by(Actor::Agent(ag_agent())),
        Err(RuleError::ActorNotAllowed {
            role: Role::AG,
            action: Action::DeclareQa
        })
    );
    assert_eq!(by(Actor::Agent(fm_agent())).unwrap().needs_qa, Some(true));
}

/// R2.5: a Spike has no Auto Merge, at create or by SetAutoMerge, for any actor.
#[test]
fn spike_has_no_auto_merge() {
    let b = VecBoard::default();
    let refused = Err(RuleError::SpecOnly {
        action: Action::SetAutoMerge,
    });
    for ty in TYPES {
        let made = create(
            CreateItem {
                auto_merge: Some(true),
                ..create_args(ty, Status::Draft)
            },
            key("c1"),
            &H,
            &ctx(&b),
        );
        let mut i = fixture(ty, Status::Planned);
        let set = try_apply(&mut i, CommandKind::SetAutoMerge { on: Some(true) }, &H);
        if ty == ItemType::Spike {
            assert_eq!(made.map(|_| ()), refused);
            assert_eq!(set, refused);
        } else {
            assert_eq!(made.unwrap().auto_merge, Some(true), "{ty:?}");
            assert_eq!(set, Ok(()), "{ty:?}");
        }
    }
    let mut i = fixture(ItemType::Spike, Status::Planned);
    let ag = Actor::Agent(ag_agent());
    assert_eq!(
        try_apply(&mut i, CommandKind::SetAutoMerge { on: None }, &ag),
        refused
    );
}

/// R1.7: EditType gives type-only fields their create defaults.
#[test]
fn edit_type_defaults() {
    for from in TYPES {
        for to in TYPES {
            let mut i = fixture(from, Status::Planned);
            i.auto_approve = (from != ItemType::Spec).then_some(DocSet::NONE);
            if from != ItemType::Spike {
                i.auto_merge = Some(true);
            }
            if from == ItemType::Task {
                i.needs_qa = Some(false);
                i.skips = Skips::NONE.with(Stage::Qa).with(Stage::Pr);
            }
            let size = (to == ItemType::Spec).then_some(Size::Small);
            try_apply(&mut i, CommandKind::EditType { size, ty: to }, &H).unwrap();
            let label = format!("{from:?} -> {to:?}");
            assert_eq!(i.ty, to, "{label}");
            if from == to {
                continue;
            }
            assert_eq!(i.needs_qa, None, "{label}");
            assert_eq!(i.spike.is_some(), to == ItemType::Spike, "{label}");
            assert_eq!(i.docs.is_some(), to != ItemType::Spike, "{label}");
            let skips = match (from, to) {
                (_, ItemType::Spike) => Skips::ALL,
                (ItemType::Spike, _) => Skips::NONE,
                // Task -> Spec keeps the skips the Task had.
                (ItemType::Task, _) => Skips::NONE.with(Stage::Qa).with(Stage::Pr),
                _ => Skips::NONE,
            };
            assert_eq!(i.skips, skips, "{label}");
            let own = (to == ItemType::Spike).then_some(DocSet::NONE);
            assert_eq!(i.auto_approve, own, "{label}");
            let merge = (from != ItemType::Spike && to != ItemType::Spike).then_some(true);
            assert_eq!(i.auto_merge, merge, "{label}");
        }
    }
    // Spec -> Task drops the QA bit: undeclared means not skipped yet.
    let mut i = fixture(ItemType::Spec, Status::Planned);
    i.skips = Skips::ALL;
    try_apply(
        &mut i,
        CommandKind::EditType {
            size: None,
            ty: ItemType::Task,
        },
        &H,
    )
    .unwrap();
    assert_eq!(i.skips, Skips::NONE.with(Stage::CodeReview).with(Stage::Pr));
}

/// R2.2: a Spike report awaiting acceptance waits on the foreman.
#[test]
fn spike_review_flag() {
    let mut i = fresh_spike();
    try_apply(&mut i, report(), &as_()).unwrap();
    let f = |i: &Item| {
        let obs = Observations {
            last_heartbeat: Some(Millis(20)),
            ..Observations::default()
        };
        flags(i, &VecBoard::of(&[i]), &obs, CAP, NOW).get(FlagKind::WaitingForeman)
    };
    let flag = f(&i).unwrap();
    assert_eq!(
        (flag.reason, flag.raised_at),
        (FlagReason::SpikeReview, NOW)
    );
    // Accepted: closing it is the foreman's step (quiet-items R6.4).
    try_apply(&mut i, accept(None), &H).unwrap();
    let flag = f(&i).unwrap();
    assert_eq!((flag.reason, flag.raised_at), (FlagReason::Close, NOW));
}

/// Fingerprint tags 49-51 and `CreateItem.needs_qa` (absent keeps the old fingerprint).
#[test]
fn fingerprint_tags() {
    let fp = |f: fn(&mut Fnv) -> &mut Fnv| f(&mut Fnv::new()).finish();
    assert_eq!(fingerprint(&declare(true)), fp(|h| h.tag(49).put(&true)));
    let CommandKind::RecordSpikeReport { report: r } = report() else {
        unreachable!()
    };
    assert_eq!(fingerprint(&report()), Fnv::new().tag(50).put(&r).finish());
    let none: Option<Box<str>> = None;
    assert_eq!(
        fingerprint(&accept(None)),
        Fnv::new().tag(51).put(&none).finish()
    );
    assert_ne!(fingerprint(&accept(None)), fingerprint(&accept(Some("x"))));
    let base = create_args(ItemType::Task, Status::Draft);
    let with = |needs_qa| {
        fingerprint(&CreateItem {
            needs_qa,
            ..base.clone()
        })
    };
    let (none, yes, no) = (with(None), with(Some(true)), with(Some(false)));
    assert!(none != yes && yes != no && none != no);
    // Task keeps One-Off's tag 0; Spike is new.
    let ty = |t| fingerprint(&CommandKind::EditType { size: None, ty: t });
    assert_eq!(ty(ItemType::Task), fp(|h| h.tag(7).tag(0)));
    assert_eq!(ty(ItemType::Spec), fp(|h| h.tag(7).tag(1)));
    assert_eq!(ty(ItemType::Spike), fp(|h| h.tag(7).tag(2)));
}
