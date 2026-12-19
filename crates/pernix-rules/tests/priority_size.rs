//! Priority, size and category (it_f18cf41106): size per type, category on any type, and the
//! human's priority (R1.4, R2.3, R3, R4).

mod support;

use pernix_model::*;
use pernix_rules::{apply, create};
use support::*;

const TYPES: [ItemType; 3] = [ItemType::Task, ItemType::Spec, ItemType::Spike];
const SIZES: [Size; 4] = [Size::Tiny, Size::Small, Size::Medium, Size::Large];

/// Creates an item from `create_args` with `edit` applied, by `actor`.
fn create_with(
    ty: ItemType,
    status: Status,
    edit: impl FnOnce(&mut CreateItem),
    actor: &Actor,
) -> Result<Item, RuleError> {
    let b = VecBoard::default();
    let mut c = create_args(ty, status);
    edit(&mut c);
    create(c, key("c1"), actor, &ctx(&b))
}

/// Applies `kind` to `item`; a refusal leaves it equal (R1.4, R4.2).
fn edit(item: &mut Item, kind: CommandKind, actor: &Actor) -> Result<(), RuleError> {
    let b = VecBoard::of(&[&*item]);
    let before = item.clone();
    let k = format!("k{}", item.history.len());
    let r = apply(item, cmd(&k, kind), actor, &ctx(&b)).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

/// The size a retype to `to` gives, with `given` and the item's resolved size `from_size`.
fn retyped(to: ItemType, given: Option<Size>, from_size: Option<Size>) -> Option<Size> {
    match to {
        ItemType::Task => Some(given.unwrap_or(Size::Tiny)),
        _ => given.or(from_size),
    }
}

#[test]
fn size_table() {
    for ty in TYPES {
        for size in SIZES {
            let allowed = ty.sizes().contains(&size);
            // Create, by H.
            match create_with(ty, Status::Draft, |c| c.size = Some(size), &H) {
                Ok(item) => {
                    assert!(allowed, "{ty:?} {size:?}");
                    let want = if ty == ItemType::Task {
                        Size::Tiny
                    } else {
                        size
                    };
                    assert_eq!(item.size, Some(want), "{ty:?} {size:?}");
                }
                Err(e) => {
                    assert!(!allowed, "{ty:?} {size:?}");
                    assert_eq!(e, RuleError::SizeNotAllowed { ty }, "{ty:?} {size:?}");
                }
            }
            // Edit, by H: refused sizes leave the item equal (edit() asserts that).
            let mut i = fixture(ty, Status::Draft);
            let r = edit(&mut i, CommandKind::EditSize { size }, &H);
            if allowed {
                assert_eq!(r, Ok(()), "{ty:?} {size:?}");
                assert_eq!(i.size, Some(size), "{ty:?} {size:?}");
            } else {
                assert_eq!(r, Err(RuleError::SizeNotAllowed { ty }), "{ty:?} {size:?}");
            }
        }
    }
    // Create without a size: a Task is Tiny, a Spec or Spike keeps none (human).
    let task = create_with(ItemType::Task, Status::Draft, |_| {}, &H).unwrap();
    assert_eq!(task.size, Some(Size::Tiny));
    let spec = create_with(ItemType::Spec, Status::Draft, |_| {}, &H).unwrap();
    assert_eq!(spec.size, None);
    // Foreman: a Spec or Spike without a size is refused, a Task is not (R3.3).
    for ty in [ItemType::Spec, ItemType::Spike] {
        assert_eq!(
            create_with(
                ty,
                Status::Draft,
                |c| c.category = Some(Category::Feature),
                &fm()
            )
            .err(),
            Some(RuleError::SizeNotAllowed { ty })
        );
    }
    let fm_task = create_with(
        ItemType::Task,
        Status::Draft,
        |c| c.category = Some(Category::Feature),
        &fm(),
    )
    .unwrap();
    assert_eq!(fm_task.size, Some(Size::Tiny));
    // Retype: each target with and without a given size, from each type and stored size.
    for from in TYPES {
        for to in TYPES {
            for stored in [None, Some(Size::Tiny), Some(Size::Small), Some(Size::Large)] {
                for given in [None, Some(Size::Tiny), Some(Size::Small)] {
                    let mut i = fixture(from, Status::Draft);
                    i.size = stored;
                    let from_size = i.size_resolved();
                    let want = retyped(to, given, from_size);
                    let r = edit(
                        &mut i,
                        CommandKind::EditType {
                            ty: to,
                            size: given,
                        },
                        &H,
                    );
                    let label = format!("{from:?} {stored:?} -> {to:?} {given:?}");
                    if want.is_some_and(|s| !to.sizes().contains(&s)) {
                        assert_eq!(r, Err(RuleError::SizeNotAllowed { ty: to }), "{label}");
                    } else {
                        assert_eq!(r, Ok(()), "{label}");
                        assert_eq!(i.ty, to, "{label}");
                        assert_eq!(i.size_resolved(), want, "{label}");
                    }
                }
            }
        }
    }
    // R4.2: a Task or tiny Spike to Spec without a size is refused; a given Small is kept.
    let mut task = fixture(ItemType::Task, Status::Planned);
    let no_size = CommandKind::EditType {
        ty: ItemType::Spec,
        size: None,
    };
    assert_eq!(
        edit(&mut task, no_size, &H),
        Err(RuleError::SizeNotAllowed { ty: ItemType::Spec })
    );
    let small = CommandKind::EditType {
        ty: ItemType::Spec,
        size: Some(Size::Small),
    };
    edit(&mut task, small, &H).unwrap();
    assert_eq!(task.size, Some(Size::Small));
}

#[test]
fn category_rules() {
    let ag = ag();
    for ty in TYPES {
        let size = (ty != ItemType::Task).then_some(Size::Small);
        // Foreman create without a category is refused, on every type (R3.6).
        assert_eq!(
            create_with(ty, Status::Draft, |c| c.size = size, &fm()).err(),
            Some(RuleError::CategoryRequired),
            "{ty:?}"
        );
        // Human and other agents need none; only H gives a size.
        let h = create_with(ty, Status::Draft, |c| c.size = size, &H).unwrap();
        let a = create_with(ty, Status::Draft, |_| {}, &ag).unwrap();
        assert_eq!((h.category, a.category), (None, None), "{ty:?}");
    }
    // Retype keeps the category, set or unset (R4.4, R4.6).
    for category in [None, Some(Category::Chore)] {
        let mut i = fixture(ItemType::Spec, Status::Planned);
        i.category = category;
        edit(
            &mut i,
            CommandKind::EditType {
                ty: ItemType::Task,
                size: None,
            },
            &H,
        )
        .unwrap();
        assert_eq!(i.category, category);
        assert!(
            !i.history
                .as_slice()
                .iter()
                .any(|e| matches!(e.op, Op::Category { .. }))
        );
    }
    // The foreman changes a category the human set: no quote, and one event (R1.7).
    let mut i = create_with(
        ItemType::Task,
        Status::Draft,
        |c| c.category = Some(Category::Feature),
        &H,
    )
    .unwrap();
    edit(
        &mut i,
        CommandKind::EditCategory {
            category: Category::Bug,
        },
        &fm(),
    )
    .unwrap();
    assert_eq!(i.category, Some(Category::Bug));
    assert_eq!(
        *i.history.as_slice().last().map(|e| &e.op).unwrap(),
        Op::Category {
            from: Some(Category::Feature),
            to: Category::Bug,
        }
    );
    // Other agents may not change it (R2.1).
    assert_eq!(
        edit(
            &mut i,
            CommandKind::EditCategory {
                category: Category::Nfr,
            },
            &ag,
        ),
        Err(RuleError::ActorNotAllowed {
            role: Role::AG,
            action: Action::EditCategory,
        })
    );
}

#[test]
fn human_set_priority() {
    let ag = ag();
    // Default on create: Medium, no event, not human-set (R3.1).
    let i = create_with(ItemType::Task, Status::Draft, |_| {}, &H).unwrap();
    assert_eq!(i.priority, Some(Priority::Medium));
    assert!(!i.priority_human_set());
    assert!(
        !i.history
            .as_slice()
            .iter()
            .any(|e| matches!(e.op, Op::Priority { .. }))
    );
    // Given on create by H: one event, human-set (R2.3).
    let i = create_with(
        ItemType::Task,
        Status::Draft,
        |c| c.priority = Some(Priority::High),
        &H,
    )
    .unwrap();
    assert_eq!(
        *i.history.as_slice().last().map(|e| &e.op).unwrap(),
        Op::Priority {
            from: None,
            to: Priority::High,
            quote: None,
        }
    );
    assert!(i.priority_human_set());
    // The foreman's create priority has no quote, so it is not human-set.
    let i = create_with(
        ItemType::Task,
        Status::Draft,
        |c| {
            c.priority = Some(Priority::Low);
            c.category = Some(Category::Bug);
        },
        &fm(),
    )
    .unwrap();
    assert!(!i.priority_human_set());
    // The foreman's create --quote never reaches the priority event (R2.3).
    let i = create_with(
        ItemType::Task,
        Status::Draft,
        |c| {
            c.quote = Some("ship it".into());
            c.category = Some(Category::Bug);
        },
        &fm(),
    )
    .unwrap();
    assert_eq!(i.priority, Some(Priority::Medium));
    assert!(!i.priority_human_set());
    // Edit: H sets High; the foreman's change without quote is refused, also to the same value.
    let mut i = fixture(ItemType::Task, Status::Draft);
    i.priority = Some(Priority::Medium);
    edit(
        &mut i,
        CommandKind::EditPriority {
            priority: Priority::High,
            quote: None,
        },
        &H,
    )
    .unwrap();
    assert!(i.priority_human_set());
    for to in [Priority::Low, Priority::High] {
        assert_eq!(
            edit(
                &mut i,
                CommandKind::EditPriority {
                    priority: to,
                    quote: None,
                },
                &fm(),
            ),
            Err(RuleError::HumanWordRequired),
            "{to:?}"
        );
    }
    // The foreman with the human's quote may set the same value: one event with the quote,
    // which makes it human-set again.
    edit(
        &mut i,
        CommandKind::EditPriority {
            priority: Priority::High,
            quote: Some("ship it".into()),
        },
        &fm(),
    )
    .unwrap();
    assert_eq!(
        *i.history.as_slice().last().map(|e| &e.op).unwrap(),
        Op::Priority {
            from: Some(Priority::High),
            to: Priority::High,
            quote: Some("ship it".into()),
        }
    );
    assert!(i.priority_human_set());
    // Other agents never change priority (R2.1).
    assert_eq!(
        edit(
            &mut i,
            CommandKind::EditPriority {
                priority: Priority::Low,
                quote: Some("x".into()),
            },
            &ag,
        ),
        Err(RuleError::ActorNotAllowed {
            role: Role::AG,
            action: Action::EditPriority,
        })
    );
    // Two-sided history: the human's High won the merge, the agent's Low line came last but
    // lost. The newest line for the stored value is the human's (R2.3).
    let mut i = fixture(ItemType::Task, Status::Draft);
    i.priority = Some(Priority::High);
    let fp = 0;
    i.history.append(
        Millis(10),
        ActorRef::Human,
        Channel::Unknown,
        key("h1"),
        fp,
        Op::Priority {
            from: Some(Priority::Medium),
            to: Priority::High,
            quote: None,
        },
    );
    i.history.append(
        Millis(20),
        ActorRef::Agent(0),
        Channel::Unknown,
        key("a1"),
        fp,
        Op::Priority {
            from: Some(Priority::High),
            to: Priority::Low,
            quote: None,
        },
    );
    assert!(i.priority_human_set());
    assert_eq!(
        edit(
            &mut i,
            CommandKind::EditPriority {
                priority: Priority::Urgent,
                quote: None,
            },
            &fm(),
        ),
        Err(RuleError::HumanWordRequired)
    );
    // Merge: the human's High is the newer line by time, but an older unquoted foreman High
    // line comes after it in the file. The newest is the human's, so the foreman is refused.
    let mut i = fixture(ItemType::Task, Status::Draft);
    i.priority = Some(Priority::High);
    i.history.append(
        Millis(20),
        ActorRef::Human,
        Channel::Unknown,
        key("h2"),
        fp,
        Op::Priority {
            from: Some(Priority::Medium),
            to: Priority::High,
            quote: None,
        },
    );
    i.history.append(
        Millis(10),
        ActorRef::Agent(0),
        Channel::Unknown,
        key("a2"),
        fp,
        Op::Priority {
            from: Some(Priority::Medium),
            to: Priority::High,
            quote: None,
        },
    );
    assert!(i.priority_human_set());
    assert_eq!(
        edit(
            &mut i,
            CommandKind::EditPriority {
                priority: Priority::High,
                quote: None,
            },
            &fm(),
        ),
        Err(RuleError::HumanWordRequired)
    );
}
