//! Pause agents per project (pause-agents C2, C3, C9): store a pause or resume in
//! `settings.json`, refuse agent starts of a paused project, show paused projects and who is
//! still stopping.

use std::collections::{HashMap, HashSet};

use pernix_model::text::{check_body, check_quote};
use pernix_model::wire::{
    self, AgentSeen, AgentState, AgentWho, PauseBy, PauseView, ProjectPauseChange,
};
use pernix_model::{Action, Actor, Handle, Item, ItemId, Millis, ProjectKey, RuleError};
use pernix_orca::{Agent, Terminal, Worker};

use crate::core::{Core, CoreError};
use crate::liveness::Open;
use crate::orca::Published;
use crate::watch::over;

impl Core {
    /// `POST /api/pauses` (C2): pause every named project, all or nothing.
    pub fn pause(
        &mut self,
        req: wire::PauseRequest,
        actor: &Actor,
    ) -> Result<wire::Pauses, CoreError> {
        self.change(
            req.projects,
            req.quote.as_deref(),
            req.reason.as_deref(),
            actor,
            true,
        )
    }

    /// `POST /api/pauses/resume` (C2): resume every named project, all or nothing. No stopping
    /// check: it works at any time (R7.6).
    pub fn resume(
        &mut self,
        req: wire::ResumeRequest,
        actor: &Actor,
    ) -> Result<wire::Pauses, CoreError> {
        self.change(req.projects, req.quote.as_deref(), None, actor, false)
    }

    /// Shared order of C2: actor, quote, reason, known projects, state, one save.
    fn change(
        &mut self,
        mut keys: Vec<String>,
        quote: Option<&str>,
        reason: Option<&str>,
        actor: &Actor,
        paused: bool,
    ) -> Result<wire::Pauses, CoreError> {
        let human = *actor == Actor::Human;
        let foreman = matches!(actor, Actor::Agent(a) if a.foreman);
        if !human && !foreman {
            return Err(CoreError::Rule(RuleError::HumanOnly {
                action: Action::PauseAgents,
            }));
        }
        if !human && quote.is_none() {
            return Err(CoreError::Rule(RuleError::HumanWordRequired));
        }
        if let Some(q) = quote {
            check_quote(q).map_err(|e| CoreError::Rule(RuleError::Text(e)))?;
        }
        let reason = match reason {
            Some(r) => check_body(r)
                .map_err(|_| CoreError::BadRequest("reason"))?
                .trim(),
            None => "",
        };
        let reason = (!reason.is_empty()).then(|| reason.to_owned());
        keys.sort_unstable();
        keys.dedup();
        if keys.is_empty() {
            return Err(CoreError::BadRequest("projects"));
        }
        // Projects named by the Pernix project key, the Orca project name (project_of, D1).
        // Resume works on the stored pause alone: a project gone from Orca can still resume.
        let rows = &self.orca_projects.projects.rows;
        if paused && keys.iter().any(|k| !rows.iter().any(|p| *p.name == **k)) {
            return Err(CoreError::NoEntry("project"));
        }
        if let Some(k) = keys
            .iter()
            .find(|k| self.project_pause(k).is_some() == paused)
        {
            let project = k.as_str().into();
            return Err(CoreError::Rule(if paused {
                RuleError::ProjectAlreadyPaused { project }
            } else {
                RuleError::ProjectNotPaused { project }
            }));
        }
        let at = self.cfg.clock.now();
        let mut next = self.settings.clone();
        // shortcut: no cap, each change is a human's word; cap it when settings.json grows.
        next.pauses
            .extend(keys.into_iter().map(|project| ProjectPauseChange {
                project,
                paused,
                reason: reason.clone(),
                at,
                by: *actor,
                quote: quote.map(str::to_owned),
            }));
        let from = self.settings.pauses.len();
        self.save_settings(next)?;
        self.pauses_changed(from, at);
        self.log.resync();
        Ok(wire::Pauses {
            pauses: self.pause_views(),
        })
    }

    /// The pause of `project` when it is paused now (C2).
    pub fn project_pause(&self, project: &str) -> Option<&ProjectPauseChange> {
        self.settings
            .paused()
            .find(|(k, _)| *k == project)
            .map(|(_, c)| c)
    }

    /// Every paused project, by key (C7).
    pub fn pause_views(&self) -> Vec<PauseView> {
        self.settings.paused().map(|(_, c)| view(c)).collect()
    }

    /// The view of `project`'s pause, absent when not paused (C7, R7.5).
    pub fn pause_view(&self, project: &str) -> Option<PauseView> {
        self.project_pause(project).map(view)
    }

    /// C3: an agent start of an item in a paused project is refused; nothing is written.
    pub(crate) fn refuse_paused(&self, item: &Item) -> Result<(), CoreError> {
        let project = item.project.as_str();
        match self.project_pause(project) {
            None => Ok(()),
            Some(c) => Err(CoreError::Rule(RuleError::ProjectPaused {
                project: project.into(),
                reason: c.reason.as_deref().map(Into::into),
            })),
        }
    }
}

fn view(c: &ProjectPauseChange) -> PauseView {
    PauseView {
        project: c.project.clone(),
        // The key is the Orca project name (D1), so the row's name is the key itself.
        name: c.project.clone(),
        reason: c.reason.clone(),
        by: if c.by == Actor::Human {
            PauseBy::Human
        } else {
            PauseBy::Foreman
        },
        at: c.at,
    }
}

/// A pause line owed to an audience key that still counts it as stopping (C9 "Line bell").
/// `Rung` carries the line's time: with the handle it names the line in [`Woke`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBell {
    /// No send yet, and the doorbell will send.
    Owed,
    /// A send Orca accepted or held, at or after the line's time.
    Rung(Millis),
}

/// Rung lines after which Orca showed the agent row working or blocked once after an idle
/// publish, or gone: Orca's row decides again (C9). Memory only. `false` = an idle publish seen
/// since the send: the turn running at the send (or the one Orca held the mail for) has ended.
#[derive(Debug, Default)]
pub struct Woke(HashMap<(Handle, Millis), bool>);

impl Woke {
    /// Notes, on an Orca publish, every rung line whose agent row now shows a new turn.
    pub fn observe(&mut self, p: &Published, bells: &HashMap<Handle, LineBell>) {
        self.0
            .retain(|(h, at), _| bells.get(h) == Some(&LineBell::Rung(*at)));
        for (h, b) in bells {
            let LineBell::Rung(at) = *b else { continue };
            let term = p.terms.at(h.as_str());
            let turn = term
                .and_then(|r| agent_row(p, r))
                .is_some_and(|a| &*a.state == "working" || a.blocked == Some(true));
            let e = self.0.entry((*h, at));
            if term.is_none() {
                e.insert_entry(true);
            } else if !turn {
                e.or_insert(false);
            } else if let std::collections::hash_map::Entry::Occupied(mut o) = e {
                o.insert(true);
            }
        }
    }

    /// `bells` without the rung lines Orca's row decides again.
    pub fn filter(&self, mut bells: HashMap<Handle, LineBell>) -> HashMap<Handle, LineBell> {
        bells.retain(
            |h, b| !matches!(*b, LineBell::Rung(at) if self.0.get(&(*h, at)) == Some(&true)),
        );
        bells
    }
}

/// The foreman facts of the restart view (C9), engine memory.
#[derive(Debug, Default)]
pub struct ForemanClear {
    /// Handles of the foreman's watch keys at the last Orca publish.
    pub foremen: Vec<Handle>,
    /// Paused projects whose foreman turns no longer count for them.
    pub clear: HashSet<ProjectKey>,
}

impl ForemanClear {
    /// On an Orca publish: `P` turns clear once its pause line is delivered to every foreman key
    /// (`heard`) and no foreman agent row works.
    pub fn update(
        &mut self,
        p: &Published,
        foremen: Vec<Handle>,
        heard: &[ProjectKey],
        paused: &[ProjectKey],
    ) {
        self.foremen = foremen;
        self.clear.retain(|k| paused.contains(k));
        let working = self.foremen.iter().any(|h| {
            p.terms
                .at(h.as_str())
                .and_then(|r| agent_row(p, r))
                .is_some_and(|a| &*a.state == "working")
        });
        if !working {
            self.clear
                .extend(heard.iter().filter(|k| paused.contains(k)));
        }
    }
}

/// Running workers of `o` (wait-permission D5 2): rows of the runs it coordinates on any of its
/// handles, not over. A run coordinated by one of these workers is not followed.
pub(crate) fn workers_of<'p>(p: &'p Published, o: &Open) -> Vec<&'p Worker> {
    let snap = &p.snap;
    let hs = p.terms.ids().handles(o.handle.as_str(), &p.terms);
    snap.runs
        .rows
        .iter()
        .filter(|r| {
            r.coordinator_handle
                .as_deref()
                .is_some_and(|c| hs.iter().any(|h| h.as_str() == c))
        })
        .flat_map(|r| {
            snap.workers
                .rows
                .iter()
                .filter(move |w| w.run_id.as_deref() == Some(&*r.id) && !over(w))
        })
        .collect()
}

/// The Orca agent row on terminal `r` (liveness join).
pub(crate) fn agent_row<'p>(p: &'p Published, r: &Terminal) -> Option<&'p Agent> {
    p.snap.agents.rows.iter().find(|a| a.pane_key == r.pane_key)
}

/// State of an agent by its terminal row and line bell (C9 table); `None` = not listed.
fn state_of(p: &Published, term: Option<&Terminal>, bell: Option<LineBell>) -> Option<AgentState> {
    let Some(a) = agent_row(p, term?) else {
        // The line bell row comes first in the C9 table.
        return Some(if bell.is_some() {
            AgentState::Working
        } else {
            AgentState::Unseen
        });
    };
    if a.blocked == Some(true) {
        Some(AgentState::Waiting)
    } else if bell.is_some() || &*a.state == "working" {
        Some(AgentState::Working)
    } else {
        None
    }
}

/// The restart view (C9, R9.1-R9.5): every agent on this computer that is not idle, by Orca's
/// rows. Agents of a paused project carry it; any other agent has `project: None`. `p: None` =
/// Orca not read yet, seen as unavailable.
#[allow(clippy::too_many_arguments)] // the C9 inputs, each read once
pub fn seen(
    p: Option<&Published>,
    open: &[Open],
    titles: &dyn Fn(ItemId) -> Option<String>,
    project_of: &dyn Fn(ItemId) -> Option<ProjectKey>,
    paused: &[ProjectKey],
    clear: &ForemanClear,
    bells: &HashMap<Handle, LineBell>,
) -> Vec<AgentSeen> {
    let up = p.filter(|p| crate::orca::up(&p.state));
    let mut out = Vec::new();
    // Panes already listed: an agent counts once, and not again as `Other`.
    let mut panes: HashSet<&str> = HashSet::new();
    let push = |out: &mut Vec<AgentSeen>, project: Option<ProjectKey>, who, title, state| {
        out.push(AgentSeen {
            project: project.map(|k| k.as_str().to_owned()),
            who,
            title,
            state,
        });
    };
    for o in open {
        let project = project_of(o.item).filter(|k| paused.contains(k));
        let title = titles(o.item);
        let Some(p) = up else {
            push(
                &mut out,
                project,
                AgentWho::Agent,
                title,
                AgentState::Unseen,
            );
            continue;
        };
        let snap = &p.snap;
        let worker = snap
            .workers
            .rows
            .iter()
            .find(|w| *w.dispatch_id == *o.dispatch.as_str());
        let term = worker
            .and_then(|w| w.terminal_handle.as_deref())
            .and_then(|h| p.terms.row(h))
            .or_else(|| p.terms.at(o.handle.as_str()));
        if let Some(r) = term
            && !panes.insert(&r.pane_key)
        {
            continue;
        }
        let state = if worker.is_some_and(|w| w.terminal_handle.is_none()) {
            Some(AgentState::Unseen) // chat assignee: no terminal to read
        } else {
            state_of(p, term, bells.get(&o.handle).copied())
        };
        if let Some(s) = state {
            push(&mut out, project, AgentWho::Agent, title.clone(), s);
        }
        for w in workers_of(p, o) {
            let Some(t) = w.terminal_handle.as_deref() else {
                push(
                    &mut out,
                    project,
                    AgentWho::Worker,
                    title.clone(),
                    AgentState::Unseen,
                );
                continue;
            };
            let term = p.terms.row(t);
            if let Some(r) = term
                && !panes.insert(&r.pane_key)
            {
                continue;
            }
            if let Some(s) = state_of(p, term, None) {
                push(&mut out, project, AgentWho::Worker, title.clone(), s);
            }
        }
    }
    // The foreman counts for each paused project it is not clear of, else as another agent.
    let state = if let Some(p) = up {
        let mut s = None;
        for h in &clear.foremen {
            let Some(r) = p.terms.at(h.as_str()) else {
                continue;
            };
            if !panes.insert(&r.pane_key) {
                continue;
            }
            let b = state_of(p, Some(r), bells.get(h).copied());
            // The strongest of its terminals: waiting, then working, then unseen.
            s = match (s, b) {
                (Some(AgentState::Waiting), _) | (_, Some(AgentState::Waiting)) => {
                    Some(AgentState::Waiting)
                }
                (Some(AgentState::Working), _) | (_, Some(AgentState::Working)) => {
                    Some(AgentState::Working)
                }
                (a, b) => a.or(b),
            };
        }
        s
    } else {
        Some(AgentState::Unseen)
    };
    if let Some(s) = state {
        let mut owed = paused
            .iter()
            .filter(|k| !clear.clear.contains(k))
            .peekable();
        if owed.peek().is_none() {
            push(&mut out, None, AgentWho::Foreman, None, s);
        }
        for k in owed {
            push(&mut out, Some(*k), AgentWho::Foreman, None, s);
        }
    }
    if let Some(p) = up {
        for a in p.snap.agents.rows.iter() {
            if panes.contains(&*a.pane_key) {
                continue;
            }
            let s = if a.blocked == Some(true) {
                AgentState::Waiting
            } else if &*a.state == "working" {
                AgentState::Working
            } else {
                continue;
            };
            push(&mut out, None, AgentWho::Other, None, s);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pernix_model::text::{parse_dispatch_id, parse_handle, parse_project_key};
    use pernix_model::{AgentName, ItemId};
    use pernix_orca::bell::Mailbox;
    use pernix_orca::{OrcaState, Path, Reason, Run, Worker};

    use super::*;
    use crate::journal::{Op, Out, State};
    use crate::verify::tests::{published, term};
    use crate::watch::line_bell;

    type Row<'a> = (Option<&'a str>, AgentWho, Option<&'a str>, AgentState);
    /// Name, Orca rows, open assignments, line bells, expected view.
    type Case<'a> = (
        &'a str,
        Fake,
        &'a [Open],
        &'a HashMap<Handle, LineBell>,
        Vec<Row<'a>>,
    );

    fn h(s: &str) -> Handle {
        parse_handle(s).unwrap()
    }

    fn pk(s: &str) -> ProjectKey {
        parse_project_key(s).unwrap()
    }

    fn agent(pane: &str, state: &str, blocked: bool) -> Agent {
        Agent {
            worktree_id: "w".into(),
            pane_key: pane.into(),
            parent_pane_key: None,
            state: state.into(),
            agent_type: None,
            blocked: blocked.then_some(true),
            blocked_source: None,
            address: None,
            state_started_at: None,
            last_assistant_message: None,
            program_kind: None,
            program_message: None,
            wait_source: None,
            wait_reason: None,
            wait_since: None,
        }
    }

    fn worker(d: &str, run: &str, term: Option<&str>, status: &str) -> Worker {
        Worker {
            dispatch_id: d.into(),
            task_id: None,
            run_id: Some(run.into()),
            terminal_handle: term.map(Into::into),
            terminal_state: None,
            dispatch_status: Some(status.into()),
            worktree_id: None,
            liveness: None,
            liveness_source: None,
            observed_at: None,
            outcome: None,
            requires_action: None,
            incarnation: None,
        }
    }

    /// Orca rows: terminal `term_<x>` on pane `p<x>` with an agent row `(state, blocked)`, or a
    /// terminal without one (`None`).
    struct Fake {
        terms: Vec<(&'static str, Option<(&'static str, bool)>)>,
        /// Agent rows on panes without a terminal Pernix knows.
        stray: &'static [(&'static str, &'static str)],
        runs: &'static [(&'static str, &'static str)],
        workers: Vec<Worker>,
        up: bool,
    }

    fn publish(f: &Fake) -> Published {
        let rows = f
            .terms
            .iter()
            .map(|(x, _)| term(&format!("term_{x}"), &format!("p{x}"), None, "w"))
            .collect();
        let runs: Vec<Run> = f
            .runs
            .iter()
            .map(|(id, c)| Run {
                id: (*id).into(),
                coordinator_handle: Some(format!("term_{c}").into()),
            })
            .collect();
        let mut p = published(rows, &runs, &f.workers, Path::Socket);
        let s = Arc::make_mut(&mut p.snap);
        s.agents.rows = f
            .terms
            .iter()
            .filter_map(|(x, a)| a.map(|(st, b)| agent(&format!("p{x}"), st, b)))
            .chain(f.stray.iter().map(|(pane, st)| agent(pane, st, false)))
            .collect::<Vec<_>>()
            .into();
        s.runs.rows = runs.into();
        s.workers.rows = f.workers.clone().into();
        if !f.up {
            p.state = OrcaState::Unavailable {
                reason: Reason::Unreachable,
                since: 0,
                last_good_read: None,
            };
        }
        p
    }

    /// Open assignment of item `n` (title `t<n>`, project `P`, or `Q` from 50) on `term_<x>`.
    fn open(n: u8, x: &str) -> Open {
        Open {
            item: ItemId::from_raw([n; 5]),
            dispatch: parse_dispatch_id(&format!("ctx_{n:012x}")).unwrap(),
            handle: h(&format!("term_{x}")),
            agent: AgentName::new("claude").unwrap(),
            model: None,
            started: Millis(0),
        }
    }

    fn run(
        f: &Fake,
        open: &[Open],
        clear: &ForemanClear,
        bells: &HashMap<Handle, LineBell>,
    ) -> Vec<AgentSeen> {
        let titles = |id: ItemId| Some(format!("t{}", id.raw()[0]));
        let project_of = |id: ItemId| Some(pk(if id.raw()[0] < 50 { "P" } else { "Q" }));
        seen(
            Some(&publish(f)),
            open,
            &titles,
            &project_of,
            &[pk("P")],
            clear,
            bells,
        )
    }

    fn rows(v: &[AgentSeen]) -> Vec<Row<'_>> {
        v.iter()
            .map(|a| (a.project.as_deref(), a.who, a.title.as_deref(), a.state))
            .collect()
    }

    const P: Option<&str> = Some("P");

    fn fake(terms: &[(&'static str, Option<(&'static str, bool)>)]) -> Fake {
        Fake {
            terms: terms.to_vec(),
            stray: &[],
            runs: &[],
            workers: Vec::new(),
            up: true,
        }
    }

    #[test]
    fn seen_table() {
        use AgentState::{Unseen, Waiting, Working};
        use AgentWho::{Agent as A, Foreman as F, Other as O, Worker as W};
        let none = HashMap::new();
        let nobody = ForemanClear::default();
        let working = Some(("working", false));
        let idle = Some(("done", false));
        let at = Millis(5);
        let bell = |b| HashMap::from([(h("term_a"), b)]);
        let (owed, rung) = (bell(LineBell::Owed), bell(LineBell::Rung(at)));
        let one = [open(1, "a")];
        let other = [open(60, "b")];
        let cases: Vec<Case<'_>> = vec![
            (
                "assignee working",
                fake(&[("a", working)]),
                &one,
                &none,
                vec![(P, A, Some("t1"), Working)],
            ),
            ("assignee idle", fake(&[("a", idle)]), &one, &none, vec![]),
            (
                "assignee blocked",
                fake(&[("a", Some(("working", true)))]),
                &one,
                &none,
                vec![(P, A, Some("t1"), Waiting)],
            ),
            ("assignee gone", fake(&[]), &one, &none, vec![]),
            (
                "no agent row",
                fake(&[("a", None)]),
                &one,
                &none,
                vec![(P, A, Some("t1"), Unseen)],
            ),
            // Unreachable: its doorbell has no send left, so no bell; the row decides.
            (
                "unreachable but working",
                fake(&[("a", working)]),
                &one,
                &none,
                vec![(P, A, Some("t1"), Working)],
            ),
            (
                "other project's assignee",
                fake(&[("b", working)]),
                &other,
                &none,
                vec![(None, A, Some("t60"), Working)],
            ),
            (
                "idle + owed",
                fake(&[("a", idle)]),
                &one,
                &owed,
                vec![(P, A, Some("t1"), Working)],
            ),
            (
                "idle + rung",
                fake(&[("a", idle)]),
                &one,
                &rung,
                vec![(P, A, Some("t1"), Working)],
            ),
            (
                "blocked + owed",
                fake(&[("a", Some(("done", true)))]),
                &one,
                &owed,
                vec![(P, A, Some("t1"), Waiting)],
            ),
            (
                "no agent row + owed",
                fake(&[("a", None)]),
                &one,
                &owed,
                vec![(P, A, Some("t1"), Working)],
            ),
            (
                "delivered + idle",
                fake(&[("a", idle)]),
                &one,
                &none,
                vec![],
            ),
        ];
        for (name, f, open, bells, want) in &cases {
            assert_eq!(rows(&run(f, open, &nobody, bells)), *want, "{name}");
        }

        // Run workers of the coordinator: one working, one settled (its row still working, so
        // another agent on this computer, not P's), one chat worker.
        let mut f = fake(&[("a", idle), ("w1", working), ("w2", working)]);
        f.runs = &[("run_a", "a")];
        f.workers = vec![
            worker("ctx_00000000000a", "run_a", Some("term_w1"), "running"),
            worker("ctx_00000000000b", "run_a", Some("term_w2"), "succeeded"),
            worker("ctx_00000000000c", "run_a", None, "running"),
        ];
        assert_eq!(
            rows(&run(&f, &one, &nobody, &none)),
            [
                (P, W, Some("t1"), Working),
                (P, W, Some("t1"), Unseen),
                (None, O, None, Working)
            ],
            "run workers"
        );

        // Unmatched agent rows: working listed, idle not.
        let mut f = fake(&[]);
        f.stray = &[("px", "working"), ("py", "done")];
        assert_eq!(
            rows(&run(&f, &[], &nobody, &none)),
            [(None, O, None, Working)],
            "unmatched"
        );

        // Foreman: counts for P until clear, then as another agent.
        let f = fake(&[("f", working)]);
        let mut clear = ForemanClear {
            foremen: vec![h("term_f")],
            clear: HashSet::new(),
        };
        assert_eq!(
            rows(&run(&f, &[], &clear, &none)),
            [(P, F, None, Working)],
            "foreman"
        );
        clear.clear.insert(pk("P"));
        assert_eq!(
            rows(&run(&f, &[], &clear, &none)),
            [(None, F, None, Working)],
            "foreman clear"
        );
        // `update`: P turns clear only once its line is heard and no foreman row works.
        let mut c = ForemanClear::default();
        c.update(&publish(&f), vec![h("term_f")], &[pk("P")], &[pk("P")]);
        assert!(c.clear.is_empty(), "foreman still working");
        c.update(
            &publish(&fake(&[("f", idle)])),
            vec![h("term_f")],
            &[],
            &[pk("P")],
        );
        assert!(c.clear.is_empty(), "line not heard");
        c.update(
            &publish(&fake(&[("f", idle)])),
            vec![h("term_f")],
            &[pk("P")],
            &[pk("P")],
        );
        assert!(c.clear.contains(&pk("P")), "clear");

        // Orca unavailable: assignees and the foreman are unseen.
        let mut f = fake(&[("a", working)]);
        f.up = false;
        clear.clear.clear();
        assert_eq!(
            rows(&run(&f, &one, &clear, &none)),
            [(P, A, Some("t1"), Unseen), (P, F, None, Unseen)],
            "orca unavailable"
        );
        // Orca down, no open assignee, no foreman key known yet: the foreman is unseen.
        assert_eq!(
            rows(&run(&f, &[], &nobody, &none)),
            [(P, F, None, Unseen)],
            "orca unavailable, no foremen"
        );
        // Orca not read yet: as unavailable.
        let v = seen(
            None,
            &one,
            &|_| Some("t1".into()),
            &|_| Some(pk("P")),
            &[pk("P")],
            &nobody,
            &none,
        );
        assert_eq!(
            rows(&v),
            [(P, A, Some("t1"), Unseen), (P, F, None, Unseen)],
            "no publish"
        );

        // Rung while the row works (the turn running at the send), then idle: still stopping.
        let (working_f, idle_f) = (fake(&[("a", working)]), fake(&[("a", idle)]));
        let mut woke = Woke::default();
        woke.observe(&publish(&working_f), &rung);
        woke.observe(&publish(&idle_f), &rung);
        assert_eq!(
            rows(&run(&idle_f, &one, &nobody, &woke.filter(rung.clone()))),
            [(P, A, Some("t1"), Working)],
            "rung at a turn, then idle"
        );
        // Then Orca shows a new turn, then idle: not listed.
        woke.observe(&publish(&working_f), &rung);
        assert_eq!(
            rows(&run(&idle_f, &one, &nobody, &woke.filter(rung.clone()))),
            [],
            "rung, woke"
        );
        // Still rung before any turn: stopping.
        let mut woke = Woke::default();
        woke.observe(&publish(&idle_f), &rung);
        assert_eq!(woke.filter(rung.clone()), rung, "rung, not woke");

        // Line bell of the key on `term_a`, line at `at`.
        let p = publish(&fake(&[("a", idle)]));
        let mut st = State::default();
        st.apply(&Op::Key {
            w: 1,
            pane: None,
            pty: None,
            h: Some(h("term_a")),
            wt: None,
            human: false,
            at: Millis(0),
        });
        let key = &st.keys[&1];
        let lb = |f: &dyn Fn(&mut crate::journal::Key), p: &Published| {
            let mut k = key.clone();
            f(&mut k);
            line_bell(&k, &p.snap, &p.terms, at)
        };
        let to = Mailbox::term("term_a");
        let sent = |t: i64, out: Out, n: u8| {
            let to = to.clone();
            move |k: &mut crate::journal::Key| {
                (k.bell.sent_at, k.bell.out, k.bell.sends, k.bell.to) =
                    (Some(Millis(t)), Some(out), n, to.clone());
            }
        };
        assert_eq!(lb(&|_| {}, &p), Some(LineBell::Owed), "owed");
        assert_eq!(
            lb(&sent(3, Out::Accepted, 1), &p),
            Some(LineBell::Owed),
            "send before line"
        );
        assert_eq!(
            lb(&sent(6, Out::Accepted, 1), &p),
            Some(LineBell::Rung(at)),
            "rung"
        );
        assert_eq!(
            lb(&sent(6, Out::Held, 1), &p),
            Some(LineBell::Rung(at)),
            "held"
        );
        assert_eq!(lb(&sent(6, Out::Accepted, 2), &p), None, "both sends used");
        assert_eq!(lb(&sent(6, Out::NotFound, 1), &p), None, "not found");
        assert_eq!(
            lb(&|k| k.bell.failing = Some(Millis(6)), &p),
            None,
            "failing"
        );
        assert_eq!(lb(&|_| {}, &publish(&fake(&[]))), None, "no mailbox");
    }
}
