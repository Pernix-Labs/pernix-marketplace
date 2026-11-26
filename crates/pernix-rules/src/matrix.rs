//! Agent matrix (assignee-start R1, design C1): which agents, models and efforts
//! `worker-start` accepts, and the checks create, edit and start run against it.

use pernix_model::{
    Effort, ItemType, Pre, PreFailure, PreSet, PreconditionReport, RowId, RuleError,
};

pub struct ModelEntry {
    pub name: &'static str,
    /// `worker-start --model` value. `None` = the agent takes no model.
    pub worker_start: Option<&'static str>,
    /// Recommended for orchestration roles (D13). Display only: nothing checks it.
    pub recommended: bool,
}

pub struct AgentEntry {
    pub name: &'static str,
    pub models: &'static [ModelEntry],
    /// Empty = item effort must be `None`.
    pub efforts: &'static [Effort],
    /// `--effort` is passed (Orca: requires `--model`).
    pub pass_effort: bool,
}

// PROVISIONAL Q1: task 10 replaces
pub const MATRIX: &[AgentEntry] = &[AgentEntry {
    name: "claude",
    models: &[
        ModelEntry {
            name: "opus-5.5",
            worker_start: Some("claude-opus-5-5"),
            recommended: true,
        },
        ModelEntry {
            name: "sonnet-5.5",
            worker_start: Some("claude-sonnet-5-5"),
            recommended: false,
        },
    ],
    efforts: &[Effort::Low, Effort::Medium, Effort::High],
    pass_effort: true,
}];

/// Every agent. Callers read the matrix through here, never `MATRIX`, so its source can change.
pub fn agents() -> &'static [AgentEntry] {
    MATRIX
}

pub fn agent(name: &str) -> Option<&'static AgentEntry> {
    agents().iter().find(|a| a.name == name)
}

/// Checks the values that are set. No agent = nothing to check against.
pub fn check(
    agent: Option<&str>,
    model: Option<&str>,
    effort: Option<Effort>,
) -> Result<(), PreFailure> {
    let Some(a) = agent else { return Ok(()) };
    let e = self::agent(a).ok_or(PreFailure::AgentMissing)?;
    let model_ok = model.is_none_or(|m| e.models.iter().any(|x| x.name == m));
    if model_ok && effort.is_none_or(|x| e.efforts.contains(&x)) {
        Ok(())
    } else {
        Err(PreFailure::ModelMissing)
    }
}

/// Start row of the item type: T4 Spec, T5 One-Off.
pub(crate) const fn start_row(ty: ItemType) -> RowId {
    match ty {
        ItemType::Spec => RowId::T4,
        ItemType::OneOff => RowId::T5,
    }
}

/// `Preconditions` refusal for a failed [`check`] (design C1, Q6).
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
