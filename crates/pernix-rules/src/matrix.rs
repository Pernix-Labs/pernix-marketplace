//! Agent matrix (assignee-start R1, R12, design C1 rev 3): which agents, models and efforts
//! `worker-start` accepts, and the checks create, edit and start run against it. Runtime
//! data: rules read it through `Board::matrix()` (D14).

use pernix_model::{
    AgentName, Effort, InlineStr, ItemType, Millis, ModelName, OwnModelRefusal, Pre, PreFailure,
    PreSet, PreconditionReport, RowId, RuleError, own_model,
};

/// Where the matrix came from (R12.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixSource {
    Orca,
    AgentsOnly,
    Stale,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matrix {
    pub source: MatrixSource,
    pub read_at: Option<Millis>,
    pub reason: Option<Box<str>>,
    pub agents: Box<[AgentEntry]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentEntry {
    pub name: AgentName,
    pub label: Box<str>,
    pub is_default: bool,
    /// Empty = no model or effort choice (R12.7).
    pub models: Box<[ModelEntry]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelEntry {
    /// `worker-start --model` value.
    pub id: ModelName,
    pub label: Box<str>,
    pub is_default: bool,
    /// Orca order; empty = none listed (D15, D21).
    pub efforts: Box<[Effort]>,
    /// Recommended for orchestration roles (D16). Display only: nothing checks it.
    pub recommended: bool,
}

/// Model families recommended for orchestration, per agent (D16).
pub const RECOMMENDED: &[(&str, &[&str])] = &[("claude", &["opus", "fable"])];

/// True iff a token of `model` (split on non-alphanumeric bytes, lowercased) is a
/// recommended family of `agent` (D16).
pub fn recommended(agent: &str, model: &str) -> bool {
    RECOMMENDED.iter().any(|(a, fams)| {
        *a == agent
            && model
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|t| fams.iter().any(|f| f.eq_ignore_ascii_case(t)))
    })
}

impl Matrix {
    /// Empty, source `Unavailable`.
    pub fn unavailable() -> Matrix {
        Matrix {
            source: MatrixSource::Unavailable,
            read_at: None,
            reason: None,
            agents: Box::new([]),
        }
    }

    /// Test fixture only: never used by the daemon (claude; opus-5.5, sonnet-5.5; low/medium/high).
    pub fn placeholder() -> Matrix {
        let model = |id: &str, is_default| {
            Some(ModelEntry {
                id: ModelName::new(id)?,
                label: id.into(),
                is_default,
                efforts: Box::new([Effort::Low, Effort::Medium, Effort::High]),
                recommended: recommended("claude", id),
            })
        };
        let claude = || {
            Some(AgentEntry {
                name: InlineStr::new("claude")?,
                label: "claude".into(),
                is_default: true,
                models: Box::new([model("opus-5.5", true)?, model("sonnet-5.5", false)?]),
            })
        };
        claude().map_or_else(Matrix::unavailable, |a| Matrix {
            source: MatrixSource::Orca,
            read_at: None,
            reason: None,
            agents: Box::new([a]),
        })
    }

    pub fn agents(&self) -> &[AgentEntry] {
        &self.agents
    }

    pub fn agent(&self, name: &str) -> Option<&AgentEntry> {
        self.agents.iter().find(|a| a.name.as_str() == name)
    }

    /// The agent is listed and offers a model choice: the item must name one of its models.
    pub fn model_required(&self, agent: &str) -> bool {
        self.agent(agent).is_some_and(|a| !a.models.is_empty())
    }

    /// Checks the values that are set (C1 rev 3). No agent = nothing to check against.
    pub fn check(
        &self,
        agent: Option<&str>,
        model: Option<&str>,
        effort: Option<Effort>,
        at_start: bool,
    ) -> Result<(), PreFailure> {
        let Some(a) = agent else { return Ok(()) };
        if wide_without_row(a, model) {
            return Err(PreFailure::ModelMissing);
        }
        let Some(e) = self.agent(a) else {
            return match self.source {
                MatrixSource::Unavailable => Ok(()),
                _ => Err(PreFailure::AgentMissing),
            };
        };
        // K1: a stored OpenCode effort starts as today, OpenCode offers none.
        let effort = effort.filter(|_| !(at_start && a == "opencode"));
        if let Some(r) = own_check(a, model, effort) {
            return r.map_err(|r| PreFailure::OwnModel { kind: r.kind() });
        }
        let Some(m) = model.filter(|_| !e.models.is_empty()) else {
            return Ok(());
        };
        let fresh = self.source == MatrixSource::Orca;
        let Some(listed) = e.models.iter().find(|x| x.id.as_str() == m) else {
            // FD6: a start outside `orca` passes the stored model as-is (R12.8).
            return if at_start && !fresh {
                Ok(())
            } else {
                Err(PreFailure::ModelMissing)
            };
        };
        match effort {
            Some(x) if fresh && !listed.efforts.contains(&x) => Err(PreFailure::ModelMissing),
            _ => Ok(()),
        }
    }
}

/// The own-model check of an agent's model and effort (custom-models D14). `None` for an agent
/// without a row, whose names are checked against the matrix.
pub(crate) fn own_check(
    agent: &str,
    model: Option<&str>,
    effort: Option<Effort>,
) -> Option<Result<(), OwnModelRefusal>> {
    own_model::of(agent)?;
    let model = match model.map(ModelName::new) {
        None => None,
        Some(Some(m)) => Some(m),
        // Not even a name shape: the agent's own pattern refuses it.
        Some(None) => {
            return Some(Err(OwnModelRefusal::Pattern {
                agent: AgentName::new(agent)?,
            }));
        }
    };
    Some(own_model::check(agent, model.as_ref(), effort))
}

/// R1.4: a model of an agent without an own-model row keeps the old shape, listed or not.
pub(crate) fn wide_without_row(agent: &str, model: Option<&str>) -> bool {
    own_model::of(agent).is_none() && model.is_some_and(|m| !old_shape(m))
}

/// The old name shape `[a-z0-9.-]{1,32}`: the only shape a name of an agent without a row takes.
fn old_shape(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.'))
}

/// Start row of the item type: T4 Spec, T5 Task and Spike.
pub(crate) const fn start_row(ty: ItemType) -> RowId {
    match ty {
        ItemType::Spec => RowId::T4,
        ItemType::Task | ItemType::Spike => RowId::T5,
    }
}

/// `Preconditions` refusal for a failed [`Matrix::check`] (design C1, Q6).
pub(crate) fn refusal(row: RowId, primary: PreFailure) -> RuleError {
    let failed = if primary == PreFailure::AgentMissing {
        Pre::AgentSet
    } else {
        Pre::ModelSet
    };
    RuleError::Preconditions(PreconditionReport {
        row,
        checked: PreSet::of(Pre::AgentSet).with(Pre::ModelSet),
        failed: PreSet::of(failed),
        primary,
    })
}
