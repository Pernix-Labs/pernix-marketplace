//! Agent matrix (assignee-start R1, R12, design C1 rev 3): names, and the create / edit / start
//! checks against `support::matrix()` and its per-source variants.

mod support;

use pernix_model::*;
use pernix_rules::matrix::{self, Matrix, MatrixSource};
use pernix_rules::{apply, create};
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
        ItemType::Task | ItemType::Spike => RowId::T5,
    }
}

fn try_apply(item: &mut Item, kind: CommandKind) -> Result<(), RuleError> {
    try_apply_in(support::matrix(), item, kind)
}

/// `try_apply` on a board holding `m`.
fn try_apply_in(m: Matrix, item: &mut Item, kind: CommandKind) -> Result<(), RuleError> {
    let mut b = VecBoard::of(&[&*item]);
    b.matrix = m;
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
    for mx in [support::matrix(), Matrix::placeholder()] {
        let agents = mx.agents();
        assert!(!agents.is_empty());
        for (i, a) in agents.iter().enumerate() {
            text::parse_agent_name(a.name.as_str()).unwrap();
            assert!(
                agents.iter().skip(i + 1).all(|b| b.name != a.name),
                "duplicate {}",
                a.name
            );
            assert_eq!(mx.agent(a.name.as_str()).map(|e| e.name), Some(a.name));
            for m in &a.models {
                text::parse_model_name(m.id.as_str()).unwrap();
                for e in &m.efforts {
                    assert_eq!(Effort::parse(e.as_str()), Some(*e));
                }
            }
        }
        assert!(mx.agent("no-such-agent").is_none());
    }
    let m = support::matrix();
    let efforts = |a: &str, id: &str| {
        let e = m.agent(a).unwrap();
        e.models
            .iter()
            .find(|x| x.id.as_str() == id)
            .unwrap()
            .efforts
            .clone()
    };
    assert!(efforts("claude", "opus-5.5").contains(&Effort::parse("xhigh").unwrap()));
    assert!(efforts("claude", "haiku-5.5").is_empty());
    assert!(m.agent("opencode").unwrap().models.is_empty());
}

/// R1.3
#[test]
fn create_and_edit_refuse_pair_outside_matrix() {
    let b = VecBoard::default();
    for ty in [ItemType::Task, ItemType::Spec] {
        for (status, row) in [(Status::Draft, RowId::T1), (Status::Planned, RowId::T2)] {
            let mut c = create_args(ty, status);
            c.agent = agent("nobody");
            assert_eq!(create(c, key("c1"), &H, &ctx(&b)), Err(refused(row, true)));
            let mut c = create_args(ty, status);
            c.model = model("gpt-6-luna");
            assert_eq!(create(c, key("c1"), &H, &ctx(&b)), Err(refused(row, false)));
            let mut c = create_args(ty, status);
            c.model = model("gpt-6");
            assert_eq!(create(c, key("c1"), &H, &ctx(&b)), Err(refused(row, false)));
            assert!(create(create_args(ty, status), key("c1"), &H, &ctx(&b)).is_ok());
        }
        for status in [Status::Draft, Status::Planned] {
            let mut i = fixture(ty, status);
            let bad_agent = CommandKind::EditAgentModel {
                agent: agent("nobody"),
                model: model("opus-5.5"),
                effort: None,
            };
            assert_eq!(
                try_apply(&mut i, bad_agent),
                Err(refused(start_row(ty), true))
            );
            let bad_model = CommandKind::EditAgentModel {
                agent: agent("claude"),
                model: model("gpt-6"),
                effort: None,
            };
            assert_eq!(
                try_apply(&mut i, bad_model),
                Err(refused(start_row(ty), false))
            );
            let ok = CommandKind::EditAgentModel {
                agent: agent("claude"),
                model: model("opus-5.5"),
                effort: None,
            };
            assert_eq!(try_apply(&mut i, ok), Ok(()));
        }
    }
}

/// R1.4
#[test]
fn effort_outside_agent_refused() {
    let b = VecBoard::default();
    let m = support::matrix();
    assert_eq!(m.source, MatrixSource::Orca);
    let xhigh = Effort::parse("xhigh").unwrap();
    for e in [Effort::Low, Effort::Medium, Effort::High, xhigh] {
        for model in &m.agent("claude").unwrap().models {
            let r = m.check(Some("claude"), Some(model.id.as_str()), Some(e), false);
            let want = if model.efforts.contains(&e) {
                Ok(())
            } else {
                Err(PreFailure::ModelMissing)
            };
            assert_eq!(r, want, "{} {e:?}", model.id);
        }
    }
    for ty in [ItemType::Task, ItemType::Spec] {
        let mut i = fixture(ty, Status::Planned);
        i.model = model("sonnet-5.5");
        let kind = CommandKind::EditEffort {
            effort: Some(xhigh),
        };
        assert_eq!(try_apply(&mut i, kind), Err(refused(start_row(ty), false)));
        let mut i = fixture(ty, Status::Planned);
        let kind = CommandKind::EditEffort {
            effort: Some(xhigh),
        };
        assert_eq!(try_apply(&mut i, kind), Ok(()));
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
    for ty in [ItemType::Task, ItemType::Spec] {
        for (a, m, primary_agent) in [("nobody", "opus-5.5", true), ("claude", "gpt-6", false)] {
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
    let m = support::matrix();
    assert!(!m.agents().is_empty());
    for a in m.agents() {
        for ty in [ItemType::Spec, ItemType::Task] {
            let mut i = fixture(ty, Status::Planned);
            i.agent = agent(a.name.as_str());
            i.model = a.models.first().and_then(|m| model(m.id.as_str()));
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
    let mx = support::matrix();
    for a in mx.agents() {
        for m in &a.models {
            let id = m.id.as_str();
            let want = a.name.as_str() == "claude"
                && (id.starts_with("opus-") || id.starts_with("fable-"));
            assert_eq!(m.recommended, want, "{} {id}", a.name);
        }
    }
    let claude = mx.agent("claude").unwrap();
    let plain = claude.models.iter().find(|m| !m.recommended).unwrap();
    let rec = claude.models.iter().find(|m| m.recommended).unwrap();
    let b = VecBoard::default();
    for ty in [ItemType::Task, ItemType::Spec] {
        for m in [plain, rec] {
            let mut c = create_args(ty, Status::Planned);
            let name = m.id.as_str();
            c.model = model(name);
            assert!(create(c, key("c1"), &H, &ctx(&b)).is_ok(), "{name}");
            let mut i = fixture(ty, Status::Planned);
            let kind = CommandKind::EditAgentModel {
                agent: agent("claude"),
                model: model(name),
                effort: None,
            };
            assert_eq!(try_apply(&mut i, kind), Ok(()), "{name}");
            let b1 = VecBoard::of(&[&i]);
            let r = apply(
                &mut i,
                cmd("k2", CommandKind::Start(start_args())),
                &H,
                &ctx(&b1),
            );
            assert!(r.is_ok(), "{name}: {r:?}");
        }
        let mut c = create_args(ty, Status::Draft);
        c.agent = None;
        c.model = None;
        let i = create(c, key("c1"), &H, &ctx(&b)).unwrap();
        assert_eq!((i.agent, i.model), (None, None));
    }
}

/// A start refused on `row` with `ModelSet` failing, primary `ModelMissing`.
fn start_refused(r: &Result<(), RuleError>, row: RowId) -> bool {
    matches!(r, Err(RuleError::Preconditions(p))
        if p.row == row && p.failed.contains(Pre::ModelSet) && p.primary == PreFailure::ModelMissing)
}

/// Create (`row`), edit and start of `ty` on a board holding `m`; each result in that order.
fn create_edit_start(
    m: &Matrix,
    ty: ItemType,
    a: &str,
    md: Option<&str>,
    effort: Option<Effort>,
) -> [Result<(), RuleError>; 4] {
    let b = VecBoard {
        matrix: m.clone(),
        ..Default::default()
    };
    let mut c = create_args(ty, Status::Planned);
    (c.agent, c.model, c.effort) = (agent(a), md.and_then(model), effort);
    let created = create(c, key("c1"), &H, &ctx(&b)).map(|_| ());
    let mut i = fixture(ty, Status::Planned);
    let edit_am = CommandKind::EditAgentModel {
        agent: agent(a),
        model: md.and_then(model),
        effort: None,
    };
    i.effort = None;
    let edited = try_apply_in(m.clone(), &mut i, edit_am);
    let mut i = fixture(ty, Status::Planned);
    (i.agent, i.model, i.effort) = (agent(a), md.and_then(model), None);
    let edit_e = CommandKind::EditEffort { effort };
    let edited_effort = try_apply_in(m.clone(), &mut i, edit_e);
    let mut i = fixture(ty, Status::Planned);
    (i.agent, i.model, i.effort) = (agent(a), md.and_then(model), effort);
    let started = try_apply_in(m.clone(), &mut i, CommandKind::Start(start_args()));
    [created, edited, edited_effort, started]
}

/// R12.7: an agent without models (or any agent when `unavailable`) is never refused for model
/// or effort; start passes without a model.
#[test]
fn no_model_choice_passes_start() {
    let high = Some(Effort::High);
    for ty in [ItemType::Task, ItemType::Spec] {
        for md in [None, Some("openai/gpt-6")] {
            let got = create_edit_start(&support::matrix(), ty, "opencode", md, None);
            assert!(got.iter().all(Result::is_ok), "{ty:?} {md:?}: {got:?}");
        }
        for m in [
            Matrix::unavailable(),
            support::matrix_from(MatrixSource::Unavailable),
        ] {
            for (a, md, e) in [
                ("nobody", None, high),
                ("nobody", Some("gone-1"), high),
                ("opencode", None, None),
            ] {
                let got = create_edit_start(&m, ty, a, md, e);
                assert!(got.iter().all(Result::is_ok), "{ty:?} {a} {md:?}: {got:?}");
            }
        }
        let got = create_edit_start(&support::matrix(), ty, "claude", None, None);
        assert!(
            start_refused(&got[3], start_row(ty)),
            "claude needs a model: {got:?}"
        );
    }
}

/// R12.8, FD6: an unlisted stored model is refused at start only when `orca`; create and edit
/// always check the model list.
#[test]
fn unlisted_model_per_source() {
    use MatrixSource::*;
    for ty in [ItemType::Task, ItemType::Spec] {
        for src in [Orca, AgentsOnly, Stale, Unavailable] {
            let m = support::matrix_from(src);
            let [c, e, _, st] = create_edit_start(&m, ty, "claude", Some("gone-1"), None);
            assert_eq!(c, Err(refused(RowId::T2, false)), "{src:?}");
            assert_eq!(e, Err(refused(start_row(ty), false)), "{src:?}");
            if src == Orca {
                assert!(start_refused(&st, start_row(ty)), "{ty:?}: {st:?}");
            } else {
                assert_eq!(st, Ok(()), "{ty:?} {src:?}");
            }
        }
    }
}

/// R1.8, D16: recommended by family token of the model id.
#[test]
fn recommended_by_family() {
    for id in [
        "claude-opus-5-5",
        "opus",
        "fable-5-2",
        "opus[1m]",
        "opus-5.5",
    ] {
        assert!(matrix::recommended("claude", id), "{id}");
    }
    for id in [
        "claude-sonnet-5-5",
        "haiku-5-5",
        "gpt-6-luna",
        "opusx",
        "sonnet-5.5",
    ] {
        assert!(!matrix::recommended("claude", id), "{id}");
    }
    assert!(!matrix::recommended("codex", "opus"));
    let rec: Vec<_> = Matrix::placeholder()
        .agents()
        .iter()
        .flat_map(|a| a.models.iter())
        .map(|m| (m.id.as_str().to_owned(), m.recommended))
        .collect();
    assert_eq!(
        rec,
        [
            ("opus-5.5".to_owned(), true),
            ("sonnet-5.5".to_owned(), false)
        ]
    );
}

/// R12.12: `orca` refuses an effort the item's model does not list, at create, edit and start.
#[test]
fn unlisted_effort_refused_fresh() {
    let m = support::matrix();
    let xhigh = Effort::parse("xhigh").unwrap();
    for ty in [ItemType::Task, ItemType::Spec] {
        for (md, e) in [("sonnet-5.5", xhigh), ("haiku-5.5", Effort::Low)] {
            let [c, e1, e2, st] = create_edit_start(&m, ty, "claude", Some(md), Some(e));
            assert_eq!(c, Err(refused(RowId::T2, false)), "{md}");
            assert_eq!(e1, Ok(()), "{md}: agent/model edit with no effort");
            assert_eq!(e2, Err(refused(start_row(ty), false)), "{md}");
            assert!(start_refused(&st, start_row(ty)), "{md}: {st:?}");
        }
        let got = create_edit_start(&m, ty, "claude", Some("opus-5.5"), Some(xhigh));
        assert!(got.iter().all(Result::is_ok), "{got:?}");
    }
}

/// R12.13 (rules part): `stale`, `agents-only` and `unavailable` refuse no effort.
#[test]
fn effort_never_blocks_when_not_fresh() {
    use MatrixSource::*;
    let xhigh = Effort::parse("xhigh").unwrap();
    let mut ms: Vec<Matrix> = [Stale, AgentsOnly, Unavailable]
        .into_iter()
        .map(support::matrix_from)
        .collect();
    ms.push(Matrix::unavailable());
    for m in &ms {
        for ty in [ItemType::Task, ItemType::Spec] {
            for (md, e) in [("sonnet-5.5", xhigh), ("haiku-5.5", Effort::Low)] {
                let got = create_edit_start(m, ty, "claude", Some(md), Some(e));
                assert!(
                    got.iter().all(Result::is_ok),
                    "{:?} {md}: {got:?}",
                    m.source
                );
            }
        }
    }
}

/// R5.1: a Codex name outside Orca's list passes at create, edit and start.
#[test]
fn own_model_name_outside_orca_list_passes() {
    for ty in [ItemType::Task, ItemType::Spec] {
        let got = create_edit_start(
            &support::matrix(),
            ty,
            "codex",
            Some("gpt-6-other"),
            Some(Effort::High),
        );
        assert!(got.iter().all(Result::is_ok), "{ty:?}: {got:?}");
    }
}

/// R1.4: a wide name is refused for Claude, at start too when the list is not fresh.
#[test]
fn wide_name_refused_for_claude() {
    for m in [
        support::matrix(),
        support::matrix_from(MatrixSource::AgentsOnly),
        Matrix::unavailable(),
    ] {
        for at_start in [false, true] {
            let r = m.check(Some("claude"), Some("openai/gpt-6-luna"), None, at_start);
            assert_eq!(
                r,
                Err(PreFailure::ModelMissing),
                "{:?} {at_start}",
                m.source
            );
        }
    }
}
