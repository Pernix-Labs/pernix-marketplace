//! Spec DAG check / record / abort and spec render (spec-engine C7, D2-D5, D10, "Leases").
//! The daemon plans, renders and records; every Orca call runs in the CLI.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::Path;

use pernix_model::wire::{
    CoordAction, CoordResult, DagCoordView, DagLostView, DagOp, DagOutcome, DagRecord, DagState,
    DagStep, DagView, MaterializePlan, MintKind, OrphanAction, OrphanResult, PlanCoord, Prev,
};
use pernix_model::{
    Action, Actor, AttachmentId, Channel, Command, CommandKind, ContentHash, Coord, Dag,
    DagCommand, DagCoord, DagRefusal, DagVerdict, DocGate, DocKind, GitSha, IdemKey, IssueLevel,
    Item, ItemId, MaterializeResult, Millis, RuleError, TaskId, VerifyMode, parse_coord,
};
use pernix_rules::dag::{
    RoundStep, VerdictStep, check_text, guard, round_step, spec_hash, verdict_step,
};
use pernix_rules::render::{self, impl_spec, rework_spec, verify_spec};
use pernix_rules::tasks::{self, FIRST_ISSUES, Parsed, Task};

use crate::core::{Core, CoreError, Render};
use crate::lease::{DAG_MINT_LEASE, LeaseRef, materialize_lease};

/// Standards file under a repo root (D10).
pub const STANDARDS: &str = ".claude/orca-spec/standards.md";
/// Standards over this size add nothing (D10).
pub const STANDARDS_MAX: u64 = 64 * 1024;

/// What a DAG lease's record phase commits (stamped at check).
#[derive(Clone, Debug, Default)]
pub enum Pending {
    #[default]
    None,
    Materialize(Box<MatPlan>),
    Round {
        coord: Coord,
        sha: GitSha,
    },
    Verdict {
        coord: Coord,
        requests: Option<Box<str>>,
    },
}

/// The materialize plan as checked: the record verifies its results against it.
#[derive(Clone, Debug)]
pub struct MatPlan {
    pub from: AttachmentId,
    pub hash: ContentHash,
    /// Topological order.
    pub coords: Vec<PlanCoord>,
    /// Document order.
    pub doc: Vec<Coord>,
    pub orphans: Vec<(Coord, TaskId)>,
}

fn refuse(r: DagRefusal) -> CoreError {
    CoreError::Rule(RuleError::Dag(Box::new(r)))
}

fn bad_plan() -> CoreError {
    CoreError::BadRequest("plan")
}

/// `<root>/.claude/orca-spec/standards.md`; empty, all-blank, over 64 KiB or not UTF-8 adds
/// nothing (D10). Read with `std::fs` only.
pub fn standards(root: &Path) -> Option<Box<str>> {
    let p = root.join(STANDARDS);
    let f = std::fs::File::open(&p).ok()?;
    let mut b = Vec::new();
    if f.take(STANDARDS_MAX + 1).read_to_end(&mut b).is_err() {
        return None;
    }
    if b.len() as u64 > STANDARDS_MAX {
        eprintln!("pernixd: {} over 64 KiB, ignored", p.display());
        return None;
    }
    match String::from_utf8(b) {
        Ok(s) if !s.trim().is_empty() => Some(s.into()),
        Ok(_) => None,
        Err(_) => {
            eprintln!("pernixd: {} is not UTF-8, ignored", p.display());
            None
        }
    }
}

/// The Tasks version and approval hash a materialize reads (R5.1).
fn approved_tasks(item: &Item) -> Result<(AttachmentId, ContentHash), CoreError> {
    let not = || {
        CoreError::Rule(RuleError::DocNotApproved {
            doc: DocKind::Tasks,
        })
    };
    let d = item
        .docs
        .as_deref()
        .map(|d| &d[DocKind::Tasks as usize])
        .ok_or_else(not)?;
    let (Some(at), Some(appr)) = (d.current, d.approval.as_ref()) else {
        return Err(not());
    };
    if d.gate != DocGate::Approved {
        return Err(not());
    }
    let a = item
        .attachments
        .iter()
        .find(|a| a.id == at)
        .ok_or_else(not)?;
    if a.hash != appr.hash {
        return Err(CoreError::Rule(RuleError::DocHashMismatch {
            doc: DocKind::Tasks,
        }));
    }
    Ok((at, appr.hash))
}

fn doc_at(item: &Item, k: DocKind) -> Option<AttachmentId> {
    item.docs.as_deref().and_then(|d| d[k as usize].current)
}

fn invalid(issues: Vec<tasks::Issue>) -> CoreError {
    let errors: Vec<_> = issues
        .into_iter()
        .filter(|i| i.level == IssueLevel::Error)
        .collect();
    refuse(DagRefusal::TasksInvalid {
        errors: u16::try_from(errors.len()).unwrap_or(u16::MAX),
        first: errors.into_iter().take(FIRST_ISSUES).collect(),
    })
}

fn parse(bytes: &[u8]) -> Result<Parsed<'_>, CoreError> {
    tasks::parse_bytes(bytes).map_err(|i| invalid(vec![i]))
}

fn verify_mode(t: &Task<'_>) -> VerifyMode {
    match t.verify {
        None | Some("standard") => VerifyMode::Standard,
        Some("none") => VerifyMode::None,
        Some(v) => VerifyMode::Custom(v.into()),
    }
}

fn find_task<'p>(p: &'p Parsed<'_>, coord: Coord) -> Result<&'p Task<'p>, CoreError> {
    p.tasks
        .iter()
        .find(|t| t.coord == coord.as_str())
        .ok_or_else(|| refuse(DagRefusal::UnknownCoord { coord }))
}

fn state_of(c: &DagCoord) -> DagState {
    if c.escalated.is_some() {
        DagState::Escalated
    } else if c.approved {
        DagState::Approved
    } else if c
        .rounds
        .last()
        .is_some_and(|r| r.verify_task.is_some() && r.verdict.is_none())
    {
        DagState::Verifying
    } else {
        DagState::AwaitingImpl
    }
}

/// `ItemView.dag` (R4.4, R9.1) with the tasks of a `dag` record lost to LWW (ruling a).
pub fn dag_view(item: &Item) -> Option<DagView> {
    let lost = pernix_store::lost_dag_tasks(item);
    let dag = item.dag.as_deref();
    if dag.is_none() && lost.is_empty() {
        return None;
    }
    let coords: &[DagCoord] = dag.map_or(&[], |d| &d.coords);
    let live = || coords.iter().filter(|c| !c.removed);
    let n = |x: usize| u16::try_from(x).unwrap_or(u16::MAX);
    Some(DagView {
        from: dag.map(|d| d.from),
        at: dag.map(|d| d.at),
        approved: n(live().filter(|c| c.approved).count()),
        total: n(live().count()),
        coords: coords
            .iter()
            .map(|c| DagCoordView {
                coord: c.coord,
                title: c.title.clone(),
                state: state_of(c),
                round: n(c.rounds.len()),
                verdict: c.rounds.last().and_then(|r| r.verdict),
                rework: c.rework,
                task: c.task,
                rework_task: c.rework_task,
                removed: c.removed,
                escalated_at: c.escalated,
            })
            .collect(),
        lost: lost
            .into_iter()
            .map(|(coord, task)| DagLostView { coord, task })
            .collect(),
    })
}

/// Index range of the history events committed under `key`.
fn key_range(item: &Item, key: &IdemKey) -> Option<std::ops::Range<usize>> {
    let h = item.history.as_slice();
    let first = h.iter().position(|e| e.key == *key)?;
    let last = h.iter().rposition(|e| e.key == *key)?;
    Some(first..last + 1)
}

/// A fresh coord record from the plan (create, reintroduce, replace).
fn fresh(pc: &PlanCoord, task: TaskId, hash: u64, replaced: Box<[TaskId]>) -> DagCoord {
    DagCoord {
        coord: pc.coord,
        title: pc.title.clone(),
        task,
        replaced,
        pick: pc.pick,
        verify: pc.verify.clone(),
        isolation: pc.isolation,
        spec_hash: hash,
        removed: false,
        rounds: Vec::new(),
        rework: 0,
        rework_task: None,
        approved: false,
        escalated: None,
        grants: 0,
    }
}

fn with_old(prev: &DagCoord) -> Box<[TaskId]> {
    prev.replaced
        .iter()
        .copied()
        .chain(std::iter::once(prev.task))
        .collect()
}

/// The DAG a materialize record commits (D4): every result checked against the plan, every
/// spec hash recomputed from the daemon's render plus the posted dep ids.
#[allow(clippy::too_many_lines, reason = "one pass over results, then orphans")]
fn build(
    item: &Item,
    plan: &MatPlan,
    results: &[CoordResult],
    orphans: &[OrphanResult],
    now: Millis,
) -> Result<MaterializeResult, CoreError> {
    match approved_tasks(item) {
        Ok((at, hash)) if at == plan.from && hash == plan.hash => {}
        _ => return Err(refuse(DagRefusal::PlanChanged)),
    }
    let prev: HashMap<Coord, &DagCoord> = item
        .dag
        .iter()
        .flat_map(|d| &d.coords)
        .map(|c| (c.coord, c))
        .collect();
    let mut done: HashMap<Coord, DagCoord> = HashMap::new();
    let (mut created, mut replaced, mut orphaned, mut unchanged, mut warned) = (0u16, 0, 0, 0, 0);
    for r in results {
        let pc = plan
            .coords
            .iter()
            .find(|c| c.coord == r.coord)
            .ok_or_else(bad_plan)?;
        if done.contains_key(&r.coord) {
            return Err(bad_plan());
        }
        let deps: Vec<TaskId> = pc
            .deps
            .iter()
            .map(|d| done.get(d).map(|c| c.task).ok_or_else(bad_plan))
            .collect::<Result<_, _>>()?;
        if *r.deps != *deps {
            return Err(bad_plan());
        }
        let hash = spec_hash(&pc.spec, &deps);
        let p = prev.get(&r.coord).copied();
        let rec = match (r.action, p, r.task) {
            (CoordAction::Unchanged, Some(p), None) if !p.removed && p.spec_hash == hash => {
                unchanged += 1;
                DagCoord {
                    title: pc.title.clone(),
                    pick: pc.pick,
                    verify: pc.verify.clone(),
                    isolation: pc.isolation,
                    ..p.clone()
                }
            }
            (CoordAction::Create, None, Some(t)) => {
                created += 1;
                fresh(pc, t, hash, Box::new([]))
            }
            (CoordAction::Reintroduce, Some(p), Some(t)) if p.removed => {
                created += 1;
                fresh(pc, t, hash, with_old(p))
            }
            (CoordAction::Replace, Some(p), Some(t))
                if !p.removed && p.spec_hash != hash && r.blocked == Some(p.task) =>
            {
                replaced += 1;
                fresh(pc, t, hash, with_old(p))
            }
            (
                CoordAction::WarnCompleted | CoordAction::WarnDispatched | CoordAction::WarnUnknown,
                Some(p),
                None,
            ) if !p.removed && p.spec_hash != hash => {
                warned += 1;
                p.clone()
            }
            _ => return Err(bad_plan()),
        };
        done.insert(r.coord, rec);
    }
    // Coords gone from the doc stay as history; a blocked or completed one is marked removed.
    let mut gone: Vec<DagCoord> = item
        .dag
        .iter()
        .flat_map(|d| &d.coords)
        .filter(|c| !plan.doc.contains(&c.coord))
        .cloned()
        .collect();
    let mut seen = Vec::new();
    for o in orphans {
        if !plan.orphans.contains(&(o.coord, o.task)) || seen.contains(&(o.coord, o.task)) {
            return Err(bad_plan());
        }
        seen.push((o.coord, o.task));
        match o.action {
            OrphanAction::WarnDispatched | OrphanAction::WarnUnknown => {
                warned += 1;
                continue;
            }
            OrphanAction::Block | OrphanAction::KeptCompleted => orphaned += 1,
        }
        if let Some(g) = gone
            .iter_mut()
            .find(|g| g.coord == o.coord && g.task == o.task)
        {
            g.removed = true;
        } else if let Some(c) = done
            .get_mut(&o.coord)
            .or_else(|| gone.iter_mut().find(|g| g.coord == o.coord))
        {
            // A lost task (ruling a) handled now: kept as a replaced task of its coord.
            let mut r = c.replaced.to_vec();
            r.push(o.task);
            c.replaced = r.into();
        }
        // shortcut: a lost task whose coord is in neither the plan nor the DAG stays `lost`
        // and is offered again on the next materialize; record a removed coord for it if that
        // repeat ever matters.
    }
    let mut coords = Vec::with_capacity(plan.doc.len() + gone.len());
    for c in &plan.doc {
        if let Some(d) = done.remove(c) {
            coords.push(d);
        } else if let Some(p) = prev.get(c) {
            // Not reached this run (interrupted or failed): kept as it was.
            coords.push((*p).clone());
        }
    }
    coords.extend(gone);
    Ok(MaterializeResult {
        dag: Dag {
            from: plan.from,
            hash: plan.hash,
            at: now,
            coords,
        },
        created,
        replaced,
        orphaned,
        unchanged,
        warned,
    })
}

impl Core {
    fn now(&self) -> Millis {
        self.cfg.clock.now()
    }

    /// Bytes of attachment `at` of `id` (at most the 5 MiB attachment cap).
    fn attachment_bytes(&mut self, id: ItemId, at: AttachmentId) -> Result<Vec<u8>, CoreError> {
        let (f, _) = self.attachment(id, at)?;
        let mut b = Vec::new();
        f.take(pernix_model::FILE_MAX + 1)
            .read_to_end(&mut b)
            .map_err(|_| CoreError::Unavailable("attachment"))?;
        Ok(b)
    }

    /// Standards of the repo holding `id` (D10).
    pub fn standards(&self, id: ItemId) -> Option<Box<str>> {
        let slot = self.slot_of(id).ok()?;
        standards(&self.repos[slot].path)
    }

    /// Submit / approve gate for Tasks (RG6): the current Tasks version must pass R2.1-R2.2.
    pub(crate) fn tasks_gate(&mut self, item: &Item, kind: &CommandKind) -> Result<(), CoreError> {
        let tasks = matches!(
            kind,
            CommandKind::SubmitDoc {
                doc: DocKind::Tasks
            } | CommandKind::ApproveDoc {
                doc: DocKind::Tasks,
                ..
            }
        );
        let Some(at) = doc_at(item, DocKind::Tasks).filter(|_| tasks) else {
            return Ok(());
        };
        let bytes = self.attachment_bytes(item.id, at)?;
        tasks::plan_check(&bytes).map_err(refuse)
    }

    /// Lease gate of every DAG mutation: another caller's live DAG lease refuses `Busy`.
    pub(crate) fn dag_gate(&mut self, id: ItemId, actor: &Actor) -> Result<(), CoreError> {
        let now = self.now();
        let by: Vec<LeaseRef<'_>> = match actor {
            Actor::Agent(a) => vec![LeaseRef::Holder(&a.handle)],
            Actor::Human | Actor::System => Vec::new(),
        };
        self.dag_leases
            .gate(id, &by, now)
            .map_err(|h| refuse(DagRefusal::Busy { until: h.until }))
    }

    fn dag_take(
        &mut self,
        id: ItemId,
        actor: &Actor,
        dur: std::time::Duration,
        pending: Pending,
    ) -> Result<(Box<str>, Millis), CoreError> {
        let Actor::Agent(a) = actor else {
            return Err(CoreError::BadRequest("actor"));
        };
        let mut b = [0u8; 8];
        self.cfg.entropy.fill(&mut b);
        let token: Box<str> = b.iter().map(|x| format!("{x:02x}")).collect();
        let now = self.now();
        // Any live lease refuses, the caller's own too: one minting run per item (R5.2, R8.6).
        // A crashed run recovers by abort or expiry.
        let until = self
            .dag_leases
            .take(id, a.handle, token.clone(), now, dur)
            .map_err(|h| refuse(DagRefusal::Busy { until: h.until }))?;
        self.dag_leases.stamp(id, pending);
        Ok((token, until))
    }

    /// Render context of `item` with the repo standards and the plan's All tasks section.
    fn ctx<'a>(
        item: &'a Item,
        standards: Option<&'a str>,
        all_tasks: Option<&'a str>,
    ) -> render::Ctx<'a> {
        render::Ctx {
            item: item.id,
            title: &item.title,
            requirements: doc_at(item, DocKind::Requirements),
            design: doc_at(item, DocKind::Design),
            standards,
            all_tasks,
        }
    }

    /// Check phase (D2): commits at once when no Orca call is needed (Verify none, approve,
    /// escalation, replay) and writes `DagStep::Done`; else takes the item's DAG lease and
    /// writes the plan or the mint. Writes `wire::DagStep` JSON into `out`.
    #[allow(clippy::too_many_arguments, reason = "command inputs plus the writer")]
    pub fn dag_check(
        &mut self,
        id: ItemId,
        key: IdemKey,
        op: DagOp,
        actor: &Actor,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        // The CLI runs these under its verified terminal; the lease names that holder.
        if !matches!(actor, Actor::Agent(_)) {
            return Err(CoreError::BadRequest("actor"));
        }
        let (slot, item) = self.load(id)?;
        guard(&item, actor, Action::SpecDag).map_err(CoreError::Rule)?;
        let now = self.now();
        if self.leases.is_live(id, now) {
            return Err(refuse(DagRefusal::RestartPending));
        }
        self.dag_gate(id, actor)?;
        let step = match op {
            DagOp::Materialize { dry_run } => {
                DagStep::Plan(self.materialize_plan(slot, &item, actor, dry_run)?)
            }
            DagOp::ImplDone { coord, sha, note } => {
                check_text(note.as_deref()).map_err(CoreError::Rule)?;
                match round_step(&item, coord, &sha).map_err(CoreError::Rule)? {
                    RoundStep::Replay { verify_task } => {
                        let outcome = verify_task.map_or(DagOutcome::Approved, |task| {
                            DagOutcome::ReplayVerify { task }
                        });
                        return self.done(slot, &item, None, actor, outcome, render, out);
                    }
                    RoundStep::Approve => {
                        let kind = DagCommand::Round {
                            coord,
                            sha,
                            verify_task: None,
                        };
                        let cmd = dag_cmd(key, kind);
                        return self.done(
                            slot,
                            &item,
                            Some(cmd),
                            actor,
                            DagOutcome::Approved,
                            render,
                            out,
                        );
                    }
                    RoundStep::Mint { round } => {
                        let (spec, c) = self.coord_spec(slot, &item, coord, |t, ctx, s| {
                            verify_spec(t, ctx, &sha, note.as_deref(), s)
                                .map_err(|_| refuse(DagRefusal::VerifyNone { coord }))
                        })?;
                        let (lease, _) = self.dag_take(
                            id,
                            actor,
                            DAG_MINT_LEASE,
                            Pending::Round { coord, sha },
                        )?;
                        DagStep::Mint {
                            lease,
                            kind: MintKind::Verify,
                            coord,
                            round,
                            spec: spec.into(),
                            pick: c.pick,
                            isolation: c.isolation,
                        }
                    }
                }
            }
            DagOp::VerifyDone {
                coord,
                verdict,
                requests,
            } => {
                let step = verdict_step(&item, coord, verdict, requests.as_deref())
                    .map_err(CoreError::Rule)?;
                let commit = |outcome| {
                    let kind = DagCommand::Verdict {
                        coord,
                        verdict,
                        requests: requests.clone(),
                        rework_task: None,
                    };
                    (dag_cmd(key, kind), outcome)
                };
                match step {
                    VerdictStep::Replay { verdict } => {
                        let o = DagOutcome::ReplayVerdict { verdict };
                        return self.done(slot, &item, None, actor, o, render, out);
                    }
                    VerdictStep::Approve => {
                        let (cmd, o) = commit(DagOutcome::Approved);
                        return self.done(slot, &item, Some(cmd), actor, o, render, out);
                    }
                    VerdictStep::Escalate { rejects } => {
                        let (cmd, o) = commit(DagOutcome::Escalated { rejects });
                        return self.done(slot, &item, Some(cmd), actor, o, render, out);
                    }
                    VerdictStep::Mint { n } => {
                        let req = requests.as_deref().unwrap_or("");
                        let (spec, c) = self.coord_spec(slot, &item, coord, |t, ctx, s| {
                            rework_spec(t, ctx, n, req, s);
                            Ok(())
                        })?;
                        let (lease, _) = self.dag_take(
                            id,
                            actor,
                            DAG_MINT_LEASE,
                            Pending::Verdict {
                                coord,
                                requests: requests.clone(),
                            },
                        )?;
                        DagStep::Mint {
                            lease,
                            kind: MintKind::Rework,
                            coord,
                            round: u16::from(n),
                            spec: spec.into(),
                            pick: c.pick,
                            isolation: c.isolation,
                        }
                    }
                }
            }
        };
        serde_json::to_writer(out, &step).map_err(|_| CoreError::Unavailable("json"))
    }

    /// `DagStep::Done` JSON: `cmd` committed (or none: a replay that changes nothing).
    #[allow(clippy::too_many_arguments, reason = "command inputs plus the writer")]
    fn done(
        &mut self,
        slot: usize,
        item: &Item,
        cmd: Option<Command>,
        actor: &Actor,
        outcome: DagOutcome,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let mut applied = Vec::new();
        match cmd {
            Some(cmd) => self.apply(
                item.id,
                cmd,
                actor,
                Channel::CliTerminal,
                render,
                &mut applied,
            )?,
            None => self.write_applied(
                slot,
                item,
                0..0,
                None,
                true,
                actor,
                Channel::CliTerminal,
                render,
                &mut applied,
            ),
        }
        out.extend_from_slice(br#"{"done":{"applied":"#);
        out.extend_from_slice(&applied);
        out.extend_from_slice(br#","outcome":"#);
        serde_json::to_writer(&mut *out, &outcome).map_err(|_| CoreError::Unavailable("json"))?;
        out.extend_from_slice(b"}}");
        Ok(())
    }

    /// The coord's record and its spec rendered by `f` from the Tasks version the DAG was
    /// materialized from (R6.6 pin).
    fn coord_spec(
        &mut self,
        slot: usize,
        item: &Item,
        coord: Coord,
        f: impl FnOnce(&Task<'_>, &render::Ctx<'_>, &mut String) -> Result<(), CoreError>,
    ) -> Result<(String, DagCoord), CoreError> {
        let dag = item
            .dag
            .as_deref()
            .ok_or_else(|| refuse(DagRefusal::NotMaterialized))?;
        let c = dag
            .coords
            .iter()
            .find(|c| c.coord == coord)
            .ok_or_else(|| refuse(DagRefusal::UnknownCoord { coord }))?
            .clone();
        let bytes = self.attachment_bytes(item.id, dag.from)?;
        let p = parse(&bytes)?;
        let t = find_task(&p, coord)?;
        let std = standards(&self.repos[slot].path);
        let mut s = String::new();
        f(t, &Self::ctx(item, std.as_deref(), p.all_tasks), &mut s)?;
        Ok((s, c))
    }

    /// Materialize plan (R5.1): approved Tasks at its approval hash, parsed, validated with the
    /// core matrix, every spec rendered with standards, topo order, orphans and lost tasks.
    fn materialize_plan(
        &mut self,
        slot: usize,
        item: &Item,
        actor: &Actor,
        dry_run: bool,
    ) -> Result<MaterializePlan, CoreError> {
        let (from, hash) = approved_tasks(item)?;
        let bytes = self.attachment_bytes(item.id, from)?;
        let p = parse(&bytes)?;
        let check = tasks::validate(&p, Some(&self.matrix));
        if !check.ok() {
            return Err(invalid(check.issues));
        }
        let std = standards(&self.repos[slot].path);
        let ctx = Self::ctx(item, std.as_deref(), p.all_tasks);
        let prev = |c: Coord| {
            item.dag
                .iter()
                .flat_map(|d| &d.coords)
                .find(|x| x.coord == c)
        };
        let mut coords = Vec::with_capacity(p.tasks.len());
        for i in tasks::topo(&p) {
            let Some(t) = p.tasks.get(i) else { continue };
            let coord = tasks::coord(t).ok_or_else(|| invalid(Vec::new()))?;
            let mut spec = String::new();
            impl_spec(t, &ctx, &mut spec);
            let deps = t
                .deps
                .iter()
                .map(|d| parse_coord(d).map_err(|_| invalid(Vec::new())))
                .collect::<Result<_, _>>()?;
            let pick = tasks::pick(t.agent, &self.matrix).map_err(|i| invalid(vec![i]))?;
            coords.push(PlanCoord {
                coord,
                title: tasks::record_title(t),
                spec: spec.into(),
                deps,
                pick,
                verify: verify_mode(t),
                isolation: t.isolation == Some("worktree"),
                prev: prev(coord).map(|c| Prev {
                    task: c.task,
                    spec_hash: c.spec_hash,
                    removed: c.removed,
                }),
            });
        }
        let doc: Vec<Coord> = p.tasks.iter().filter_map(tasks::coord).collect();
        let mut orphans: Vec<(Coord, TaskId)> = item
            .dag
            .iter()
            .flat_map(|d| &d.coords)
            .filter(|c| !c.removed && !doc.contains(&c.coord))
            .map(|c| (c.coord, c.task))
            .collect();
        for l in pernix_store::lost_dag_tasks(item) {
            if !orphans.contains(&l) {
                orphans.push(l);
            }
        }
        let mut plan = MaterializePlan {
            lease: None,
            from,
            coords,
            orphans,
            lease_until: None,
        };
        if !dry_run {
            let pending = Pending::Materialize(Box::new(MatPlan {
                from,
                hash,
                coords: plan.coords.clone(),
                doc,
                orphans: plan.orphans.clone(),
            }));
            let dur = materialize_lease(plan.coords.len(), plan.orphans.len());
            let (lease, until) = self.dag_take(item.id, actor, dur, pending)?;
            plan.lease = Some(lease);
            plan.lease_until = Some(until);
        }
        Ok(plan)
    }

    /// Record phase (D2, "Leases"): passes with the caller's own live lease, or with none as
    /// the replay of an applied key; else `LeaseLost`. The lease is released either way.
    /// Writes `wire::Applied` JSON into `out`.
    #[allow(clippy::too_many_arguments, reason = "record inputs plus the writer")]
    pub fn dag_record(
        &mut self,
        id: ItemId,
        key: IdemKey,
        lease: &str,
        rec: DagRecord,
        actor: &Actor,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let (slot, item) = self.load(id)?;
        let now = self.now();
        if let Some(range) = key_range(&item, &key) {
            self.dag_leases.release(id, LeaseRef::Token(lease), now);
            self.write_applied(
                slot,
                &item,
                range,
                None,
                true,
                actor,
                Channel::CliTerminal,
                render,
                out,
            );
            return Ok(());
        }
        let Some(pending) = self.dag_leases.data(id, lease, now).cloned() else {
            return Err(refuse(DagRefusal::LeaseLost));
        };
        let r = self.record_pending(slot, &item, key, pending, rec, actor, render, out);
        self.dag_leases.release(id, LeaseRef::Token(lease), now);
        r
    }

    #[allow(clippy::too_many_arguments, reason = "record inputs plus the writer")]
    fn record_pending(
        &mut self,
        slot: usize,
        item: &Item,
        key: IdemKey,
        pending: Pending,
        rec: DagRecord,
        actor: &Actor,
        render: Render<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), CoreError> {
        let kind = match (pending, rec) {
            (
                Pending::Materialize(plan),
                DagRecord::Materialize {
                    results,
                    orphans,
                    failed,
                    interrupted,
                },
            ) => {
                if let Some((c, e)) = failed {
                    eprintln!("pernixd: materialize of {} failed at {c}: {e}", item.id);
                } else if interrupted {
                    eprintln!("pernixd: materialize of {} interrupted", item.id);
                }
                let r = build(item, &plan, &results, &orphans, self.now())?;
                let same = item
                    .dag
                    .as_deref()
                    .is_some_and(|d| d.from == r.dag.from && d.coords == r.dag.coords);
                if same {
                    // An unchanged rerun writes nothing (R5.4).
                    self.write_applied(
                        slot,
                        item,
                        0..0,
                        None,
                        false,
                        actor,
                        Channel::CliTerminal,
                        render,
                        out,
                    );
                    return Ok(());
                }
                DagCommand::Materialize(Box::new(r))
            }
            (Pending::Round { coord, sha }, DagRecord::Mint { task }) => DagCommand::Round {
                coord,
                sha,
                verify_task: Some(task),
            },
            (Pending::Verdict { coord, requests }, DagRecord::Mint { task }) => {
                DagCommand::Verdict {
                    coord,
                    verdict: DagVerdict::Reject,
                    requests,
                    rework_task: Some(task),
                }
            }
            _ => return Err(CoreError::BadRequest("rec")),
        };
        self.apply(
            item.id,
            dag_cmd(key, kind),
            actor,
            Channel::CliTerminal,
            render,
            out,
        )
    }

    /// Abort (D2): releases the DAG lease named by token or holder; absent or expired = no-op.
    pub fn dag_abort(&mut self, id: ItemId, by: LeaseRef<'_>) {
        let now = self.now();
        self.dag_leases.release(id, by, now);
    }

    /// One coord's impl spec, or with `verify` its verifier spec, from the pinned Tasks
    /// version (R6.6, R6.7).
    pub fn dag_spec(
        &mut self,
        id: ItemId,
        coord: Coord,
        verify: Option<(&GitSha, Option<&str>)>,
    ) -> Result<String, CoreError> {
        let (slot, item) = self.load(id)?;
        let (spec, _) = self.coord_spec(slot, &item, coord, |t, ctx, s| match verify {
            Some((sha, note)) => verify_spec(t, ctx, sha, note, s)
                .map_err(|_| refuse(DagRefusal::VerifyNone { coord })),
            None => {
                impl_spec(t, ctx, s);
                Ok(())
            }
        })?;
        Ok(spec)
    }
}

fn dag_cmd(key: IdemKey, kind: DagCommand) -> Command {
    Command {
        key,
        kind: CommandKind::Dag(Box::new(kind)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standards_rules() {
        let d = std::env::temp_dir().join(format!("pernix-std-{}", std::process::id()));
        let f = d.join(STANDARDS);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        assert_eq!(standards(&d), None);
        std::fs::write(&f, " \n\t\n").unwrap();
        assert_eq!(standards(&d), None);
        std::fs::write(&f, [0xff, 0xfe]).unwrap();
        assert_eq!(standards(&d), None);
        std::fs::write(&f, "x".repeat(64 * 1024 + 1)).unwrap();
        assert_eq!(standards(&d), None);
        std::fs::write(&f, "- be terse\n").unwrap();
        assert_eq!(standards(&d).as_deref(), Some("- be terse\n"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
