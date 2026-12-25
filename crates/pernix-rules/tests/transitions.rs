//! Exhaustive transition table test (R3, R4, R20.1): 2 x 9 x 9 pairs plus creation rows,
//! against a matrix written by hand from requirements R3, independent of `TRANSITIONS`.

mod support;

use pernix_model::{
    Action, Actor, Category, CommandKind, CreateItem, ItemType, Role, RowId, RuleError, Size,
    Status,
};
use pernix_rules::{Applied, TRANSITIONS, apply, create};
use support::*;

/// The foreman's create: a category, and a size on a Spec or Spike (R3.3, R3.6). Set per call.
fn for_actor(mut c: CreateItem, actor: &Actor) -> CreateItem {
    if matches!(actor, Actor::Agent(a) if a.foreman) {
        c.category = Some(Category::Feature);
        c.size = (c.ty != ItemType::Task).then_some(Size::Small);
    }
    c
}

type E = Option<RowId>;
const __: E = None;
const T3: E = Some(RowId::T3);
const T4: E = Some(RowId::T4);
const T5: E = Some(RowId::T5);
const T6: E = Some(RowId::T6);
const T7: E = Some(RowId::T7);
const T8: E = Some(RowId::T8);
const T9: E = Some(RowId::T9);
const T10: E = Some(RowId::T10);
const T11: E = Some(RowId::T11);
const T12: E = Some(RowId::T12);
const T13: E = Some(RowId::T13);
const T14: E = Some(RowId::T14);
const T15: E = Some(RowId::T15);
const T16: E = Some(RowId::T16);
const T17: E = Some(RowId::T17);
const T18: E = Some(RowId::T18);
const T19: E = Some(RowId::T19);

/// `EXPECTED[ty][from][to]`, no skips. Columns: Draft, Planned, Specifying, In Progress,
/// Code Review, QA, PR, Done, Abandoned.
#[rustfmt::skip]
const EXPECTED: [[[E; 9]; 9]; 3] = [
    // Task
    [
        /* Draft       */ [__,  T3,  __, __,  __,  __,  __,  T19, T18],
        /* Planned     */ [T17, __,  __, T5,  __,  __,  __,  T19, T18],
        /* Specifying  */ [T17, T16, __, __,  __,  __,  __,  T19, T18],
        /* In Progress */ [T17, T16, __, __,  T7,  __,  __,  T19, T18],
        /* Code Review */ [T17, T16, __, T8,  __,  T9,  __,  T19, T18],
        /* QA          */ [T17, T16, __, T10, T11, __,  T12, T19, T18],
        /* PR          */ [T17, T16, __, T13, __,  __,  __,  T14, T18],
        /* Done        */ [__,  __,  __, __,  __,  __,  __,  __,  __ ],
        /* Abandoned   */ [__,  __,  __, __,  __,  __,  __,  __,  __ ],
    ],
    // Spec
    [
        /* Draft       */ [__,  T3,  __, __,  __,  __,  __,  T19, T18],
        /* Planned     */ [T17, __,  T4, __,  __,  __,  __,  T19, T18],
        /* Specifying  */ [T17, T16, __, T6,  __,  __,  __,  T19, T18],
        /* In Progress */ [T17, T16, __, __,  T7,  __,  __,  T19, T18],
        /* Code Review */ [T17, T16, __, T8,  __,  T9,  __,  T19, T18],
        /* QA          */ [T17, T16, __, T10, T11, __,  T12, T19, T18],
        /* PR          */ [T17, T16, __, T13, __,  __,  __,  T14, T18],
        /* Done        */ [__,  __,  __, __,  __,  __,  __,  __,  __ ],
        /* Abandoned   */ [__,  __,  __, __,  __,  __,  __,  __,  __ ],
    ],
    // Spike: no stage rows (R1.5); its stages are all skipped.
    [
        /* Draft       */ [__,  T3,  __, __,  __,  __,  __,  __,  T18],
        /* Planned     */ [T17, __,  __, T5,  __,  __,  __,  __,  T18],
        /* Specifying  */ [T17, T16, __, __,  __,  __,  __,  __,  T18],
        /* In Progress */ [T17, T16, __, __,  __,  __,  __,  T15, T18],
        /* Code Review */ [T17, T16, __, __,  __,  __,  __,  __,  T18],
        /* QA          */ [T17, T16, __, __,  __,  __,  __,  __,  T18],
        /* PR          */ [T17, T16, __, __,  __,  __,  __,  __,  T18],
        /* Done        */ [__,  __,  __, __,  __,  __,  __,  __,  __ ],
        /* Abandoned   */ [__,  __,  __, __,  __,  __,  __,  __,  __ ],
    ],
];

/// Actors per row from requirements R3 (T18's FM is conditional; `mv` carries the human's quote).
fn row_actors(row: RowId) -> &'static [Role] {
    use Role::*;
    match row {
        RowId::T1 => &[H, FM, AG],
        RowId::T2 | RowId::T3 | RowId::T4 | RowId::T5 => &[H, FM],
        // R4-9: the coordinator (AS) moves Code Review -> next stage; RV only records.
        RowId::T6 | RowId::T7 | RowId::T9 | RowId::T15 => &[AS, FM, H],
        RowId::T8 => &[RV, FM, H],
        RowId::T10 => &[QA, FM, H],
        // R2-11: the coordinator (AS) moves QA -> next stage on the same preconditions.
        RowId::T12 => &[QA, AS, FM, H],
        RowId::T11 => &[AS, FM],
        RowId::T13 | RowId::T16 | RowId::T17 | RowId::T18 | RowId::T19 => &[FM, H],
        RowId::T14 => &[SYS, FM],
    }
}

/// H inherits every FM permission (R4.3).
fn allowed(row: RowId, role: Role) -> bool {
    let actors = row_actors(row);
    actors.contains(&role) || (role == Role::H && actors.contains(&Role::FM))
}

const TYPES: [ItemType; 3] = [ItemType::Task, ItemType::Spec, ItemType::Spike];

#[test]
fn every_pair_every_role() {
    let board = VecBoard::default();
    let mut pairs = 0;
    for (ti, ty) in TYPES.into_iter().enumerate() {
        for (fi, from) in Status::ALL.into_iter().enumerate() {
            for (si, to) in Status::ALL.into_iter().enumerate() {
                pairs += 1;
                let expected = EXPECTED[ti][fi][si];
                for (role, actor) in role_pool() {
                    let mut item = fixture(ty, from);
                    if let Some(row) = expected {
                        prepare(row, &mut item);
                    }
                    let before = item.clone();
                    let start = matches!(expected, Some(RowId::T4 | RowId::T5));
                    let kind = if start {
                        CommandKind::Start(start_args())
                    } else {
                        mv(to)
                    };
                    let got = apply(&mut item, cmd("k1", kind), &actor, &ctx(&board));
                    let label = format!("{ty:?} {from:?} -> {to:?} by {role:?}");
                    match expected {
                        _ if from.is_terminal() => {
                            assert_eq!(got, Err(RuleError::ItemTerminal), "{label}");
                            assert_eq!(item, before, "{label}");
                        }
                        None => {
                            assert_eq!(
                                got,
                                Err(RuleError::InvalidTransition { ty, from, to }),
                                "{label}"
                            );
                            assert_eq!(item, before, "{label}");
                        }
                        Some(row) if allowed(row, role) => {
                            let applied = got.unwrap_or_else(|e| panic!("{label}: {e:?}"));
                            assert_eq!(item.status, to, "{label}");
                            assert_eq!(item.status_since, NOW, "{label}");
                            assert_eq!(applied.first_seq, 1, "{label}");
                            assert!(applied.count >= 1, "{label}");
                            assert_eq!(item.history.len(), usize::from(applied.count));
                        }
                        Some(_) => {
                            let action = if start {
                                Action::Start
                            } else {
                                Action::Move(to)
                            };
                            assert!(
                                matches!(got, Err(RuleError::ActorNotAllowed { action: a, .. }) if a == action),
                                "{label}: {got:?}"
                            );
                            assert_eq!(item, before, "{label}");
                        }
                    }
                }
            }
        }
    }
    assert_eq!(pairs, 243);
}

/// Retries of the move that made the item terminal (T14, T15, T18), per AM11: same key and
/// command replays, same key with another command conflicts, a new key is `ItemTerminal`.
#[test]
fn terminal_move_retries() {
    let board = VecBoard::default();
    let rows = [
        (RowId::T14, Status::Pr, Status::Done, SYS),
        (RowId::T15, Status::InProgress, Status::Done, as_()),
        (RowId::T18, Status::Draft, Status::Abandoned, H),
    ];
    for ty in TYPES {
        for (row, from, to, actor) in &rows {
            if !TRANSITIONS.iter().any(|r| r.id == *row && r.applies(ty)) {
                continue;
            }
            let label = format!("{ty:?} {row:?}");
            let mut item = fixture(ty, *from);
            prepare(*row, &mut item);
            let done = apply(&mut item, cmd("k1", mv(*to)), actor, &ctx(&board))
                .unwrap_or_else(|e| panic!("{label}: {e:?}"));
            let before = item.clone();
            let again = apply(&mut item, cmd("k1", mv(*to)), actor, &ctx(&board));
            assert_eq!(
                again,
                Ok(Applied {
                    replayed: true,
                    ..done
                }),
                "{label}"
            );
            assert_eq!(item, before, "{label}");
            let other = apply(&mut item, cmd("k1", mv(Status::Draft)), actor, &ctx(&board));
            assert_eq!(other, Err(RuleError::IdempotencyConflict), "{label}");
            assert_eq!(item, before, "{label}");
            for (role, a) in role_pool() {
                let fresh = apply(&mut item, cmd("k2", mv(*to)), &a, &ctx(&board));
                assert_eq!(fresh, Err(RuleError::ItemTerminal), "{label} by {role:?}");
                assert_eq!(item, before, "{label} by {role:?}");
            }
        }
    }
}

#[test]
fn one_off_never_enters_specifying() {
    let board = VecBoard::default();
    for from in Status::ALL {
        for (_, actor) in role_pool() {
            let mut item = fixture(ItemType::Task, from);
            let before = item.clone();
            let got = apply(
                &mut item,
                cmd("k1", mv(Status::Specifying)),
                &actor,
                &ctx(&board),
            );
            assert!(got.is_err(), "{from:?}");
            assert_eq!(item, before);
        }
    }
    let mut item = fixture(ItemType::Task, Status::Planned);
    apply(
        &mut item,
        cmd("k1", CommandKind::Start(start_args())),
        &H,
        &ctx(&board),
    )
    .unwrap();
    assert_eq!(item.status, Status::InProgress);
}

#[test]
fn creation_rows() {
    let board = VecBoard::default();
    for ty in TYPES {
        for status in Status::ALL {
            let row = match status {
                Status::Draft => Some(RowId::T1),
                Status::Planned => Some(RowId::T2),
                _ => None,
            };
            for (role, actor) in role_pool() {
                let got = create(
                    for_actor(create_args(ty, status), &actor),
                    key("c1"),
                    &actor,
                    &ctx(&board),
                );
                let label = format!("{ty:?} create {status:?} by {role:?}");
                // AS, RV and QA are plain agents before an item exists.
                let role = if matches!(role, Role::AS | Role::RV | Role::QA) {
                    Role::AG
                } else {
                    role
                };
                match row {
                    None => assert_eq!(
                        got.err(),
                        Some(RuleError::InvalidTransition {
                            ty,
                            from: status,
                            to: status
                        }),
                        "{label}"
                    ),
                    Some(r) if allowed(r, role) => {
                        let item = got.unwrap_or_else(|e| panic!("{label}: {e:?}"));
                        assert_eq!(item.status, status);
                        assert_eq!(item.ty, ty);
                        assert_eq!(item.history.len(), 1);
                        assert_eq!(item.history.as_slice()[0].seq, 1);
                        assert_eq!(item.human_go, status == Status::Planned);
                    }
                    Some(_) => assert!(
                        matches!(
                            got,
                            Err(RuleError::ActorNotAllowed {
                                action: Action::Create,
                                ..
                            })
                        ),
                        "{label}: {got:?}"
                    ),
                }
            }
        }
    }
}

#[test]
fn spec_defaults_auto_approve_all_and_auto_merge_off() {
    let board = VecBoard::default();
    let item = create(
        create_args(ItemType::Spec, Status::Draft),
        key("c1"),
        &H,
        &ctx(&board),
    )
    .unwrap();
    // auto-approve-default R1.1: unset, resolving to all three under the initial default On.
    assert_eq!(item.auto_approve, None);
    assert_eq!(item.auto_approve_resolved(true), pernix_model::DocSet::ALL);
    assert_eq!(item.auto_merge, None);
    assert!(item.docs.is_some());
    let one = create(
        create_args(ItemType::Task, Status::Draft),
        key("c1"),
        &H,
        &ctx(&board),
    )
    .unwrap();
    // R3.1: a Task holds its test-cases slot from create.
    assert_eq!(one.docs, Some(Box::default()));
    assert_eq!(one.auto_approve, None);
    assert_eq!(
        one.id,
        pernix_model::ItemId::from_raw([0x10, 0x11, 0x12, 0x13, 0x14])
    );
}

#[test]
fn create_rejects_colliding_id_and_short_entropy() {
    let mut board = VecBoard::default();
    let mut taken = fixture(ItemType::Task, Status::Draft);
    taken.id = pernix_model::ItemId::from_raw([0x10, 0x11, 0x12, 0x13, 0x14]);
    board.put(&taken);
    let got = create(
        create_args(ItemType::Task, Status::Draft),
        key("c1"),
        &H,
        &ctx(&board),
    );
    assert_eq!(got.err(), Some(RuleError::IdCollision));
    let short = pernix_rules::Ctx {
        entropy: &[1, 2, 3],
        ..ctx(&board)
    };
    let got = create(
        create_args(ItemType::Task, Status::Draft),
        key("c1"),
        &H,
        &short,
    );
    assert_eq!(got.err(), Some(RuleError::EntropyExhausted));
}

#[test]
fn human_assignee_blocks_agent_as_moves() {
    let board = VecBoard::default();
    let mut item = fixture(ItemType::Task, Status::InProgress);
    item.assignee = pernix_model::Assignee::Human;
    let before = item.clone();
    let got = apply(
        &mut item,
        cmd("k1", mv(Status::CodeReview)),
        &as_(),
        &ctx(&board),
    );
    assert!(
        matches!(got, Err(RuleError::ActorNotAllowed { role: Role::AG, .. })),
        "{got:?}"
    );
    assert_eq!(item, before);
}

#[test]
fn moves_query_matches_apply() {
    let board = VecBoard::default();
    for ty in TYPES {
        for from in Status::ALL {
            for (role, actor) in role_pool() {
                let item = fixture(ty, from);
                let opts = pernix_rules::moves(&item, &actor, &board, CAP);
                for opt in opts {
                    let mut probe = item.clone();
                    let kind = if matches!(
                        pernix_rules::TRANSITIONS
                            .iter()
                            .find(|r| r.from.contains(from)
                                && r.applies(ty)
                                && r.target(from, item.skips) == Some(opt.to))
                            .map(|r| r.id),
                        Some(RowId::T4 | RowId::T5)
                    ) {
                        CommandKind::Start(start_args())
                    } else {
                        mv(opt.to)
                    };
                    let got = apply(&mut probe, cmd("k1", kind), &actor, &ctx(&board));
                    let label = format!("{ty:?} {from:?} -> {:?} by {role:?}", opt.to);
                    match opt.verdict {
                        pernix_rules::MoveVerdict::Allowed { .. } => {
                            assert!(got.is_ok(), "{label}: {got:?}")
                        }
                        pernix_rules::MoveVerdict::Rejected { error, .. } => {
                            assert_eq!(got, Err(error), "{label}");
                            assert_eq!(probe, item, "{label}");
                        }
                        pernix_rules::MoveVerdict::Unreachable => {
                            assert!(got.is_err(), "{label}");
                            assert_eq!(probe, item, "{label}");
                        }
                    }
                }
            }
        }
    }
}

mod create_with_deps_and_skips {
    use super::*;
    use pernix_model::{
        Actor, CreateItem, Dependency, Item, ItemId, NewDependency, Op, Skips, Stage, TextError,
        TextField, Until,
    };

    fn board() -> VecBoard {
        let mut b = VecBoard::default();
        b.add(2, Status::Planned);
        b.add(3, Status::InProgress);
        b.add(4, Status::Done);
        b.add(5, Status::Abandoned);
        b
    }

    fn dep(n: u8, until: Until) -> NewDependency {
        NewDependency {
            target: id(n),
            until,
        }
    }

    fn args(deps: &[NewDependency], skips: Option<Skips>, reason: Option<&str>) -> CreateItem {
        CreateItem {
            deps: Some(deps.into()),
            skips,
            skips_reason: reason.map(Into::into),
            ..create_args(ItemType::Task, Status::Draft)
        }
    }

    fn ops(item: &Item) -> Vec<Op> {
        item.history
            .as_slice()
            .iter()
            .map(|e| e.op.clone())
            .collect()
    }

    fn edge(n: u8, until: Until) -> Dependency {
        Dependency {
            target: id(n),
            until,
            added_at: NOW,
        }
    }

    fn refuse(cmd: CreateItem, actor: &Actor) -> RuleError {
        let b = board();
        create(cmd, key("c1"), actor, &ctx(&b)).expect_err("refused")
    }

    #[test]
    fn success_appends_group_in_input_order() {
        let b = board();
        let skips = Skips::NONE.with(Stage::CodeReview);
        let cmd = args(
            &[dep(3, Until::Merge), dep(2, Until::Start)],
            Some(skips),
            Some("small fix"),
        );
        let fp = pernix_rules::fingerprint(&cmd);
        let item = create(cmd, key("c1"), &H, &ctx(&b)).unwrap();
        assert_eq!(item.id, ItemId::from_raw([0x10, 0x11, 0x12, 0x13, 0x14]));
        assert_eq!(item.deps, [edge(3, Until::Merge), edge(2, Until::Start)]);
        assert_eq!(item.skips, skips);
        assert!(matches!(ops(&item)[0], Op::Created { .. }));
        assert_eq!(
            ops(&item)[1..],
            [
                Op::DependencyAdded(edge(3, Until::Merge)),
                Op::DependencyAdded(edge(2, Until::Start)),
                Op::Skips {
                    from: Skips::NONE,
                    to: skips,
                    reason: "small fix".into(),
                },
            ]
        );
        assert!(
            item.history
                .as_slice()
                .iter()
                .all(|e| e.key == key("c1") && e.fingerprint == fp && e.at == NOW)
        );
    }

    #[test]
    fn absent_or_empty_behaves_as_today() {
        let b = board();
        for cmd in [
            create_args(ItemType::Task, Status::Draft),
            args(&[], Some(Skips::NONE), None),
        ] {
            let item = create(cmd, key("c1"), &H, &ctx(&b)).unwrap();
            assert_eq!(item.history.as_slice().len(), 1);
            assert!(item.deps.is_empty());
            assert_eq!(item.skips, Skips::NONE);
        }
    }

    #[test]
    fn terminal_targets_follow_add_dependency() {
        // `add-dependency` accepts Done (resolved) and Abandoned (unresolved, D8) targets.
        let b = board();
        let cmd = args(&[dep(4, Until::Start), dep(5, Until::Merge)], None, None);
        let item = create(cmd, key("c1"), &H, &ctx(&b)).unwrap();
        assert_eq!(item.deps, [edge(4, Until::Start), edge(5, Until::Merge)]);
    }

    #[test]
    fn duplicate_target_is_a_second_add() {
        // Same as a second `add-dependency` on a Draft item: the later edge replaces the first.
        let b = board();
        let cmd = args(&[dep(2, Until::Start), dep(2, Until::Merge)], None, None);
        let item = create(cmd, key("c1"), &H, &ctx(&b)).unwrap();
        assert_eq!(item.deps, [edge(2, Until::Merge)]);
        assert_eq!(
            ops(&item)[1..],
            [
                Op::DependencyAdded(edge(2, Until::Start)),
                Op::DependencyRemoved(edge(2, Until::Start)),
                Op::DependencyAdded(edge(2, Until::Merge)),
            ]
        );
    }

    #[test]
    fn self_and_cycle_are_impossible() {
        // The new id is on no board, so naming it is an unknown target, and no edge on the
        // board can point back at the new item.
        let own = ItemId::from_raw([0x10, 0x11, 0x12, 0x13, 0x14]);
        let cmd = args(
            &[NewDependency {
                target: own,
                until: Until::Start,
            }],
            None,
            None,
        );
        assert_eq!(refuse(cmd, &H), RuleError::UnknownItem(own));
        let mut b = board();
        let mut back = fixture(ItemType::Task, Status::Planned);
        back.id = id(6);
        back.deps = vec![Dependency {
            target: own,
            until: Until::Start,
            added_at: NOW,
        }];
        b.put(&back);
        let cmd = args(&[dep(6, Until::Start)], None, None);
        assert!(create(cmd, key("c1"), &H, &ctx(&b)).is_ok());
    }

    #[test]
    fn zero_id_target_is_not_a_self_cycle() {
        // The provisional id before minting is all zeros; a real item with that id is a target
        // like any other, directly or through another item's edge.
        let mut b = board();
        let zero = b.add(0, Status::Planned);
        assert_eq!(zero.to_string(), "it_0000000000");
        let mut via = fixture(ItemType::Task, Status::Planned);
        via.id = id(6);
        via.deps = vec![Dependency {
            target: zero,
            until: Until::Start,
            added_at: NOW,
        }];
        b.put(&via);
        let cmd = args(&[dep(0, Until::Start), dep(6, Until::Merge)], None, None);
        let item = create(cmd, key("c1"), &H, &ctx(&b)).expect("created");
        assert_eq!(item.deps, [edge(0, Until::Start), edge(6, Until::Merge)]);
    }

    #[test]
    fn each_refusal_creates_nothing() {
        let reason = RuleError::Text(TextError::TooShort {
            field: TextField::Reason,
            min: 1,
        });
        let qa = Some(Skips::NONE.with(Stage::Pr));
        let cases: [(CreateItem, Actor, RuleError); 6] = [
            (
                args(&[dep(2, Until::Start), dep(9, Until::Start)], qa, Some("r")),
                H,
                RuleError::UnknownItem(id(9)),
            ),
            (args(&[dep(2, Until::Start)], qa, None), H, reason.clone()),
            (args(&[], qa, Some(" ")), H, reason),
            (
                for_actor(args(&[], qa, Some("r")), &fm()),
                fm(),
                RuleError::HumanOnly {
                    action: Action::SetSkips,
                },
            ),
            (
                args(&[dep(2, Until::Start)], None, None),
                ag(),
                RuleError::ActorNotAllowed {
                    role: Role::AG,
                    action: Action::AddDependency,
                },
            ),
            (
                args(&[], Some(Skips::ALL), Some("r")),
                ag(),
                RuleError::ActorNotAllowed {
                    role: Role::AG,
                    action: Action::SetSkips,
                },
            ),
        ];
        // `create` returns no item on error: nothing is minted or committed (R13.2).
        for (cmd, actor, want) in cases {
            assert_eq!(refuse(cmd, &actor), want);
        }
        // FM creates a Spike with deps: it skips every stage without a skips request (R1.4).
        let b = board();
        let ok = CreateItem {
            ty: ItemType::Spike,
            ..args(&[dep(2, Until::Start)], None, None)
        };
        let item = create(for_actor(ok, &fm()), key("c1"), &fm(), &ctx(&b)).unwrap();
        assert_eq!(item.skips, Skips::ALL);
    }
}

/// R1.1, R1.2, R9.4: create without a value stores unset; with a value stores it, for both types.
#[test]
fn create_unset_or_explicit() {
    let board = VecBoard::default();
    for (ty, given, want) in [
        (ItemType::Spec, None, None),
        (ItemType::Spec, Some(true), Some(true)),
        (ItemType::Spec, Some(false), Some(false)),
        (ItemType::Task, None, None),
        (ItemType::Task, Some(true), Some(true)),
        (ItemType::Task, Some(false), Some(false)),
    ] {
        let mut c = create_args(ty, Status::Draft);
        c.auto_merge = given;
        let item = create(c, key("c1"), &H, &ctx(&board)).unwrap();
        assert_eq!(item.auto_merge, want, "{ty:?} {given:?}");
    }
}

/// D4, R9.4: an explicit value records `auto-merge` from unset right after `Created`, same key,
/// for both types.
#[test]
fn create_explicit_records_event() {
    use pernix_model::Op;
    let board = VecBoard::default();
    for ty in [ItemType::Spec, ItemType::Task] {
        for v in [true, false] {
            let mut c = create_args(ty, Status::Draft);
            c.auto_merge = Some(v);
            let item = create(c, key("c1"), &H, &ctx(&board)).unwrap();
            let h = item.history.as_slice();
            assert_eq!(h.len(), 2, "{ty:?}");
            assert!(matches!(h[0].op, Op::Created { .. }));
            assert_eq!(
                h[1].op,
                Op::AutoMerge {
                    from: None,
                    to: Some(v)
                }
            );
            assert_eq!((&h[1].key, h[1].fingerprint), (&h[0].key, h[0].fingerprint));
        }
        let item = create(create_args(ty, Status::Draft), key("c1"), &H, &ctx(&board)).unwrap();
        assert_eq!(item.history.len(), 1, "unset records nothing");
    }
}

/// auto-approve-default R1.1: no value stores unset (resolving to the default); an explicit set
/// or `[]` is stored as given; a Task likewise with test cases only (R3.6); a Spike stores `[]`.
#[test]
fn create_unset_or_explicit_auto_approve() {
    use pernix_model::{DocKind, DocSet};
    let board = VecBoard::default();
    let one = Some(DocSet::NONE.with(DocKind::Design));
    let tc = Some(DocSet::NONE.with(DocKind::TestCases));
    for (ty, given, want) in [
        (ItemType::Spec, None, None),
        (ItemType::Spec, Some(DocSet::NONE), Some(DocSet::NONE)),
        (ItemType::Spec, one, one),
        (ItemType::Spec, Some(DocSet::ALL), Some(DocSet::ALL)),
        (ItemType::Task, None, None),
        (ItemType::Task, Some(DocSet::NONE), Some(DocSet::NONE)),
        (ItemType::Task, tc, tc),
        (ItemType::Spike, None, Some(DocSet::NONE)),
    ] {
        let mut c = create_args(ty, Status::Draft);
        c.auto_approve = given;
        let item = create(c, key("c1"), &H, &ctx(&board)).unwrap();
        assert_eq!(item.auto_approve, want, "{ty:?} {given:?}");
    }
    let item = create(
        create_args(ItemType::Spec, Status::Draft),
        key("c1"),
        &H,
        &ctx(&board),
    )
    .unwrap();
    assert_eq!(item.auto_approve_resolved(true), DocSet::ALL);
    assert_eq!(item.auto_approve_resolved(false), DocSet::NONE);
    // R3.6: a Task's own set holds test cases only.
    for ty_set in [one, Some(DocSet::ALL)] {
        let mut c = create_args(ItemType::Task, Status::Draft);
        c.auto_approve = ty_set;
        assert!(matches!(
            create(c, key("c1"), &H, &ctx(&board)),
            Err(RuleError::DocNotAllowed { .. })
        ));
    }
    let task = create(
        create_args(ItemType::Task, Status::Draft),
        key("c1"),
        &H,
        &ctx(&board),
    )
    .unwrap();
    assert_eq!(Some(task.auto_approve_resolved(true)), tc);
}

/// auto-approve-default D4: an explicit Spec set records `auto-approve` from unset after
/// `Created` and after the Auto Merge event, same key.
#[test]
fn create_explicit_auto_approve_records_event() {
    use pernix_model::{DocKind, DocSet, Op};
    let board = VecBoard::default();
    for set in [DocSet::NONE, DocSet::NONE.with(DocKind::Tasks), DocSet::ALL] {
        let mut c = create_args(ItemType::Spec, Status::Draft);
        c.auto_approve = Some(set);
        c.auto_merge = Some(true);
        let item = create(c, key("c1"), &H, &ctx(&board)).unwrap();
        let h = item.history.as_slice();
        assert_eq!(h.len(), 3);
        assert!(matches!(h[0].op, Op::Created { .. }));
        assert!(matches!(h[1].op, Op::AutoMerge { .. }));
        assert_eq!(
            h[2].op,
            Op::AutoApprove {
                from: None,
                to: Some(set)
            }
        );
        assert_eq!((&h[2].key, h[2].fingerprint), (&h[0].key, h[0].fingerprint));
    }
    // R3.6: a Task's explicit set records the same event.
    let tc = DocSet::NONE.with(DocKind::TestCases);
    let mut one = create_args(ItemType::Task, Status::Draft);
    one.auto_approve = Some(tc);
    let item = create(one, key("c1"), &H, &ctx(&board)).unwrap();
    assert_eq!(
        item.history.as_slice()[1].op,
        Op::AutoApprove {
            from: None,
            to: Some(tc)
        }
    );
}

/// Explicit Auto values a Spec create may carry: (Auto Approve, Auto Merge, refused action).
fn explicit_values() -> Vec<(CreateValues, Action)> {
    use pernix_model::{DocKind, DocSet};
    vec![
        ((Some(DocSet::ALL), None), Action::SetAutoApprove),
        ((Some(DocSet::NONE), None), Action::SetAutoApprove),
        (
            (Some(DocSet::NONE.with(DocKind::Design)), None),
            Action::SetAutoApprove,
        ),
        ((None, Some(true)), Action::SetAutoMerge),
        ((None, Some(false)), Action::SetAutoMerge),
    ]
}

type CreateValues = (Option<pernix_model::DocSet>, Option<bool>);

fn create_with(
    ty: ItemType,
    status: Status,
    (aa, am): CreateValues,
    actor: &pernix_model::Actor,
    board: &VecBoard,
) -> Result<pernix_model::Item, RuleError> {
    let mut c = for_actor(create_args(ty, status), actor);
    c.auto_approve = aa;
    c.auto_merge = am;
    create(c, key("c1"), actor, &ctx(board))
}

/// R1.3, R13.1, R13.2: an explicit value on a Spec create is H only; an agent is refused
/// `HumanOnly`, System may not create at all; without values everyone allowed creates.
#[test]
fn create_explicit_values_human_only() {
    let board = VecBoard::default();
    for (values, action) in explicit_values() {
        let item = create_with(ItemType::Spec, Status::Draft, values, &H, &board).unwrap();
        assert_eq!((item.auto_approve, item.auto_merge), values, "H {values:?}");
        assert_eq!(
            create_with(ItemType::Spec, Status::Draft, values, &ag(), &board).err(),
            Some(RuleError::HumanOnly { action }),
            "AG {values:?}"
        );
        assert!(
            matches!(
                create_with(ItemType::Spec, Status::Draft, values, &SYS, &board),
                Err(RuleError::ActorNotAllowed {
                    action: Action::Create,
                    ..
                })
            ),
            "SYS {values:?}"
        );
        // A Task's explicit Auto Approve (test cases or none) and Auto Merge are H only and
        // stored, as for a Spec (R3.6, R9.4).
        if action == Action::SetAutoMerge || values.0 == Some(pernix_model::DocSet::NONE) {
            let one = create_with(ItemType::Task, Status::Draft, values, &H, &board).unwrap();
            assert_eq!((one.auto_approve, one.auto_merge), values);
            assert_eq!(
                create_with(ItemType::Task, Status::Draft, values, &ag(), &board).err(),
                Some(RuleError::HumanOnly { action }),
                "Task AG {values:?}"
            );
        }
    }
    for actor in [H, ag(), fm()] {
        let item = create_with(ItemType::Spec, Status::Draft, (None, None), &actor, &board)
            .unwrap_or_else(|e| panic!("{actor:?}: {e:?}"));
        assert_eq!((item.auto_approve, item.auto_merge), (None, None));
    }
}

/// D12: the foreman is non-H; an explicit value on a Spec create, Draft or Planned, is refused.
#[test]
fn fm_create_explicit_values_refused() {
    let board = VecBoard::default();
    for status in [Status::Draft, Status::Planned] {
        for (values, action) in explicit_values() {
            assert_eq!(
                create_with(ItemType::Spec, status, values, &fm(), &board).err(),
                Some(RuleError::HumanOnly { action }),
                "{status:?} {values:?}"
            );
        }
        // Both values at once: Auto Approve is checked first.
        let both = (Some(pernix_model::DocSet::ALL), Some(true));
        assert_eq!(
            create_with(ItemType::Spec, status, both, &fm(), &board).err(),
            Some(RuleError::HumanOnly {
                action: Action::SetAutoApprove
            })
        );
    }
}

/// D12: a foreman Spec create without either value succeeds and stores both unset.
#[test]
fn fm_create_without_values_stores_unset() {
    let board = VecBoard::default();
    for status in [Status::Draft, Status::Planned] {
        let item = create_with(ItemType::Spec, status, (None, None), &fm(), &board).unwrap();
        assert_eq!(item.auto_approve, None, "{status:?}");
        assert_eq!(item.auto_merge, None, "{status:?}");
        assert_eq!(item.history.len(), 1, "no Auto event");
    }
}

/// R6.2, R5: a Task with QA and its approved test cases walks the full board; the run names
/// the approved case ids.
#[test]
fn task_walk_with_test_cases() {
    use pernix_model::*;
    use pernix_rules::Ctx;

    let mut it = fixture(ItemType::Task, Status::Planned);
    assert_eq!((it.skips, it.docs.is_some()), (Skips::NONE, true));
    let b = VecBoard::of(&[&it]);
    // Fresh entropy per step keeps attachment ids distinct.
    let mut n = 0u8;
    let mut step = |it: &mut Item, kind: CommandKind, actor: &Actor| {
        n += 1;
        let e = [n; 5];
        let c = Ctx {
            now: NOW,
            entropy: &e,
            board: &b,
            cap: CAP,
            channel: Channel::Ui,
        };
        apply(it, cmd(&format!("w{n}"), kind), actor, &c)
    };
    let md = || NewAttachment {
        name: "r.md".into(),
        media: MediaType::Markdown,
        size: 10,
        hash: ContentHash([1; 32]),
        lines: Some(3),
    };
    let case = "TC1";

    // T5: FM starts the item with AS as assignee.
    step(&mut it, CommandKind::Start(start_args()), &fm()).unwrap();
    assert_eq!(it.status, Status::InProgress);
    let branch = CommandKind::RecordBranch {
        branch: "feat/one-off".into(),
    };
    step(&mut it, branch, &as_()).unwrap();
    step(&mut it, CommandKind::RecordPush { sha: sha(2) }, &as_()).unwrap();
    step(&mut it, mv(Status::CodeReview), &as_()).unwrap();
    assert_eq!(it.status, Status::CodeReview);

    // No RV exists before a report (RV = reviewer of the round), so FM tries T9.
    match step(&mut it, mv(Status::Qa), &fm()) {
        Err(RuleError::Preconditions(r)) => {
            assert_eq!(r.row, RowId::T9);
            assert!(r.failed.contains(Pre::ReportPresent), "{r:?}");
        }
        other => panic!("{other:?}"),
    }
    let review = CommandKind::RecordReview {
        report: md(),
        verdict: Verdict::Pass,
        head: Some(sha(2)),
        findings: None,
    };
    step(&mut it, review, &rv()).unwrap();
    // R4-9: the reviewer records, the coordinator moves on.
    assert!(matches!(
        step(&mut it, mv(Status::Qa), &rv()),
        Err(RuleError::ActorNotAllowed { .. })
    ));
    step(&mut it, mv(Status::Qa), &as_()).unwrap();
    assert_eq!(it.status, Status::Qa);

    let run = CommandKind::RecordRun {
        report: md(),
        head: sha(2),
        cases: Box::new([CaseResult {
            case: case.into(),
            outcome: CaseOutcome::Pass,
            waiver: None,
        }]),
    };
    step(&mut it, run, &qa()).unwrap();
    step(&mut it, mv(Status::Pr), &qa()).unwrap();
    assert_eq!(it.status, Status::Pr);

    step(&mut it, CommandKind::RecordMerged { sha: sha(2) }, &SYS).unwrap();
    let cleanup = CommandKind::RecordCleanup {
        fates: Box::new([WorktreeFate::Removed]),
    };
    step(&mut it, cleanup, &SYS).unwrap();
    let end = CommandKind::EndAssignment {
        reason: EndReason::Done,
        cause: None,
    };
    step(&mut it, end, &fm()).unwrap();
    step(&mut it, mv(Status::Done), &fm()).unwrap();
    assert_eq!(
        (it.status, it.outcome, it.docs.is_some()),
        (Status::Done, Some(Outcome::Merged), true)
    );
}
