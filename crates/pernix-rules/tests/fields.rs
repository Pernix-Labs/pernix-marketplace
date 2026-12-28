//! Field edits: lock table (R2.3), actors (design "Command actors", DD1), skips (R6),
//! Auto Approve / Auto Merge (R2.4), rulings (R17.4), `from`/`to` events (D3).

mod support;

use pernix_model::*;
use pernix_rules::{apply, locks, roles};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::*;

const NON_TERMINAL: [Status; 7] = [
    Status::Draft,
    Status::Planned,
    Status::Specifying,
    Status::InProgress,
    Status::CodeReview,
    Status::Qa,
    Status::Pr,
];

fn try_apply(item: &mut Item, kind: CommandKind, actor: &Actor) -> Result<(), RuleError> {
    let b = VecBoard::of(&[&*item]);
    let before = item.clone();
    let k = format!("k{}", item.history.len());
    let r = apply(item, cmd(&k, kind), actor, &ctx(&b)).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

fn last_op(item: &Item) -> &Op {
    &item.history.as_slice().last().unwrap().op
}

fn ty_for(status: Status) -> ItemType {
    if status == Status::Specifying {
        ItemType::Spec
    } else {
        ItemType::Task
    }
}

fn title() -> CommandKind {
    CommandKind::EditTitle {
        title: "  New title ".into(),
    }
}
fn description() -> CommandKind {
    CommandKind::EditDescription {
        description: "New body".into(),
    }
}
/// Changes the agent: the placeholder matrix has one agent, so clear it.
fn agent_model() -> CommandKind {
    CommandKind::EditAgentModel {
        agent: None,
        model: None,
        effort: None,
    }
}
fn effort() -> CommandKind {
    CommandKind::EditEffort {
        effort: Some(Effort::High),
    }
}
fn edit_type() -> CommandKind {
    CommandKind::EditType {
        size: Some(Size::Small),
        ty: ItemType::Spec,
    }
}
fn priority() -> CommandKind {
    CommandKind::EditPriority {
        priority: Priority::High,
        quote: None,
    }
}
fn size() -> CommandKind {
    CommandKind::EditSize { size: Size::Tiny }
}
fn category() -> CommandKind {
    CommandKind::EditCategory {
        category: Category::Bug,
    }
}
fn skips(s: Skips) -> CommandKind {
    CommandKind::SetSkips {
        skips: s,
        reason: "docs only".into(),
    }
}
fn ruling() -> CommandKind {
    CommandKind::RecordRuling {
        quote: "ship it".into(),
    }
}

/// Planning fields: allowed in Draft and Planned, first locked status Specifying.
#[test]
fn lock_table_planning_fields() {
    let rows: [(fn() -> CommandKind, Field); 3] = [
        (agent_model, Field::Agent),
        (effort, Field::Effort),
        (edit_type, Field::Type),
    ];
    for (kind, field) in rows {
        for status in NON_TERMINAL {
            let mut i = fixture(ty_for(status), status);
            let r = try_apply(&mut i, kind(), &H);
            if matches!(status, Status::Draft | Status::Planned) {
                assert_eq!(r, Ok(()), "{field:?} in {status:?}");
            } else {
                assert_eq!(r, Err(RuleError::FieldLocked { field, status }));
            }
        }
    }
}

/// Changing only the model names `Model` in the lock error.
#[test]
fn lock_names_model_when_agent_unchanged() {
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let kind = CommandKind::EditAgentModel {
        agent: i.agent,
        model: Some(text::parse_model_name("sonnet-5.5").unwrap()),
        effort: None,
    };
    assert_eq!(
        try_apply(&mut i, kind, &H),
        Err(RuleError::FieldLocked {
            field: Field::Model,
            status: Status::InProgress
        })
    );
}

/// Title, description: every non-terminal status. Auto Merge: same, Spec only.
#[test]
fn lock_table_open_fields() {
    for status in NON_TERMINAL {
        for kind in [title(), description()] {
            let mut i = fixture(ty_for(status), status);
            assert_eq!(try_apply(&mut i, kind, &H), Ok(()), "{status:?}");
        }
        let mut spec = fixture(ItemType::Spec, status);
        let on = CommandKind::SetAutoMerge { on: Some(true) };
        assert_eq!(try_apply(&mut spec, on, &H), Ok(()), "{status:?}");
    }
    let mut done = fixture(ItemType::Task, Status::Done);
    assert_eq!(
        try_apply(&mut done, title(), &H),
        Err(RuleError::ItemTerminal)
    );
}

/// A skip entry locks once its stage started: allowed before, locked from the stage on.
#[test]
fn lock_table_skip_entries() {
    let first_locked = [
        (Stage::CodeReview, Status::CodeReview),
        (Stage::Qa, Status::Qa),
        (Stage::Pr, Status::Pr),
    ];
    for (stage, lock_at) in first_locked {
        for status in NON_TERMINAL {
            // A Task's QA skip follows its declaration, so the QA entry is a Spec's.
            let ty = if stage == Stage::Qa {
                ItemType::Spec
            } else {
                ty_for(status)
            };
            let mut i = fixture(ty, status);
            let r = try_apply(&mut i, skips(Skips::NONE.with(stage)), &H);
            if status < lock_at {
                assert_eq!(r, Ok(()), "{stage:?} in {status:?}");
                assert_eq!(i.skips, Skips::NONE.with(stage));
            } else {
                assert_eq!(
                    r,
                    Err(RuleError::FieldLocked {
                        field: Field::Skip(stage),
                        status
                    })
                );
            }
        }
    }
    // Unchanged entries of started stages do not lock the edit.
    let mut i = fixture(ItemType::Task, Status::CodeReview);
    i.skips = Skips::NONE.with(Stage::CodeReview);
    let to = Skips::NONE.with(Stage::CodeReview).with(Stage::Pr);
    assert_eq!(try_apply(&mut i, skips(to), &H), Ok(()));
}

/// An Auto Approve entry locks once that doc is approved; other entries stay open.
#[test]
fn lock_table_auto_approve() {
    let mut i = fixture(ItemType::Spec, Status::Specifying);
    let docs = i.docs.as_mut().unwrap();
    docs[DocKind::Design as usize].gate = DocGate::Draft;
    docs[DocKind::Tasks as usize].gate = DocGate::PendingReview;
    let without = |d| CommandKind::SetAutoApprove {
        set: Some(DocSet::ALL.without(d)),
    };
    assert_eq!(
        try_apply(&mut i, without(DocKind::Requirements), &H),
        Err(RuleError::FieldLocked {
            field: Field::AutoApprove(DocKind::Requirements),
            status: Status::Specifying
        })
    );
    assert_eq!(try_apply(&mut i, without(DocKind::Design), &H), Ok(()));
    assert_eq!(i.auto_approve, Some(DocSet::ALL.without(DocKind::Design)));
    assert_eq!(
        *last_op(&i),
        Op::AutoApprove {
            from: None,
            to: Some(DocSet::ALL.without(DocKind::Design))
        }
    );
    // Lock wins over the actor rule (DD1).
    let mut j = fixture(ItemType::Spec, Status::Specifying);
    assert!(matches!(
        try_apply(&mut j, without(DocKind::Tasks), &fm()),
        Err(RuleError::FieldLocked { .. })
    ));
}

/// The lock table is checked before actors: a locked field is `FieldLocked` for anyone.
#[test]
fn lock_before_actor() {
    for (_, actor) in role_pool() {
        let mut i = fixture(ItemType::Task, Status::InProgress);
        assert_eq!(
            try_apply(&mut i, edit_type(), &actor),
            Err(RuleError::FieldLocked {
                field: Field::Type,
                status: Status::InProgress
            })
        );
    }
}

/// Each command against every role; `allowed` roles pass, the rest get `want(role)`.
/// A pool agent whose role is not held on the item acts as plain AG.
fn actor_rule(
    status: Status,
    kind: fn() -> CommandKind,
    allowed: &[Role],
    want: impl Fn(Role) -> RuleError,
) {
    for (role, actor) in role_pool() {
        let mut i = fixture(ItemType::Task, status);
        let role = if roles(&i, &actor).contains(role) {
            role
        } else {
            Role::AG
        };
        let r = try_apply(&mut i, kind(), &actor);
        if allowed.contains(&role) {
            assert_eq!(r, Ok(()), "{role:?}");
        } else {
            assert_eq!(r, Err(want(role)), "{role:?}");
        }
    }
}

#[test]
fn actors_per_command() {
    let not_allowed = |action| move |role| RuleError::ActorNotAllowed { role, action };
    use Role::*;
    actor_rule(
        Status::Qa,
        title,
        &[H, FM, AS],
        not_allowed(Action::EditTitle),
    );
    actor_rule(
        Status::Qa,
        description,
        &[H, FM, AS],
        not_allowed(Action::EditDescription),
    );
    // The foreman changes an entry the human set only with `item role-agent --quote`.
    let human_word = |action| {
        move |role| match role {
            FM => RuleError::HumanWordRequired,
            _ => RuleError::ActorNotAllowed { role, action },
        }
    };
    actor_rule(
        Status::Draft,
        agent_model,
        &[H],
        human_word(Action::EditAgentModel),
    );
    actor_rule(Status::Draft, effort, &[H], human_word(Action::EditEffort));
    actor_rule(
        Status::Draft,
        edit_type,
        &[H, FM],
        not_allowed(Action::EditType),
    );
    actor_rule(
        Status::Draft,
        priority,
        &[H, FM],
        not_allowed(Action::EditPriority),
    );
    actor_rule(Status::Draft, size, &[H, FM], not_allowed(Action::EditSize));
    actor_rule(
        Status::Draft,
        category,
        &[H, FM],
        not_allowed(Action::EditCategory),
    );
    actor_rule(
        Status::Draft,
        ruling,
        &[H, FM],
        not_allowed(Action::RecordRuling),
    );
}

/// Auto Approve on a Task holds test cases only (R3.6): another doc is `DocNotAllowed` for every
/// actor, before the H-only rule (DD1); test cases or none are H-only. Auto Merge on a Task is
/// H-only, as for a Spec (R9.3).
#[test]
fn one_off_has_no_auto_approve() {
    for (role, actor) in role_pool() {
        let mut i = fixture(ItemType::Task, Status::Planned);
        let r = try_apply(&mut i, CommandKind::SetAutoMerge { on: Some(true) }, &actor);
        if role == Role::H {
            assert_eq!(r, Ok(()));
        } else {
            assert_eq!(
                r,
                Err(RuleError::HumanOnly {
                    action: Action::SetAutoMerge
                })
            );
        }
        // Approved test cases would lock the field (D13).
        i.docs = None;
        let set = Some(DocSet::NONE.with(DocKind::Design).with(DocKind::TestCases));
        assert_eq!(
            try_apply(&mut i, CommandKind::SetAutoApprove { set }, &actor),
            Err(RuleError::DocNotAllowed {
                doc: DocKind::Design
            })
        );
        for set in [
            Some(DocSet::NONE.with(DocKind::TestCases)),
            Some(DocSet::NONE),
            None,
        ] {
            let r = try_apply(&mut i.clone(), CommandKind::SetAutoApprove { set }, &actor);
            let want = if role == Role::H {
                Ok(())
            } else {
                Err(RuleError::HumanOnly {
                    action: Action::SetAutoApprove,
                })
            };
            assert_eq!(r, want, "{set:?}");
        }
    }
    let mut spike = fixture(ItemType::Spike, Status::Planned);
    assert_eq!(
        try_apply(&mut spike, CommandKind::SetAutoApprove { set: None }, &H),
        Err(RuleError::SpecOnly {
            action: Action::SetAutoApprove
        })
    );
}

#[test]
fn auto_merge_is_human_only() {
    for (role, actor) in role_pool() {
        let mut i = fixture(ItemType::Spec, Status::Draft);
        let r = try_apply(&mut i, CommandKind::SetAutoMerge { on: Some(true) }, &actor);
        if role == Role::H {
            assert_eq!(r, Ok(()));
        } else {
            assert_eq!(
                r,
                Err(RuleError::HumanOnly {
                    action: Action::SetAutoMerge
                })
            );
        }
    }
}

#[test]
fn auto_approve_is_human_only() {
    for (role, actor) in role_pool() {
        let mut i = fixture(ItemType::Spec, Status::Draft);
        i.docs = Some(Box::default());
        let r = try_apply(
            &mut i,
            CommandKind::SetAutoApprove {
                set: Some(DocSet::NONE),
            },
            &actor,
        );
        if role == Role::H {
            assert_eq!(r, Ok(()));
        } else {
            assert_eq!(
                r,
                Err(RuleError::HumanOnly {
                    action: Action::SetAutoApprove
                })
            );
        }
    }
}

/// Only H sets skips (R6.2, the FM report-only exception is gone: that work is a Spike).
#[test]
fn skips_actor_rules() {
    let partial = Skips::NONE.with(Stage::Qa);
    let human_only = Err(RuleError::HumanOnly {
        action: Action::SetSkips,
    });
    let mut task = fixture(ItemType::Task, Status::Planned);
    let pr = Skips::NONE.with(Stage::Pr);
    assert_eq!(try_apply(&mut task, skips(pr), &fm()), human_only);
    assert_eq!(try_apply(&mut task, skips(Skips::ALL), &fm()), human_only);
    assert_eq!(try_apply(&mut task, skips(pr), &H), Ok(()));
    assert_eq!(task.skips, pr);

    let mut spec = fixture(ItemType::Spec, Status::Planned);
    assert_eq!(try_apply(&mut spec, skips(Skips::ALL), &fm()), human_only);
    assert_eq!(try_apply(&mut spec, skips(partial), &H), Ok(()));

    for actor in [as_(), rv(), qa(), ag(), SYS] {
        let mut i = fixture(ItemType::Task, Status::Planned);
        assert!(matches!(
            try_apply(&mut i, skips(Skips::ALL), &actor),
            Err(RuleError::ActorNotAllowed {
                action: Action::SetSkips,
                ..
            })
        ));
    }
    let mut i = fixture(ItemType::Task, Status::Planned);
    let blank = CommandKind::SetSkips {
        skips: pr,
        reason: " ".into(),
    };
    assert!(matches!(
        try_apply(&mut i, blank, &H),
        Err(RuleError::Text(_))
    ));
}

/// Edits move the old value into the event (D3).
#[test]
fn events_carry_from_and_to() {
    let mut i = fixture(ItemType::Task, Status::Draft);
    // An own `[]`, so the retype below carries an Auto Approve event.
    i.auto_approve = Some(DocSet::NONE);
    try_apply(&mut i, title(), &H).unwrap();
    assert_eq!(&*i.title, "New title");
    assert_eq!(
        *last_op(&i),
        Op::Title {
            from: "Fixture item".into(),
            to: "New title".into()
        }
    );
    try_apply(&mut i, description(), &fm()).unwrap();
    assert_eq!(
        *last_op(&i),
        Op::Description {
            from: "Fixture description".into(),
            to: "New body".into()
        }
    );
    let (a0, m0) = (i.agent, i.model);
    try_apply(&mut i, agent_model(), &H).unwrap();
    assert_eq!(
        *last_op(&i),
        Op::AgentModel(Box::new(AgentModelChange {
            from: (a0, m0),
            to: (i.agent, i.model)
        }))
    );
    try_apply(&mut i, effort(), &H).unwrap();
    assert_eq!(
        *last_op(&i),
        Op::Effort {
            from: Some(Effort::Medium),
            to: Some(Effort::High)
        }
    );
    let pr = Skips::NONE.with(Stage::Pr);
    try_apply(&mut i, skips(pr), &H).unwrap();
    assert_eq!(
        *last_op(&i),
        Op::Skips {
            from: Skips::NONE,
            to: pr,
            reason: "docs only".into()
        }
    );
    let docs = i.docs.clone();
    try_apply(&mut i, edit_type(), &H).unwrap();
    let h = i.history.as_slice();
    assert_eq!(
        [&h[h.len() - 3].op, &h[h.len() - 2].op, &h[h.len() - 1].op],
        [
            &Op::Type {
                from: ItemType::Task,
                to: ItemType::Spec,
                docs,
            },
            // The Task's stored size was unset; the Spec takes the given one (R4.1).
            &Op::Size {
                from: None,
                to: Size::Small,
            },
            // D14: retype to Spec stores unset.
            &Op::AutoApprove {
                from: Some(DocSet::NONE),
                to: None,
            },
        ]
    );
    assert_eq!(i.ty, ItemType::Spec);
    assert_eq!(i.docs, Some(Box::default()));
    assert_eq!(i.auto_approve, None);
    try_apply(&mut i, CommandKind::SetAutoMerge { on: Some(true) }, &H).unwrap();
    assert_eq!(
        *last_op(&i),
        Op::AutoMerge {
            from: None,
            to: Some(true)
        }
    );
    // The retype also sets the size (Size event after Type).
    assert_eq!(i.history.len(), 9);
}

#[test]
fn title_and_description_shapes() {
    let mut i = fixture(ItemType::Task, Status::Draft);
    let blank = CommandKind::EditTitle { title: "  ".into() };
    assert!(matches!(
        try_apply(&mut i, blank, &H),
        Err(RuleError::Text(_))
    ));
    let long = CommandKind::EditDescription {
        description: "x".repeat(65_537).into(),
    };
    assert_eq!(
        try_apply(&mut i, long, &H),
        Err(RuleError::BodyTooLarge { limit: 65_536 })
    );
}

/// H's ruling and FM's relayed ruling both carry the verbatim quote (R17.4).
#[test]
fn ruling_carries_quote() {
    for actor in [H, fm()] {
        let mut i = fixture(ItemType::Task, Status::InProgress);
        try_apply(&mut i, ruling(), &actor).unwrap();
        assert_eq!(
            *last_op(&i),
            Op::Ruling {
                quote: "ship it".into()
            }
        );
    }
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let empty = CommandKind::RecordRuling { quote: "".into() };
    assert!(matches!(
        try_apply(&mut i, empty, &fm()),
        Err(RuleError::Text(_))
    ));
}

/// R17.1: EditType resets the Spec-only fields, so their old values reach the history; Auto Merge
/// is carried with no event (R9.5).
#[test]
fn edit_type_events_carry_reset_fields() {
    let mut i = fixture(ItemType::Spec, Status::Draft);
    i.auto_approve = Some(DocSet::NONE.with(DocKind::Design));
    i.auto_merge = Some(true);
    let docs = i.docs.clone();
    assert!(docs.is_some());
    try_apply(
        &mut i,
        CommandKind::EditType {
            size: None,
            ty: ItemType::Task,
        },
        &H,
    )
    .unwrap();
    let ops: Vec<_> = i.history.as_slice().iter().map(|e| e.op.clone()).collect();
    assert_eq!(
        ops,
        [
            Op::Type {
                from: ItemType::Spec,
                to: ItemType::Task,
                docs,
            },
            Op::Size {
                from: None,
                to: Size::Tiny,
            },
            Op::AutoApprove {
                from: Some(DocSet::NONE.with(DocKind::Design)),
                to: None,
            },
        ]
    );
    assert_eq!(i.auto_merge, Some(true));
    // R1.7, R3.1: the Task holds a fresh test-cases slot.
    assert_eq!(i.docs, Some(Box::default()));
}

/// An EditType that keeps the type writes only the size line, no `type X to X` line.
#[test]
fn edit_type_same_type_writes_only_size() {
    let mut i = fixture(ItemType::Spike, Status::Planned);
    try_apply(
        &mut i,
        CommandKind::EditType {
            ty: ItemType::Spike,
            size: Some(Size::Large),
        },
        &H,
    )
    .unwrap();
    let ops: Vec<_> = i.history.as_slice().iter().map(|e| e.op.clone()).collect();
    assert_eq!(
        ops,
        [Op::Size {
            from: None,
            to: Size::Large,
        }]
    );
}

/// An edit that changes only `field`, or `None` when no field command targets it.
fn edit_of(item: &Item, field: Field) -> Option<CommandKind> {
    let claude = Some(text::parse_agent_name("claude").unwrap());
    Some(match field {
        Field::Agent => agent_model(),
        Field::Model => CommandKind::EditAgentModel {
            agent: claude,
            model: Some(text::parse_model_name("sonnet-5.5").unwrap()),
            effort: None,
        },
        Field::Effort => effort(),
        Field::Type => edit_type(),
        Field::Title => title(),
        Field::Description => description(),
        Field::Skip(s) => skips(
            Stage::ALL
                .into_iter()
                .filter(|&t| item.skips.contains(t) != (t == s))
                .fold(Skips::NONE, Skips::with),
        ),
        Field::AutoApprove(d) => {
            let own = item.auto_approve_resolved(true);
            CommandKind::SetAutoApprove {
                set: Some(if own.contains(d) {
                    own.without(d)
                } else {
                    own.with(d)
                }),
            }
        }
        Field::AutoMerge => CommandKind::SetAutoMerge { on: Some(true) },
        Field::NeedsQa => CommandKind::DeclareQa { needs: true },
        Field::Project
        | Field::Repo
        | Field::Assignee
        | Field::Dependency
        // No status lock on an open item (R2.2): only Done and Abandoned refuse these.
        | Field::Priority
        | Field::Size
        | Field::Category => {
            return None;
        }
    })
}

const TYPES: [ItemType; 3] = [ItemType::Spec, ItemType::Task, ItemType::Spike];

const GATES: [DocGate; 5] = [
    DocGate::Missing,
    DocGate::Draft,
    DocGate::PendingReview,
    DocGate::Approved,
    DocGate::ChangesRequested,
];

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x4c4f_434b),
        ..ProptestConfig::default()
    })]

    /// R8.2: on a non-terminal item a field is in `locks` iff its edit is refused `FieldLocked`.
    #[test]
    fn locks_match_check(
        ty in prop::sample::select(&TYPES[..]),
        status in prop::sample::select(&NON_TERMINAL[..]),
        skip_bits in 0u8..8,
        gates in prop::array::uniform3(0usize..GATES.len()),
    ) {
        let mut item = fixture(ty, status);
        for (bit, s) in Stage::ALL.into_iter().enumerate() {
            if skip_bits >> bit & 1 == 1 {
                item.skips = item.skips.with(s);
            }
        }
        if let Some(docs) = item.docs.as_mut() {
            for (d, g) in docs.iter_mut().zip(gates) {
                d.gate = GATES[g];
            }
        }
        let locked = locks(&item);
        for field in Field::ALL {
            let Some(k) = edit_of(&item, field) else {
                prop_assert!(!locked.contains(&field), "{:?}", field);
                continue;
            };
            let r = try_apply(&mut item.clone(), k, &H);
            let refused = matches!(r, Err(RuleError::FieldLocked { field: f, .. }) if f == field);
            prop_assert_eq!(locked.contains(&field), refused, "{:?} {:?}", field, r);
        }
    }
}

/// R8.3: a terminal item locks every field.
#[test]
fn terminal_locks_everything() {
    for status in Status::ALL.into_iter().filter(|s| s.is_terminal()) {
        for ty in TYPES {
            assert_eq!(locks(&fixture(ty, status)), Field::ALL.to_vec());
        }
    }
}

/// R1.3, R9.3: On, Off and Use default store on, off and unset for both types; each set records
/// one event.
#[test]
fn set_auto_merge_tri_state_history() {
    for (ty, status) in [
        (ItemType::Spec, Status::Draft),
        (ItemType::Task, Status::Planned),
    ] {
        let mut i = fixture(ty, status);
        let mut was = i.auto_merge;
        assert_eq!(was, None);
        for on in [Some(true), Some(false), None, Some(false), Some(true), None] {
            let n = i.history.len();
            try_apply(&mut i, CommandKind::SetAutoMerge { on }, &H).unwrap();
            assert_eq!(i.auto_merge, on);
            assert_eq!(i.history.len(), n + 1);
            assert_eq!(*last_op(&i), Op::AutoMerge { from: was, to: on });
            was = on;
        }
    }
}

/// R9.5: EditType keeps the stored Auto Merge value in both directions and records no
/// `auto-merge` event.
#[test]
fn edit_type_keeps_auto_merge() {
    for (from, to) in [
        (ItemType::Spec, ItemType::Task),
        (ItemType::Task, ItemType::Spec),
    ] {
        for own in [None, Some(false), Some(true)] {
            let mut i = fixture(from, Status::Draft);
            i.auto_merge = own;
            i.auto_approve = Some(DocSet::NONE);
            try_apply(
                &mut i,
                CommandKind::EditType {
                    size: (to == ItemType::Spec).then_some(Size::Small),
                    ty: to,
                },
                &H,
            )
            .unwrap();
            assert_eq!(i.auto_merge, own, "{from:?} {own:?}");
            let ev = i
                .history
                .as_slice()
                .iter()
                .find(|e| matches!(e.op, Op::AutoMerge { .. }));
            assert_eq!(ev, None, "{from:?} {own:?}");
        }
    }
}

/// auto-approve-default R1.4: a set, `[]` and Use default store as given; each set records one
/// event whose from and to are a set or unset.
#[test]
fn set_auto_approve_tri_state_history() {
    let mut i = fixture(ItemType::Spec, Status::Draft);
    i.docs = Some(Box::default());
    i.auto_approve = None;
    let mut was = None;
    let one = Some(DocSet::NONE.with(DocKind::Design));
    for set in [Some(DocSet::ALL), None, Some(DocSet::NONE), one, None, one] {
        let n = i.history.len();
        try_apply(&mut i, CommandKind::SetAutoApprove { set }, &H).unwrap();
        assert_eq!(i.auto_approve, set);
        assert_eq!(i.history.len(), n + 1);
        assert_eq!(*last_op(&i), Op::AutoApprove { from: was, to: set });
        was = set;
    }
}

/// R1.7, R3.6: a retype to Spec or Task stores unset; an event only on change.
#[test]
fn edit_type_resets_auto_approve_to_unset() {
    let one = Some(DocSet::NONE.with(DocKind::Tasks));
    for (from, to) in [
        (ItemType::Spec, ItemType::Task),
        (ItemType::Task, ItemType::Spec),
    ] {
        for own in [None, Some(DocSet::NONE), one, Some(DocSet::ALL)] {
            let mut i = fixture(from, Status::Draft);
            i.auto_approve = own;
            try_apply(
                &mut i,
                CommandKind::EditType {
                    size: (to == ItemType::Spec).then_some(Size::Small),
                    ty: to,
                },
                &H,
            )
            .unwrap();
            let to_own = None;
            assert_eq!(i.auto_approve, to_own, "{from:?} {own:?}");
            let ev = i
                .history
                .as_slice()
                .iter()
                .find(|e| matches!(e.op, Op::AutoApprove { .. }))
                .map(|e| e.op.clone());
            let want = (own != to_own).then_some(Op::AutoApprove {
                from: own,
                to: to_own,
            });
            assert_eq!(ev, want, "{from:?} {own:?}");
        }
    }
}

/// R13.3, D14: a foreman retype never stores an own Auto Approve or Auto Merge value; the
/// round trip Spec -> One-Off -> Spec from both unset ends unset.
#[test]
fn fm_edit_type_stores_no_own_value() {
    let mut i = fixture(ItemType::Spec, Status::Draft);
    i.auto_approve = None;
    i.auto_merge = None;
    try_apply(
        &mut i,
        CommandKind::EditType {
            size: None,
            ty: ItemType::Task,
        },
        &fm(),
    )
    .unwrap();
    assert_eq!((i.auto_approve, i.auto_merge), (None, None));
    try_apply(
        &mut i,
        CommandKind::EditType {
            size: Some(Size::Small),
            ty: ItemType::Spec,
        },
        &fm(),
    )
    .unwrap();
    assert_eq!((i.auto_approve, i.auto_merge), (None, None));
    assert_eq!(i.auto_approve_resolved(false), DocSet::NONE);
    assert!(!i.auto_merge_resolved(false));
}

/// Review F3 (foreman ruling msg_d7b1c0f40261), R9.5: a non-H retype to One-Off that would drop
/// an own Auto Approve value is refused; H may. An own Auto Merge value is carried, so a non-H
/// retype over it is accepted.
#[test]
fn fm_edit_type_refused_over_own_value() {
    let to_one_off = || CommandKind::EditType {
        size: None,
        ty: ItemType::Task,
    };
    let mut i = fixture(ItemType::Spec, Status::Draft);
    i.auto_approve = Some(DocSet::ALL);
    i.auto_merge = None;
    assert_eq!(
        try_apply(&mut i, to_one_off(), &fm()),
        Err(RuleError::HumanOnly {
            action: Action::SetAutoApprove
        })
    );
    try_apply(&mut i, to_one_off(), &H).unwrap();
    assert_eq!(i.ty, ItemType::Task);

    let mut i = fixture(ItemType::Spec, Status::Draft);
    i.auto_approve = None;
    i.auto_merge = Some(true);
    try_apply(&mut i, to_one_off(), &fm()).unwrap();
    assert_eq!((i.ty, i.auto_merge), (ItemType::Task, Some(true)));
}

fn try_apply_default(item: &mut Item, kind: CommandKind, default: bool) -> Result<(), RuleError> {
    let mut b = VecBoard::of(&[&*item]);
    b.auto_approve_default = default;
    let before = item.clone();
    let r = apply(item, cmd("k-lock", kind), &H, &ctx(&b)).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

/// R5.1, D13: the approved-doc lock compares resolved entries before and after, under the default.
#[test]
fn approved_doc_lock_on_resolved() {
    let req = Field::AutoApprove(DocKind::Requirements);
    let locked = Err(RuleError::FieldLocked {
        field: req,
        status: Status::Specifying,
    });
    let fresh = |own| {
        let mut i = fixture(ItemType::Spec, Status::Specifying);
        let docs = i.docs.as_mut().unwrap();
        docs[DocKind::Design as usize].gate = DocGate::Draft;
        docs[DocKind::Tasks as usize].gate = DocGate::Draft;
        i.auto_approve = own;
        i
    };
    let set = |s| CommandKind::SetAutoApprove { set: s };
    let all = Some(DocSet::ALL);
    let none = Some(DocSet::NONE);
    // (own, default, new value, refused)
    for (own, default, to, refused) in [
        (None, true, all, false),
        (None, true, none, true),
        (None, false, none, false),
        (None, false, all, true),
        (all, true, None, false),
        (all, false, None, true),
        (none, false, None, false),
        (none, true, None, true),
        (
            None,
            true,
            Some(DocSet::ALL.without(DocKind::Design)),
            false,
        ),
    ] {
        let mut i = fresh(own);
        let r = try_apply_default(&mut i, set(to), default);
        if refused {
            assert_eq!(r, locked, "{own:?} {default} {to:?}");
        } else {
            assert_eq!(r, Ok(()), "{own:?} {default} {to:?}");
            assert_eq!(i.auto_approve, to);
        }
    }
}
