//! Agent matrix (assignee-start R1, design C1): names, and the create / edit / start checks.

mod support;

use pernix_model::*;
use pernix_rules::{apply, create, matrix};
use support::*;

fn agent(s: &str) -> Option<AgentName> {
    Some(text::parse_agent_name(s).unwrap())
}
fn model(s: &str) -> Option<ModelName> {
    Some(text::parse_model_name(s).unwrap())
}

/// The refusal for a failing `AgentSet` (`agent: true`) or `ModelSet` on `row`.
fn refused(row: RowId, agent: bool) -> RuleError {
    let (pre, primary) = if agent {
        (Pre::AgentSet, PreFailure::AgentMissing)
    } else {
        (Pre::ModelSet, PreFailure::ModelMissing)
    };
    RuleError::Preconditions(PreconditionReport {
        row,
        checked: PreSet::of(Pre::AgentSet).with(Pre::ModelSet),
        failed: PreSet::of(pre),
        primary,
    })
}

fn start_row(ty: ItemType) -> RowId {
    match ty {
        ItemType::Spec => RowId::T4,
        ItemType::OneOff => RowId::T5,
    }
}

fn try_apply(item: &mut Item, kind: CommandKind) -> Result<(), RuleError> {
    let b = VecBoard::of(&[&*item]);
    let before = item.clone();
    let r = apply(item, cmd("k1", kind), &H, &ctx(&b)).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

/// R1.2
#[test]
fn matrix_entries_are_valid_names() {
    assert!(!matrix::MATRIX.is_empty());
    for (i, a) in matrix::MATRIX.iter().enumerate() {
        text::parse_agent_name(a.name).unwrap();
        assert!(
            matrix::MATRIX.iter().skip(i + 1).all(|b| b.name != a.name),
            "duplicate {}",
            a.name
        );
        assert_eq!(matrix::agent(a.name).map(|e| e.name), Some(a.name));
        for m in a.models {
            text::parse_model_name(m.name).unwrap();
        }
        for e in a.efforts {
            assert!(matches!(e, Effort::Low | Effort::Medium | Effort::High));
        }
    }
    assert!(matrix::agent("no-such-agent").is_none());
}

/// R1.3
#[test]
fn create_and_edit_refuse_pair_outside_matrix() {
    let b = VecBoard::default();
    for ty in [ItemType::OneOff, ItemType::Spec] {
        for (status, row) in [(Status::Draft, RowId::T1), (Status::Planned, RowId::T2)] {
            let mut c = create_args(ty, status);
            c.agent = agent("nobody");
            assert_eq!(create(c, key("c1"), &H, &ctx(&b)), Err(refused(row, true)));
            let mut c = create_args(ty, status);
            c.model = model("gpt-6");
            assert_eq!(create(c, key("c1"), &H, &ctx(&b)), Err(refused(row, false)));
            assert!(create(create_args(ty, status), key("c1"), &H, &ctx(&b)).is_ok());
        }
        for status in [Status::Draft, Status::Planned] {
            let mut i = fixture(ty, status);
            let bad_agent = CommandKind::EditAgentModel {
                agent: agent("codex"),
                model: model("opus-5.5"),
            };
            assert_eq!(
                try_apply(&mut i, bad_agent),
                Err(refused(start_row(ty), true))
            );
            let bad_model = CommandKind::EditAgentModel {
                agent: agent("claude"),
                model: model("gpt-6"),
            };
            assert_eq!(
                try_apply(&mut i, bad_model),
                Err(refused(start_row(ty), false))
            );
            let ok = CommandKind::EditAgentModel {
                agent: agent("claude"),
                model: model("opus-5.5"),
            };
            assert_eq!(try_apply(&mut i, ok), Ok(()));
        }
    }
}

/// R1.4
#[test]
fn effort_outside_agent_refused() {
    let b = VecBoard::default();
    assert_eq!(
        matrix::check(Some("claude"), Some("opus-5.5"), Some(Effort::High)),
        Ok(())
    );
    let claude = matrix::agent("claude").unwrap();
    for e in [Effort::Low, Effort::Medium, Effort::High] {
        let r = matrix::check(Some("claude"), None, Some(e));
        assert_eq!(r.is_ok(), claude.efforts.contains(&e));
    }
    for ty in [ItemType::OneOff, ItemType::Spec] {
        let mut i = fixture(ty, Status::Planned);
        i.agent = agent("legacy");
        let kind = CommandKind::EditEffort {
            effort: Some(Effort::Low),
        };
        assert_eq!(try_apply(&mut i, kind), Err(refused(start_row(ty), true)));
        let mut c = create_args(ty, Status::Draft);
        c.agent = agent("legacy");
        c.model = None;
        c.effort = Some(Effort::Low);
        assert_eq!(
            create(c, key("c1"), &H, &ctx(&b)),
            Err(refused(RowId::T1, true))
        );
        let mut i = fixture(ty, Status::Planned);
        let kind = CommandKind::EditEffort {
            effort: Some(Effort::Low),
        };
        assert_eq!(try_apply(&mut i, kind), Ok(()));
    }
}

/// R1.5
#[test]
fn start_refuses_item_outside_matrix() {
    for ty in [ItemType::OneOff, ItemType::Spec] {
        for (a, m, primary_agent) in [("codex", "opus-5.5", true), ("claude", "gpt-6", false)] {
            let mut i = fixture(ty, Status::Planned);
            i.agent = agent(a);
            i.model = model(m);
            let r = try_apply(&mut i, CommandKind::Start(start_args()));
            let Err(RuleError::Preconditions(rep)) = r else {
                panic!("{r:?}");
            };
            assert_eq!(rep.row, start_row(ty));
            let (pre, primary) = if primary_agent {
                (Pre::AgentSet, PreFailure::AgentMissing)
            } else {
                (Pre::ModelSet, PreFailure::ModelMissing)
            };
            assert!(rep.failed.contains(pre), "{rep:?}");
            assert_eq!(rep.primary, primary);
        }
        let mut i = fixture(ty, Status::Planned);
        assert_eq!(try_apply(&mut i, CommandKind::Start(start_args())), Ok(()));
    }
}

/// R1.7: no stage gate. Every matrix agent passes `AgentSet` on both start rows.
#[test]
fn every_agent_allowed_every_start_stage() {
    assert!(!matrix::agents().is_empty());
    for a in matrix::agents() {
        for ty in [ItemType::Spec, ItemType::OneOff] {
            let mut i = fixture(ty, Status::Planned);
            i.agent = agent(a.name);
            i.model = a.models.first().and_then(|m| model(m.name));
            i.effort = None;
            let mut r = i.clone();
            assert_eq!(
                try_apply(&mut i, CommandKind::Start(start_args())),
                Ok(()),
                "{} {ty:?}",
                a.name
            );
            let b = VecBoard::of(&[&r]);
            let res = apply(
                &mut r,
                cmd("k2", CommandKind::RequestStart),
                &fm(),
                &ctx(&b),
            );
            assert!(res.is_ok(), "{} {ty:?} request: {res:?}", a.name);
        }
    }
}

/// R1.8: the orchestration marker is display only.
#[test]
fn recommended_marker_display_only() {
    for a in matrix::agents() {
        for m in a.models {
            let want =
                a.name == "claude" && (m.name.starts_with("opus-") || m.name.starts_with("fable-"));
            assert_eq!(m.recommended, want, "{} {}", a.name, m.name);
        }
    }
    let claude = matrix::agent("claude").unwrap();
    let plain = claude.models.iter().find(|m| !m.recommended).unwrap();
    let rec = claude.models.iter().find(|m| m.recommended).unwrap();
    let b = VecBoard::default();
    for ty in [ItemType::OneOff, ItemType::Spec] {
        for m in [plain, rec] {
            let mut c = create_args(ty, Status::Planned);
            c.model = model(m.name);
            assert!(create(c, key("c1"), &H, &ctx(&b)).is_ok(), "{}", m.name);
            let mut i = fixture(ty, Status::Planned);
            let kind = CommandKind::EditAgentModel {
                agent: agent("claude"),
                model: model(m.name),
            };
            assert_eq!(try_apply(&mut i, kind), Ok(()), "{}", m.name);
            let b1 = VecBoard::of(&[&i]);
            let r = apply(
                &mut i,
                cmd("k2", CommandKind::Start(start_args())),
                &H,
                &ctx(&b1),
            );
            assert!(r.is_ok(), "{}: {r:?}", m.name);
        }
        let mut c = create_args(ty, Status::Draft);
        c.agent = None;
        c.model = None;
        let i = create(c, key("c1"), &H, &ctx(&b)).unwrap();
        assert_eq!((i.agent, i.model), (None, None));
    }
}
