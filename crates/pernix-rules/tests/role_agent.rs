//! Agent per built-in role (it_59e90fcbf6): rights, the human's word, the order of levels, the
//! Coordinator's entry in the Planned and start checks, and the one-start choice in history.

mod support;

use pernix_model::role_agent::ROLE_AGENT_WRITES;
use pernix_model::*;
use pernix_rules::role_agent::{check_role_start, chosen, next_coordinator};
use pernix_rules::{Board as _, apply, create};
use support::*;

fn entry(agent: &str, model: Option<&str>) -> RoleAgent {
    RoleAgent {
        agent: AgentName::new(agent).unwrap(),
        model: model.and_then(ModelName::new),
        effort: None,
    }
}

fn set(role: AgentRole, e: Option<RoleAgent>, quote: Option<&str>) -> CommandKind {
    CommandKind::SetRoleAgent {
        role,
        entry: e,
        quote: quote.map(Into::into),
        once: false,
    }
}

fn run(item: &mut Item, kind: CommandKind, actor: &Actor, b: &VecBoard) -> Result<(), RuleError> {
    let before = item.clone();
    let k = format!("k{}", item.history.len());
    let r = apply(item, cmd(&k, kind), actor, &ctx(b)).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before, "a refusal changes nothing");
    }
    r
}

fn last_change(item: &Item) -> &RoleAgentChange {
    match &item.history.as_slice().last().unwrap().op {
        Op::RoleAgent(c) => c,
        other => panic!("{other:?}"),
    }
}

#[test]
fn who_sets_a_role_below_the_coordinator() {
    let b = VecBoard::default();
    for (role, actor) in role_pool() {
        let mut i = fixture(ItemType::Task, Status::InProgress);
        let r = run(
            &mut i,
            set(AgentRole::Qa, Some(entry("opencode", None)), None),
            &actor,
            &b,
        );
        match role {
            Role::H | Role::FM | Role::AS => assert_eq!(r, Ok(()), "{role:?}"),
            _ => assert!(
                matches!(
                    r,
                    Err(RuleError::ActorNotAllowed {
                        action: Action::SetRoleAgent,
                        ..
                    })
                ),
                "{role:?}: {r:?}"
            ),
        }
    }
}

#[test]
fn merged_history_keeps_the_humans_newer_entry_on_top() {
    // Two clones: the human's Architect line is newer by time, the merge appends the foreman's
    // older line after it. The foreman's change without a quote is refused.
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let set_by = |to: &str| {
        Op::RoleAgent(Box::new(RoleAgentChange {
            role: AgentRole::Architect,
            from: None,
            to: Some(entry(to, None)),
            quote: None,
            once: false,
        }))
    };
    i.history.append(
        Millis(20),
        ActorRef::Human,
        Channel::Unknown,
        key("h2"),
        0,
        set_by("opencode"),
    );
    i.history.append(
        Millis(10),
        ActorRef::Agent(0),
        Channel::Unknown,
        key("a2"),
        0,
        set_by("claude"),
    );
    assert!(role_agent::human_set(&i, AgentRole::Architect));
    assert_eq!(
        run(
            &mut i,
            set(AgentRole::Architect, Some(entry("claude", None)), None),
            &fm(),
            &b
        ),
        Err(RuleError::HumanWordRequired)
    );
}

#[test]
fn merged_coordinator_line_that_lost_the_merge_does_not_hide_the_humans_entry() {
    // Clone A: the human sets the Coordinator's agent at t=20, then edits the title. Clone B: the
    // foreman sets another agent at t=25. The merge keeps A's item.md, so the human's entry is
    // the current one. The foreman's newer line by time is not, and must not hide the human's.
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Spec, Status::Planned);
    let model_change = |agent: &str, model: Option<&str>| {
        Op::AgentModel(Box::new(AgentModelChange {
            from: (None, None),
            to: (AgentName::new(agent), model.and_then(ModelName::new)),
        }))
    };
    i.history.append(
        Millis(20),
        ActorRef::Human,
        Channel::Unknown,
        key("h2"),
        0,
        model_change("claude", Some("opus-5.5")),
    );
    i.history.append(
        Millis(25),
        ActorRef::Agent(0),
        Channel::Unknown,
        key("a2"),
        0,
        model_change("opencode", None),
    );
    assert!(role_agent::human_set(&i, AgentRole::Coordinator));
    assert_eq!(
        run(
            &mut i,
            set(AgentRole::Coordinator, Some(entry("opencode", None)), None),
            &fm(),
            &b
        ),
        Err(RuleError::HumanWordRequired)
    );
}

#[test]
fn coordinator_never_sets_itself_and_its_entry_locks_after_planning() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let e = Some(entry("opencode", None));
    assert_eq!(
        run(&mut i, set(AgentRole::Coordinator, e, None), &H, &b),
        Err(RuleError::FieldLocked {
            field: Field::Agent,
            status: Status::InProgress
        })
    );
    // The Coordinator of a planned item does not exist yet; AS of an active one is refused above.
    let mut i = fixture(ItemType::Task, Status::Planned);
    assert!(matches!(
        run(&mut i, set(AgentRole::Coordinator, e, None), &as_(), &b),
        Err(RuleError::ActorNotAllowed { .. })
    ));
}

#[test]
fn human_set_entry_needs_the_human_word() {
    let b = VecBoard::default();
    // The fixture's agent, model and effort are the human's (created by H).
    let mut i = fixture(ItemType::Spec, Status::Planned);
    let e = Some(entry("opencode", Some("openai/gpt-6")));
    assert_eq!(
        run(&mut i, set(AgentRole::Coordinator, e, None), &fm(), &b),
        Err(RuleError::HumanWordRequired)
    );
    // `item edit` takes no quote for the agent: checked only once the commands that take one are on.
    let want = if ROLE_AGENT_WRITES {
        Err(RuleError::HumanWordRequired)
    } else {
        Ok(())
    };
    let effort = Some(Effort::Low);
    let model = CommandKind::EditAgentModel {
        agent: i.agent,
        model: ModelName::new("sonnet-5.5"),
        effort: None,
    };
    for kind in [CommandKind::EditEffort { effort }, model] {
        assert_eq!(run(&mut i.clone(), kind, &fm(), &b), want);
    }
    assert_eq!(
        run(
            &mut i,
            set(AgentRole::Coordinator, e, Some("use opencode")),
            &fm(),
            &b
        ),
        Ok(())
    );
    // One unit: the item's fields take the entry, effort included.
    assert_eq!(
        (i.agent, i.model, i.effort),
        (e.map(|e| e.agent), e.and_then(|e| e.model), None)
    );
    let c = last_change(&i);
    assert_eq!(c.quote.as_deref(), Some("use opencode"));
    assert!(!c.once);
    assert_eq!(c.from.unwrap().agent.as_str(), "claude");
    // Set by the foreman now: no quote needed for the next change.
    assert_eq!(
        run(&mut i, set(AgentRole::Coordinator, None, None), &fm(), &b),
        Ok(())
    );

    // A lower role the human set: the foreman and the Coordinator need the quote.
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let q = Some(entry("opencode", None));
    run(&mut i, set(AgentRole::Architect, q, None), &H, &b).unwrap();
    for actor in [fm(), as_()] {
        assert_eq!(
            run(
                &mut i.clone(),
                set(AgentRole::Architect, None, None),
                &actor,
                &b
            ),
            Err(RuleError::HumanWordRequired)
        );
        assert_eq!(
            run(
                &mut i.clone(),
                set(AgentRole::Architect, None, Some("drop it")),
                &actor,
                &b
            ),
            Ok(())
        );
    }
    // Another role is not the human's.
    assert_eq!(run(&mut i, set(AgentRole::Qa, q, None), &as_(), &b), Ok(()));
    // A blank quote is no quote.
    assert!(matches!(
        run(
            &mut i,
            set(AgentRole::Architect, None, Some(" ")),
            &fm(),
            &b
        ),
        Err(RuleError::Text(_))
    ));
}

#[test]
fn unknown_agent_refused_model_not_checked() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::InProgress);
    assert!(matches!(
        run(
            &mut i,
            set(AgentRole::Qa, Some(entry("nope", None)), None),
            &H,
            &b
        ),
        Err(RuleError::Preconditions(_))
    ));
    // `opus` is not in Orca's list: the role launch takes it as given.
    assert_eq!(
        run(
            &mut i,
            set(AgentRole::Qa, Some(entry("claude", Some("opus"))), None),
            &H,
            &b
        ),
        Ok(())
    );
}

/// Red before: accepted here, then refused by every start while Orca's list is fresh. The default
/// keeps `opus`: `planned_and_start_take_the_chosen_coordinator`.
#[test]
fn coordinator_entry_that_cannot_start_is_refused_when_set() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::Planned);
    let unlisted_effort = RoleAgent {
        effort: Effort::parse("ultra"),
        ..entry("claude", Some("opus-5.5"))
    };
    for e in [
        entry("claude", Some("opus")),
        entry("claude", None),
        unlisted_effort,
    ] {
        let r = run(&mut i, set(AgentRole::Coordinator, Some(e), None), &H, &b);
        let Err(RuleError::Preconditions(p)) = r else {
            panic!("{e:?}: {r:?}")
        };
        assert_eq!((p.row, p.primary), (RowId::T5, PreFailure::ModelMissing));
    }
}

/// `pernix role start`: the item's Coordinator only, the four roles below it only, and another
/// agent for one start with the human's word when the human set the role's own. Never on a closed
/// item, never on a Spike, which has no Coordinator, and on a Task `qa` only.
#[test]
fn role_start_rights() {
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let may = |i: &Item, role, once: Option<&OnceAgent>, actor: &Actor, b: &VecBoard| {
        check_role_start(i, role, once, actor, b.matrix())
    };
    for (role, actor) in role_pool() {
        let r = may(&i, AgentRole::Qa, None, &actor, &b);
        match role {
            Role::AS => assert_eq!(r, Ok(())),
            _ => assert!(
                matches!(
                    r,
                    Err(RuleError::ActorNotAllowed {
                        action: Action::Start,
                        ..
                    })
                ),
                "{role:?}: {r:?}"
            ),
        }
    }
    assert!(may(&i, AgentRole::Coordinator, None, &as_(), &b).is_err());
    assert_eq!(
        may(&i, AgentRole::Product, None, &as_(), &b),
        Err(RuleError::DocNotAllowed {
            doc: DocKind::Requirements
        })
    );
    for status in [Status::Done, Status::Abandoned] {
        let closed = fixture(ItemType::Task, status);
        let r = may(&closed, AgentRole::Qa, None, &as_(), &b);
        assert_eq!(r, Err(RuleError::ItemTerminal));
    }
    let spike = fixture(ItemType::Spike, Status::InProgress);
    assert!(matches!(
        may(&spike, AgentRole::Product, None, &as_(), &b),
        Err(RuleError::ActorNotAllowed { .. })
    ));

    let own = entry("claude", None);
    run(&mut i, set(AgentRole::Qa, Some(own), None), &H, &b).unwrap();
    let once = |agent, quote: Option<&str>| OnceAgent {
        entry: entry(agent, None),
        quote: quote.map(Into::into),
    };
    let qa = |o: OnceAgent| may(&i, AgentRole::Qa, Some(&o), &as_(), &b);
    assert_eq!(
        qa(once("opencode", None)),
        Err(RuleError::HumanWordRequired)
    );
    assert_eq!(qa(once("opencode", Some("use opencode"))), Ok(()));
    assert!(matches!(
        qa(once("nope", Some("use nope"))),
        Err(RuleError::Preconditions(_))
    ));

    // Its history line: the same rights, and the role's own entry stays.
    let line = |role, quote: Option<&str>| CommandKind::SetRoleAgent {
        role,
        entry: Some(entry("opencode", None)),
        quote: quote.map(Into::into),
        once: true,
    };
    assert_eq!(
        run(&mut i, line(AgentRole::Qa, None), &as_(), &b),
        Err(RuleError::HumanWordRequired)
    );
    for (role, actor) in [(AgentRole::Qa, fm()), (AgentRole::Coordinator, as_())] {
        assert!(matches!(
            run(&mut i, line(role, Some("q")), &actor, &b),
            Err(RuleError::ActorNotAllowed { .. })
        ));
    }
    let mut none = line(AgentRole::Qa, Some("q"));
    if let CommandKind::SetRoleAgent { entry, .. } = &mut none {
        *entry = None;
    }
    assert!(matches!(
        run(&mut i, none, &as_(), &b),
        Err(RuleError::Preconditions(_))
    ));
    let said = line(AgentRole::Qa, Some("use opencode"));
    assert_eq!(run(&mut i, said, &as_(), &b), Ok(()));
    let c = last_change(&i);
    assert!(c.once && c.quote.as_deref() == Some("use opencode"));
    assert_eq!(chosen(&i, AgentRole::Qa, &b, None).entry, own);
}

#[test]
fn levels_in_order() {
    let mut b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::InProgress);
    let r = AgentRole::Product;
    let v = chosen(&i, r, &b, None);
    assert_eq!(
        (v.entry, v.level),
        (RoleAgent::builtin(), RoleAgentLevel::BuiltIn)
    );
    let (p, g) = (entry("opencode", None), entry("agy", Some("x")));
    b.role_defaults = [None, Some(g)];
    assert_eq!(chosen(&i, r, &b, None).level, RoleAgentLevel::Global);
    b.role_defaults = [Some(p), Some(g)];
    let v = chosen(&i, r, &b, None);
    assert_eq!((v.entry, v.level), (p, RoleAgentLevel::Project));
    run(&mut i, set(r, Some(entry("claude", None)), None), &H, &b).unwrap();
    assert_eq!(chosen(&i, r, &b, None).level, RoleAgentLevel::Item);
    let s = entry("claude", Some("sonnet"));
    assert_eq!(chosen(&i, r, &b, Some(s)).entry, s);
    // Unset at item level: the project applies again.
    run(&mut i, set(r, None, None), &H, &b).unwrap();
    assert_eq!(chosen(&i, r, &b, None).level, RoleAgentLevel::Project);
    // The Coordinator's item level is the item's own fields.
    let v = chosen(&i, AgentRole::Coordinator, &b, None);
    assert_eq!(
        (v.entry.agent.as_str(), v.level),
        ("claude", RoleAgentLevel::Item)
    );
    i.agent = None;
    assert_eq!(
        chosen(&i, AgentRole::Coordinator, &b, None).level,
        RoleAgentLevel::Project
    );
}

/// Red before: T3 and T4/T5 refused an item without its own agent and model (AgentSet).
#[test]
fn planned_and_start_take_the_chosen_coordinator() {
    let b = VecBoard::default();
    for ty in [ItemType::Spec, ItemType::Task] {
        let mut i = fixture(ty, Status::Draft);
        (i.agent, i.model, i.effort) = (None, None, None);
        assert_eq!(run(&mut i, mv(Status::Planned), &H, &b), Ok(()), "{ty:?}");
        assert_eq!(
            run(&mut i, CommandKind::Start(start_args()), &fm(), &b),
            Ok(()),
            "{ty:?}"
        );
    }
    // A request names the chosen entry: the built-in here.
    let mut i = fixture(ItemType::Task, Status::Planned);
    (i.agent, i.model, i.effort) = (None, None, None);
    run(&mut i, CommandKind::RequestStart, &fm(), &b).unwrap();
    let Op::StartRequested { agent, model, .. } = &i.history.as_slice().last().unwrap().op else {
        panic!()
    };
    assert_eq!((agent.as_str(), model.as_str()), ("claude", "opus"));
}

#[test]
fn one_start_choice_is_checked_and_kept_in_history() {
    let b = VecBoard::default();
    let once = |quote: Option<&str>| {
        let mut a = start_args();
        let StartAssignee::Agent(s) = &mut a.assignee else {
            unreachable!()
        };
        s.once = Some(Box::new(OnceAgent {
            entry: entry("opencode", None),
            quote: quote.map(Into::into),
        }));
        CommandKind::Start(a)
    };
    // The fixture's agent is the human's.
    let mut i = fixture(ItemType::Task, Status::Planned);
    assert_eq!(
        run(&mut i, once(None), &fm(), &b),
        Err(RuleError::HumanWordRequired)
    );
    run(&mut i, once(Some("this once, opencode")), &fm(), &b).unwrap();
    let c = i
        .history
        .as_slice()
        .iter()
        .find_map(|e| match &e.op {
            Op::RoleAgent(c) => Some(c),
            _ => None,
        })
        .unwrap();
    assert!(c.once);
    assert_eq!(c.to.unwrap().agent.as_str(), "opencode");
    assert_eq!(c.quote.as_deref(), Some("this once, opencode"));
    // The item keeps its own entry, still the human's.
    assert_eq!(i.agent.unwrap().as_str(), "claude");
    assert!(role_agent::human_set(&i, AgentRole::Coordinator));
    // The human needs no quote.
    let mut i = fixture(ItemType::Task, Status::Planned);
    assert_eq!(run(&mut i, once(None), &H, &b), Ok(()));
    // One start replaces a stored entry that fails AgentSet; without the choice the start fails.
    let mut i = fixture(ItemType::Task, Status::Planned);
    i.agent = Some(entry("nope", None).agent);
    assert!(matches!(
        run(&mut i.clone(), CommandKind::Start(start_args()), &fm(), &b),
        Err(RuleError::Preconditions(_))
    ));
    run(&mut i, once(Some("this once, opencode")), &fm(), &b).unwrap();
}

/// A model or effort without an agent on the item itself: the default never stands in for it.
fn without_agent(ty: ItemType, status: Status) -> Vec<Item> {
    let model = ModelName::new("sonnet-5.5");
    let mut v = Vec::new();
    for (model, effort) in [
        (model, None),
        (None, Some(Effort::High)),
        (model, Some(Effort::High)),
    ] {
        let mut i = fixture(ty, status);
        (i.agent, i.model, i.effort) = (None, model, effort);
        v.push(i);
    }
    v
}

fn assert_agent_missing(r: &Result<(), RuleError>, row: RowId) {
    let Err(RuleError::Preconditions(r)) = r else {
        panic!("{row:?}: {r:?}")
    };
    assert_eq!((r.row, r.primary), (row, PreFailure::AgentMissing));
    assert_eq!(r.failed, PreSet::of(Pre::AgentSet));
}

#[test]
fn planned_refuses_model_or_effort_without_agent() {
    let b = VecBoard::default();
    for ty in [ItemType::Spec, ItemType::Task, ItemType::Spike] {
        for mut i in without_agent(ty, Status::Draft) {
            assert_agent_missing(&run(&mut i, mv(Status::Planned), &H, &b), RowId::T3);
        }
    }
}

#[test]
fn start_refuses_model_or_effort_without_agent() {
    let b = VecBoard::default();
    for (ty, row) in [(ItemType::Spec, RowId::T4), (ItemType::Task, RowId::T5)] {
        for mut i in without_agent(ty, Status::Planned) {
            let start = CommandKind::Start(start_args());
            assert_agent_missing(&run(&mut i, start, &fm(), &b), row);
        }
    }
}

/// T2: a create as Planned without an own agent takes the default, when its agent is known.
#[test]
fn create_as_planned_takes_the_default() {
    let args = || CreateItem {
        agent: None,
        model: None,
        ..create_args(ItemType::Task, Status::Planned)
    };
    let mut b = VecBoard::default();
    create(args(), key("c1"), &H, &ctx(&b)).unwrap();
    b.role_defaults = [Some(entry("nope", None)), None];
    let Err(RuleError::Preconditions(r)) = create(args(), key("c2"), &H, &ctx(&b)) else {
        panic!()
    };
    assert_eq!(r.primary, PreFailure::AgentMissing);
}

/// T2: a model or effort without an agent is refused, not dropped for the default's.
#[test]
fn create_as_planned_refuses_model_or_effort_without_agent() {
    let b = VecBoard::default();
    let model = ModelName::new("sonnet-5.5");
    for (model, effort) in [
        (model, None),
        (None, Some(Effort::High)),
        (model, Some(Effort::High)),
    ] {
        let args = CreateItem {
            agent: None,
            model,
            effort,
            ..create_args(ItemType::Task, Status::Planned)
        };
        let Err(RuleError::Preconditions(r)) = create(args, key("c1"), &H, &ctx(&b)) else {
            panic!("{model:?} {effort:?}")
        };
        assert_eq!(r.primary, PreFailure::AgentMissing);
    }
}

/// R5.2, R3.8, R3.9: the planned entry is the one the request names, at every level. An own
/// model without an own agent, or an agent Orca does not list, is not usable. A model the start
/// refuses leaves the agent usable.
#[test]
fn next_coordinator_is_the_entry_the_request_names() {
    type Defaults = [Option<RoleAgent>; 2];
    let levels: [(Option<&str>, Option<&str>, Defaults); 4] = [
        (Some("claude"), Some("sonnet-5.5"), [None, None]),
        (None, None, [Some(entry("opencode", None)), None]),
        (None, None, [None, Some(entry("claude", Some("opus-5.5")))]),
        (None, None, [None, None]),
    ];
    for (agent, model, defaults) in levels {
        let b = VecBoard {
            role_defaults: defaults,
            ..VecBoard::default()
        };
        let mut i = fixture(ItemType::Task, Status::Planned);
        (i.agent, i.model, i.effort) = (
            agent.and_then(AgentName::new),
            model.and_then(ModelName::new),
            None,
        );
        let (e, usable) = next_coordinator(&i.project, i.agent, i.model, i.effort, &b);
        assert_eq!(e, chosen(&i, AgentRole::Coordinator, &b, None).entry);
        assert!(usable, "{agent:?} {model:?}");
        let mut req = i;
        run(&mut req, CommandKind::RequestStart, &fm(), &b).unwrap();
        let Op::StartRequested { agent, model, .. } = &req.history.as_slice().last().unwrap().op
        else {
            panic!()
        };
        let want = e.model.or_else(|| ModelName::new("default")).unwrap();
        assert_eq!(
            (agent.as_str(), model.as_str()),
            (e.agent.as_str(), want.as_str())
        );
    }
    let b = VecBoard::default();
    let mut i = fixture(ItemType::Task, Status::Planned);
    (i.agent, i.model, i.effort) = (None, ModelName::new("sonnet-5.5"), None);
    assert!(!next_coordinator(&i.project, i.agent, i.model, i.effort, &b).1);
    i.agent = AgentName::new("nope");
    i.model = None;
    assert!(!next_coordinator(&i.project, i.agent, i.model, i.effort, &b).1);
    i.agent = AgentName::new("claude");
    i.model = ModelName::new("nope-model");
    let (e, usable) = next_coordinator(&i.project, i.agent, i.model, i.effort, &b);
    assert!(usable);
    assert_eq!(
        e.model.map(|m| m.as_str().to_owned()).as_deref(),
        Some("nope-model")
    );
    assert!(run(&mut i, CommandKind::RequestStart, &fm(), &b).is_err());
}
