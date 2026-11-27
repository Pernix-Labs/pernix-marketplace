//! Spec DAG core (spec-engine design C4): spec hash, materialize decisions and the coord
//! state machine behind `CommandKind::Dag` (R5.5, R5.6, R8, R9.4, R11, DQ4).

use pernix_model::{
    Action, Actor, Coord, DagChange, DagCommand, DagCoord, DagRefusal, DagVerdict, GitSha, Item,
    ItemType, Millis, Op, PreFailure, Role, RoleSet, Round, RuleError, Status, TaskId, VerifyMode,
    text::{TextError, TextField, check_reason},
};

use crate::board::Stamp;
use crate::idem::Fnv;
use crate::roles::{By, primary};

pub use crate::tasks::topo;

/// Rework rounds before escalation, plus one per override grant (R8.5, R11.1).
pub const REWORK_CAP: u8 = 2;

/// Cap on verify-done requests and the impl-done note, in bytes.
pub const TEXT_MAX: usize = 16 << 10;

/// Who runs `pernix spec` (materialize, events): AS or FM.
pub const DAG_BY: RoleSet = RoleSet::of(Role::AS).with(Role::FM);
/// Who overrides the rework cap: FM or H (RG7).
pub const OVERRIDE_BY: RoleSet = RoleSet::of(Role::FM).with(Role::H);

/// FNV-1a 64 over the rendered spec, LF, then the compact JSON array of dep task ids (D9).
pub fn spec_hash(spec: &str, dep_tasks: &[TaskId]) -> u64 {
    let mut h = Fnv::new();
    h.bytes(spec.as_bytes()).bytes(b"\n[");
    for (i, t) in dep_tasks.iter().enumerate() {
        if i > 0 {
            h.bytes(b",");
        }
        h.bytes(b"\"").bytes(t.as_str().as_bytes()).bytes(b"\"");
    }
    h.bytes(b"]");
    h.finish()
}

/// What materialize does with one coord of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Unchanged,
    Create,
    /// Removed earlier, back in the doc: fresh task, the old one stays blocked.
    Reintroduce,
    /// Drift on a task not yet running: block the old task, create a new one.
    Replace,
    WarnCompleted,
    WarnDispatched,
    /// Drift with an unknown or missing Orca status: keep and warn (RK4).
    WarnUnknown,
}

/// What materialize does with a coord no longer in the doc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orphan {
    Block,
    /// Completed: marked removed, kept as history, not blocked.
    KeptCompleted,
    WarnDispatched,
    WarnUnknown,
}

/// Orca statuses whose task is not running and may be replaced.
const REPLACEABLE: [&str; 3] = ["pending", "ready", "blocked"];

/// Decision for a plan coord given its previous record, new hash and the previous
/// task's Orca status (R5.5). A pick change alone is not drift (D9).
pub fn decide(prev: Option<&DagCoord>, hash: u64, status: Option<&str>) -> Decision {
    let Some(prev) = prev else {
        return Decision::Create;
    };
    if prev.removed {
        return Decision::Reintroduce;
    }
    if prev.spec_hash == hash {
        return Decision::Unchanged;
    }
    match status {
        Some("completed") => Decision::WarnCompleted,
        Some("dispatched") => Decision::WarnDispatched,
        Some(s) if REPLACEABLE.contains(&s) => Decision::Replace,
        _ => Decision::WarnUnknown,
    }
}

/// Decision for a coord removed from the doc, by its task's Orca status.
pub fn decide_orphan(status: Option<&str>) -> Orphan {
    match status {
        Some("completed") => Orphan::KeptCompleted,
        Some("dispatched") => Orphan::WarnDispatched,
        Some(s) if REPLACEABLE.contains(&s) => Orphan::Block,
        _ => Orphan::WarnUnknown,
    }
}

/// T7 `DagComplete` for a Spec item: materialized and every non-removed coord approved (RG2).
pub fn dag_complete(item: &Item) -> Result<(), PreFailure> {
    if item.ty == ItemType::OneOff {
        return Ok(());
    }
    let live = || {
        item.dag
            .iter()
            .flat_map(|d| d.coords.iter())
            .filter(|c| !c.removed)
    };
    let count = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let total = count(live().count());
    let open = count(live().filter(|c| !c.approved).count());
    if total > 0 && open == 0 {
        Ok(())
    } else {
        Err(PreFailure::DagIncomplete { open, total })
    }
}

/// Earliest escalation among non-removed coords (flag `DagCap` raised_at).
pub fn escalated_since(item: &Item) -> Option<Millis> {
    item.dag
        .iter()
        .flat_map(|d| d.coords.iter())
        .filter(|c| !c.removed)
        .filter_map(|c| c.escalated)
        .min()
}

/// Type, role and status rules of a DAG command (R5.1, R8.8, R11.1): Spec only, AS or FM
/// (`SpecDag`) or FM or H (`SpecDagOverride`), In Progress.
pub fn guard(item: &Item, actor: &Actor, action: Action) -> Result<(), RuleError> {
    guard_by(item, &By::new(item, actor), action)
}

fn guard_by(item: &Item, by: &By<'_>, action: Action) -> Result<(), RuleError> {
    if item.ty != ItemType::Spec {
        return Err(RuleError::SpecOnly {
            action: Action::SpecDag,
        });
    }
    let set = if action == Action::SpecDagOverride {
        OVERRIDE_BY
    } else {
        DAG_BY
    };
    if !set.intersects(by.roles) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        });
    }
    if item.status != Status::InProgress {
        return Err(RuleError::WrongStage {
            action: Action::SpecDag,
            status: item.status,
        });
    }
    Ok(())
}

fn refuse(r: DagRefusal) -> RuleError {
    RuleError::Dag(Box::new(r))
}

/// Index of a materialized, non-removed coord.
fn find(item: &Item, coord: Coord) -> Result<usize, RuleError> {
    let dag = item
        .dag
        .as_deref()
        .ok_or_else(|| refuse(DagRefusal::NotMaterialized))?;
    let (ix, c) = dag
        .coords
        .iter()
        .enumerate()
        .find(|(_, c)| c.coord == coord)
        .ok_or_else(|| refuse(DagRefusal::UnknownCoord { coord }))?;
    if c.removed {
        return Err(refuse(DagRefusal::CoordRemoved { coord: c.coord }));
    }
    Ok(ix)
}

fn at(item: &Item, ix: usize) -> Option<&DagCoord> {
    item.dag.as_deref().and_then(|d| d.coords.get(ix))
}

fn at_mut(item: &mut Item, ix: usize) -> Option<&mut DagCoord> {
    item.dag.as_deref_mut().and_then(|d| d.coords.get_mut(ix))
}

/// Index of a coord an event may touch: materialized, present, not escalated.
fn live(item: &Item, coord: Coord) -> Result<usize, RuleError> {
    let ix = find(item, coord)?;
    match at(item, ix) {
        Some(c) if c.escalated.is_some() => {
            Err(refuse(DagRefusal::CoordEscalated { coord: c.coord }))
        }
        _ => Ok(ix),
    }
}

/// What `impl-done` at `sha` does (R8.1, R8.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundStep {
    /// This sha already has a round: nothing changes.
    Replay { verify_task: Option<TaskId> },
    /// `Verify: none`: approved, no Orca call.
    Approve,
    /// Mint verify task for round `round`.
    Mint { round: u16 },
}

pub fn round_step(item: &Item, coord: Coord, sha: &GitSha) -> Result<RoundStep, RuleError> {
    let ix = live(item, coord)?;
    let Some(c) = at(item, ix) else {
        return Err(refuse(DagRefusal::NotMaterialized));
    };
    if let Some(r) = c.rounds.iter().find(|r| r.sha == *sha) {
        return Ok(RoundStep::Replay {
            verify_task: r.verify_task,
        });
    }
    Ok(if c.verify == VerifyMode::None {
        RoundStep::Approve
    } else {
        RoundStep::Mint {
            round: u16::try_from(c.rounds.len() + 1).unwrap_or(u16::MAX),
        }
    })
}

/// What `verify-done` does (R8.3, R8.5, DD2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerdictStep {
    /// Latest round already judged: nothing changes.
    Replay {
        verdict: DagVerdict,
    },
    Approve,
    /// Mint rework `n`.
    Mint {
        n: u8,
    },
    /// Reject at the cap: escalate after `rejects` rejects, no task.
    Escalate {
        rejects: u8,
    },
}

pub fn verdict_step(
    item: &Item,
    coord: Coord,
    verdict: DagVerdict,
    requests: Option<&str>,
) -> Result<VerdictStep, RuleError> {
    let ix = live(item, coord)?;
    let Some(c) = at(item, ix) else {
        return Err(refuse(DagRefusal::NotMaterialized));
    };
    let last = c
        .rounds
        .last()
        .ok_or_else(|| refuse(DagRefusal::NoRound { coord: c.coord }))?;
    if last.verify_task.is_none() {
        return Err(refuse(DagRefusal::VerifyNone { coord: c.coord }));
    }
    let rejects = c
        .rounds
        .iter()
        .filter(|r| r.verdict == Some(DagVerdict::Reject))
        .count();
    let rejects = u8::try_from(rejects).unwrap_or(u8::MAX);
    let cap = REWORK_CAP.saturating_add(c.grants);
    check_text(requests)?;
    let need_requests = || {
        if requests.is_some_and(|r| !r.trim().is_empty()) {
            Ok(())
        } else {
            Err(refuse(DagRefusal::RequestsMissing))
        }
    };
    let mint = VerdictStep::Mint {
        n: c.rework.saturating_add(1),
    };
    match (last.verdict, verdict) {
        // DQ4: the reject that escalated minted nothing; with an unused grant, resend mints it.
        (Some(DagVerdict::Reject), DagVerdict::Reject) if rejects > c.rework && c.rework < cap => {
            need_requests()?;
            Ok(mint)
        }
        (Some(v), _) => Ok(VerdictStep::Replay { verdict: v }),
        (None, DagVerdict::Approve) => Ok(VerdictStep::Approve),
        (None, DagVerdict::Reject) => {
            need_requests()?;
            Ok(if c.rework < cap {
                mint
            } else {
                VerdictStep::Escalate {
                    rejects: rejects.saturating_add(1),
                }
            })
        }
    }
}

/// Requests or note over `TEXT_MAX` bytes: `TooLong` (the CLI cap, at the trust boundary).
pub fn check_text(s: Option<&str>) -> Result<(), RuleError> {
    match s {
        Some(s) if s.len() > TEXT_MAX => Err(RuleError::Text(TextError::TooLong {
            field: TextField::Body,
            max: TEXT_MAX,
        })),
        _ => Ok(()),
    }
}

pub(crate) enum Plan {
    Noop,
    Materialize,
    Round { ix: usize, approve: bool },
    Verdict { ix: usize, step: VerdictStep },
    Override { ix: usize },
}

/// A task id the step does not expect: state moved between check and record.
fn expect(task: Option<TaskId>, want: bool) -> Result<(), RuleError> {
    if task.is_some() == want {
        Ok(())
    } else {
        Err(refuse(DagRefusal::PlanChanged))
    }
}

/// A replay that carries a task other than the recorded one created an unrecorded task.
fn replay(task: Option<TaskId>, recorded: Option<TaskId>) -> Result<Plan, RuleError> {
    match task {
        Some(t) if Some(t) != recorded => Err(refuse(DagRefusal::PlanChanged)),
        _ => Ok(Plan::Noop),
    }
}

pub(crate) fn check(item: &Item, cmd: &DagCommand, by: &By<'_>) -> Result<Plan, RuleError> {
    let action = if matches!(cmd, DagCommand::Override { .. }) {
        Action::SpecDagOverride
    } else {
        Action::SpecDag
    };
    guard_by(item, by, action)?;
    match cmd {
        DagCommand::Materialize(r) => {
            let same = item
                .dag
                .as_deref()
                .is_some_and(|d| d.from == r.dag.from && d.coords == r.dag.coords);
            Ok(if same { Plan::Noop } else { Plan::Materialize })
        }
        DagCommand::Round {
            coord,
            sha,
            verify_task,
        } => match round_step(item, *coord, sha)? {
            RoundStep::Replay { verify_task: rec } => replay(*verify_task, rec),
            RoundStep::Approve => {
                expect(*verify_task, false)?;
                Ok(Plan::Round {
                    ix: find(item, *coord)?,
                    approve: true,
                })
            }
            RoundStep::Mint { .. } => {
                expect(*verify_task, true)?;
                Ok(Plan::Round {
                    ix: find(item, *coord)?,
                    approve: false,
                })
            }
        },
        DagCommand::Verdict {
            coord,
            verdict,
            requests,
            rework_task,
        } => {
            let step = verdict_step(item, *coord, *verdict, requests.as_deref())?;
            let ix = find(item, *coord)?;
            match step {
                VerdictStep::Replay { .. } => {
                    return replay(*rework_task, at(item, ix).and_then(|c| c.rework_task));
                }
                VerdictStep::Mint { .. } => expect(*rework_task, true)?,
                VerdictStep::Approve | VerdictStep::Escalate { .. } => {
                    expect(*rework_task, false)?;
                }
            }
            Ok(Plan::Verdict { ix, step })
        }
        DagCommand::Override { coord, reason } => {
            check_reason(reason)?;
            let ix = find(item, *coord)?;
            match at(item, ix) {
                Some(c) if c.escalated.is_some() => Ok(Plan::Override { ix }),
                _ => Err(refuse(DagRefusal::NotEscalated { coord: *coord })),
            }
        }
    }
}

pub(crate) fn commit(item: &mut Item, plan: Plan, cmd: DagCommand, st: &Stamp) {
    let push = |item: &mut Item, c: DagChange| st.push(item, Op::Dag(Box::new(c)));
    match (plan, cmd) {
        (Plan::Materialize, DagCommand::Materialize(r)) => {
            let r = *r;
            let change = DagChange::Materialized {
                from: r.dag.from,
                created: r.created,
                replaced: r.replaced,
                orphaned: r.orphaned,
                unchanged: r.unchanged,
                warned: r.warned,
            };
            item.dag = Some(Box::new(r.dag));
            push(item, change);
        }
        (
            Plan::Round { ix, approve },
            DagCommand::Round {
                coord,
                sha,
                verify_task,
            },
        ) => {
            let Some(c) = at_mut(item, ix) else { return };
            c.rounds.push(Round {
                sha,
                verify_task,
                verdict: None,
                at: st.at,
            });
            c.approved |= approve;
            let round = u16::try_from(c.rounds.len()).unwrap_or(u16::MAX);
            push(
                item,
                DagChange::Round {
                    coord,
                    round,
                    sha,
                    verify_task,
                },
            );
        }
        (
            Plan::Verdict { ix, step },
            DagCommand::Verdict {
                coord,
                verdict,
                requests,
                rework_task,
            },
        ) => {
            let Some(c) = at_mut(item, ix) else { return };
            let round = u16::try_from(c.rounds.len()).unwrap_or(u16::MAX);
            let fresh = c.rounds.last().is_some_and(|r| r.verdict.is_none());
            if let Some(r) = c.rounds.last_mut() {
                r.verdict = Some(verdict);
            }
            let mut changes = Vec::with_capacity(2);
            if fresh {
                changes.push(DagChange::Verdict {
                    coord,
                    round,
                    verdict,
                    requests,
                });
            }
            match step {
                VerdictStep::Approve => c.approved = true,
                VerdictStep::Mint { n } => {
                    c.approved = false;
                    if let Some(task) = rework_task {
                        c.rework = n;
                        c.rework_task = Some(task);
                        changes.push(DagChange::Rework { coord, n, task });
                    }
                }
                VerdictStep::Escalate { rejects } => {
                    c.approved = false;
                    c.escalated = Some(st.at);
                    changes.push(DagChange::Escalated { coord, rejects });
                }
                VerdictStep::Replay { .. } => {}
            }
            for ch in changes {
                push(item, ch);
            }
        }
        (Plan::Override { ix }, DagCommand::Override { coord, reason }) => {
            let Some(c) = at_mut(item, ix) else { return };
            c.escalated = None;
            c.grants = c.grants.saturating_add(1);
            push(item, DagChange::Override { coord, reason });
        }
        // `check` pairs each plan with its own command; Noop changes nothing.
        _ => {}
    }
}
