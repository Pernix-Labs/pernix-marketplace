//! Agent claim verification (R4.3-R4.6): rules a/b over the terminals section, foreman roots.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pernix_model::text::parse_agent_name;
use pernix_model::wire::VerifyReason;
use pernix_model::{AgentActor, AgentName, Channel, Handle, ModelName, Via};
use pernix_orca::{OrcaState, Path, Run, Sections, Terminal, Worker};
use pernix_rules::Fnv;

use crate::orca::Published;
use crate::watch::SETTLED;

/// `X-Pernix-Terminal: <handle> <paneKey> <worktreeId>` (+ `X-Pernix-Agent: <agent> <model>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub handle: Handle,
    pub pane: Box<str>,
    pub worktree: Box<str>,
    pub agent: Option<AgentName>,
    pub model: Option<ModelName>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotVerified {
    pub reason: VerifyReason,
    pub data_age_ms: Option<u64>,
}

/// A key held by one row or by several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Row(u32),
    Dup,
}

/// Built once per terminals-section `Arc` change.
#[derive(Debug, Default)]
pub struct TermIndex {
    rows: Option<Arc<[Terminal]>>,
    by_handle: HashMap<Box<str>, u32>,
    by_pane: HashMap<Box<str>, Hit>,
    by_recorded: HashMap<Box<str>, Hit>,
    /// Sorted `fnv64` of run `coordinator_handle`s minus worker terminal handles.
    roots: Box<[u64]>,
}

/// Orca's tab id for a pane whose tab is not open (`pty:<ptyId>`).
const PLACEHOLDER_TAB: &str = "pty:";
const UNKNOWN: &str = "unknown";

fn fnv64(s: &str) -> u64 {
    Fnv::new().bytes(s.as_bytes()).finish()
}

fn hit(map: &mut HashMap<Box<str>, Hit>, key: &str, row: u32) {
    map.entry(key.into())
        .and_modify(|h| *h = Hit::Dup)
        .or_insert(Hit::Row(row));
}

impl TermIndex {
    pub fn build(rows: &Arc<[Terminal]>, runs: &[Run], workers: &[Worker]) -> TermIndex {
        let mut t = TermIndex {
            rows: Some(Arc::clone(rows)),
            roots: roots(runs, workers),
            ..TermIndex::default()
        };
        for (i, r) in (0u32..).zip(rows.iter()) {
            t.by_handle.entry(r.handle.clone()).or_insert(i);
            hit(&mut t.by_pane, &r.pane_key, i);
            if let Some(k) = &r.recorded_pane_key {
                hit(&mut t.by_recorded, k, i);
            }
        }
        t
    }

    pub fn row(&self, handle: &str) -> Option<&Terminal> {
        let i = *self.by_handle.get(handle)?;
        self.rows.as_ref()?.get(usize::try_from(i).ok()?)
    }

    /// R4.6: claim bits ignored.
    pub fn is_foreman(&self, handle: &str) -> bool {
        self.roots.binary_search(&fnv64(handle)).is_ok()
    }
}

/// Sorted hashes of run coordinators that are not workers of an unsettled dispatch: a pane that
/// once ran a since-settled worker (Orca reuses panes and handles) keeps FM.
pub fn roots(runs: &[Run], workers: &[Worker]) -> Box<[u64]> {
    let dispatched: HashSet<&str> = workers
        .iter()
        .filter(|w| {
            ![
                &w.dispatch_status,
                &w.outcome,
                &w.terminal_state,
                &w.liveness,
            ]
            .iter()
            .any(|v| v.as_deref().is_some_and(|v| SETTLED.contains(&v)))
        })
        .filter_map(|w| w.terminal_handle.as_deref())
        .collect();
    let mut v: Vec<u64> = runs
        .iter()
        .filter_map(|r| r.coordinator_handle.as_deref())
        .filter(|h| !dispatched.contains(h))
        .map(fnv64)
        .collect();
    v.sort_unstable();
    v.dedup();
    v.into()
}

/// Rules a/b, worktree match, agent and model resolution (R4.5).
/// `now`: monotonic ms, for the terminals data age.
pub fn verify_claim(
    claim: &Claim,
    published: &Published,
    now: u64,
) -> Result<AgentActor, NotVerified> {
    let ages = published.ages(now);
    let terms = ages.iter().find(|(s, _, _)| *s == Sections::TERMINALS);
    let data_age_ms = terms.and_then(|t| t.2);
    let fail = |reason| {
        Err(NotVerified {
            reason,
            data_age_ms,
        })
    };
    let t = &published.terms;
    let Some(row) = t.row(claim.handle.as_str()) else {
        return fail(match (&published.state, terms) {
            (OrcaState::Unavailable { .. } | OrcaState::Unsupported { .. }, _) | (_, None) => {
                VerifyReason::OrcaUnavailable
            }
            (_, Some((_, _, None))) => VerifyReason::OrcaUnavailable,
            (_, Some((_, Path::Cli, _))) => VerifyReason::Stale,
            // A cut list may hold the row unread (orca-reader R4.5). Omitted other hosts cannot: a
            // caller is local, and Orca always reads `local` (foreman ruling 2026-12-04 P104 D1).
            _ if cut(&published.snap) => VerifyReason::AgentStateUnknown,
            _ => VerifyReason::NoRow,
        });
    };
    let me = t
        .by_handle
        .get(claim.handle.as_str())
        .copied()
        .map(Hit::Row);
    let pane = &*claim.pane;
    let a = *row.pane_key == *pane;
    let b = row.recorded_pane_key.as_deref() == Some(pane);
    let rule_a = a && t.by_pane.get(pane).copied() == me;
    let rule_b = b && t.by_recorded.get(pane).copied() == me;
    if !(rule_a || rule_b) {
        return fail(if a || b {
            VerifyReason::AmbiguousKey
        } else {
            VerifyReason::PaneMismatch
        });
    }
    if row.tab_id.starts_with(PLACEHOLDER_TAB) {
        return fail(VerifyReason::TabNotOpen);
    }
    if row.worktree_id != claim.worktree {
        return fail(VerifyReason::WorktreeMismatch);
    }
    // R4.5: row identity first, then the claim; `unknown` when neither parses.
    let agent = row
        .agent_identity
        .as_deref()
        .and_then(|a| parse_agent_name(a).ok())
        .or(claim.agent)
        .or_else(|| AgentName::new(UNKNOWN))
        .expect("`unknown` fits AgentName");
    Ok(AgentActor {
        handle: claim.handle,
        agent,
        // E2: Orca rows carry no model; an unclaimed model is left out, never `unknown`.
        model: claim.model,
        foreman: t.is_foreman(&row.handle),
    })
}

/// `ApproveDoc.via` against the caller's channel (design "`Via` consistency"); `false` -> `bad-request`.
pub fn via_ok(via: Via, channel: Channel) -> bool {
    matches!(
        (via, channel),
        (Via::Ui, Channel::Ui)
            | (Via::Cli, Channel::CliHuman)
            | (Via::Verbal | Via::AutoApprove, Channel::CliTerminal)
    )
}

/// DA7: a read stamped at or after `t_req - AGENT_FRESH_MS` is fresh for a request at `t_req`.
pub const AGENT_FRESH_MS: u64 = 2_000;

/// Orca facts for one pane handle at request time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// Fresh rows, terminal row found, worktree covered, no S1 row.
    Plain,
    /// S1: an agent row whose `paneKey` equals the row's `pane_key` or `recorded_pane_key`, any `state`.
    Agent,
    /// Handle not in `terminal.list` (R3.4).
    Unresolved,
    /// Not fresh at `t_req`, Orca not up, partial read without the pane's worktree (R3.2, R3.3),
    /// or a cut `terminal.list` without the handle.
    Unknown { data_age_ms: Option<u64> },
}

/// `terminal.list` was cut short (truncated, or `totalCount` above the rows shown).
pub fn cut(snap: &pernix_orca::Snapshot) -> bool {
    snap.terminals.partial.is_some_and(|p| p.cut())
}

fn age(p: &Published, s: Sections, now: u64) -> Option<u64> {
    p.ages(now).into_iter().find(|a| a.0 == s).and_then(|a| a.2)
}

/// Agents and terminals sections both read at or after `t_req - AGENT_FRESH_MS`, Orca `up` (DA5).
pub fn rows_fresh(p: &Published, t_req: u64) -> bool {
    crate::orca::up(&p.state)
        && [Sections::AGENTS, Sections::TERMINALS]
            .into_iter()
            .all(|s| age(p, s, t_req).is_some_and(|a| a <= AGENT_FRESH_MS))
}

pub fn pane_state(p: &Published, handle: &str, t_req: u64, now: u64) -> Pane {
    let unknown = Pane::Unknown {
        data_age_ms: age(p, Sections::AGENTS, now),
    };
    if !rows_fresh(p, t_req) {
        return unknown;
    }
    let Some(row) = p.terms.row(handle) else {
        // A cut `terminal.list` may hold the handle unread (orca-reader R4.5, P104 D1).
        return if cut(&p.snap) {
            unknown
        } else {
            Pane::Unresolved
        };
    };
    let wt = &p.snap.worktrees;
    if wt.partial.is_some() && !wt.rows.iter().any(|w| w.id == row.worktree_id) {
        return unknown;
    }
    let s1 =
        p.snap.agents.rows.iter().any(|a| {
            a.pane_key == row.pane_key || row.recorded_pane_key.as_ref() == Some(&a.pane_key)
        });
    if s1 { Pane::Agent } else { Pane::Plain }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::text::parse_handle;
    use pernix_orca::Snapshot;
    use std::sync::atomic::{AtomicU64, Ordering};

    const NOW: u64 = 10_000;

    fn term(handle: &str, pane: &str, recorded: Option<&str>, wt: &str) -> Terminal {
        let (tab, leaf) = pane.rsplit_once(':').unwrap_or((pane, ""));
        Terminal {
            handle: handle.into(),
            tab_id: tab.into(),
            leaf_id: leaf.into(),
            pane_key: pane.into(),
            pty_id: None,
            recorded_pane_key: recorded.map(Into::into),
            worktree_id: wt.into(),
            agent_identity: None,
            connected: true,
            writable: true,
            orphaned: false,
            last_output_at: None,
        }
    }

    fn run(coord: &str) -> Run {
        Run {
            id: "run_1".into(),
            coordinator_handle: Some(coord.into()),
        }
    }

    fn worker(handle: &str) -> Worker {
        Worker {
            dispatch_id: "ctx_1".into(),
            task_id: None,
            run_id: None,
            terminal_handle: Some(handle.into()),
            terminal_state: None,
            dispatch_status: None,
            worktree_id: None,
            liveness: None,
            liveness_source: None,
            observed_at: None,
            outcome: None,
            requires_action: None,
        }
    }

    fn connected() -> OrcaState {
        OrcaState::Connected {
            app_version: "1".into(),
            runtime_id: "rt".into(),
            protocol: None,
            unread_hosts: 0,
            last_read: 0,
        }
    }

    fn published(rows: Vec<Terminal>, runs: &[Run], workers: &[Worker], path: Path) -> Published {
        let rows: Arc<[Terminal]> = rows.into();
        let mut snap = Snapshot::empty();
        snap.terminals.rows = Arc::clone(&rows);
        let mut paths = [(Sections::STATUS, Path::Socket); 9];
        paths[1] = (Sections::TERMINALS, path);
        paths[4] = (Sections::AGENTS, Path::Socket);
        // Terminals last read 1.5 s before `NOW`.
        let fresh = std::array::from_fn(|i| AtomicU64::new(if i == 1 { NOW - 1_500 } else { 0 }));
        Published {
            snap: Arc::new(snap),
            state: connected(),
            paths,
            fresh: Arc::new(fresh),
            terms: Arc::new(TermIndex::build(&rows, runs, workers)),
            at: 0,
            endpoint: None,
        }
    }

    fn claim(handle: &str, pane: &str, wt: &str) -> Claim {
        Claim {
            handle: parse_handle(handle).unwrap(),
            pane: pane.into(),
            worktree: wt.into(),
            agent: None,
            model: None,
        }
    }

    fn reason(r: Result<AgentActor, NotVerified>) -> VerifyReason {
        r.unwrap_err().reason
    }

    const H1: &str = "term_a1";
    const H2: &str = "term_b2";

    #[test]
    fn rule_a_unique_pane_key() {
        let p = published(vec![term(H1, "t1:l1", None, "w1")], &[], &[], Path::Socket);
        let a = verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW).unwrap();
        assert_eq!(a.handle.as_str(), H1);
        assert_eq!(a.agent.as_str(), "unknown");
        // E2: no claimed model and none in Orca's rows: left out, never `unknown`.
        assert_eq!(a.model, None);
        assert!(!a.foreman);
    }

    #[test]
    fn rule_b_recorded_pane_key() {
        let p = published(
            vec![term(H1, "t9:l9", Some("t1:l1"), "w1")],
            &[],
            &[],
            Path::Socket,
        );
        assert!(verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW).is_ok());
    }

    #[test]
    fn ambiguous_key() {
        let p = published(
            vec![term(H1, "t1:l1", None, "w1"), term(H2, "t1:l1", None, "w1")],
            &[],
            &[],
            Path::Socket,
        );
        assert_eq!(
            reason(verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW)),
            VerifyReason::AmbiguousKey
        );
        // Rule b still passes when the recorded key is unique.
        let p = published(
            vec![
                term(H1, "t1:l1", Some("t1:l1"), "w1"),
                term(H2, "t1:l1", None, "w1"),
            ],
            &[],
            &[],
            Path::Socket,
        );
        assert!(verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW).is_ok());
    }

    #[test]
    fn pane_mismatch_and_no_row() {
        let p = published(vec![term(H1, "t1:l1", None, "w1")], &[], &[], Path::Socket);
        assert_eq!(
            reason(verify_claim(&claim(H1, "t2:l2", "w1"), &p, NOW)),
            VerifyReason::PaneMismatch
        );
        let r = verify_claim(&claim(H2, "t1:l1", "w1"), &p, NOW).unwrap_err();
        assert_eq!(r.reason, VerifyReason::NoRow);
        assert_eq!(r.data_age_ms, Some(1_500));
        // Age at the time of the check, not at publish.
        let r = verify_claim(&claim(H2, "t1:l1", "w1"), &p, NOW + 1_000).unwrap_err();
        assert_eq!(r.data_age_ms, Some(2_500));
    }

    fn part(truncated: bool, total: Option<u32>, omitted_hosts: u32) -> pernix_orca::Partial {
        pernix_orca::Partial {
            shown: 1,
            total,
            truncated,
            omitted_hosts,
        }
    }

    /// A handle missing from a cut `terminal.list` is unknown, not absent (orca-reader R4.5,
    /// P104 D1). Omitted other hosts alone keep `no-row`: a caller's terminal is local.
    #[test]
    fn cut_terminals_missing_row_is_unknown() {
        for (partial, want) in [
            (part(true, None, 0), VerifyReason::AgentStateUnknown),
            (part(false, Some(2), 0), VerifyReason::AgentStateUnknown),
            (part(false, None, 2), VerifyReason::NoRow),
        ] {
            let mut p = published(vec![term(H1, "t1:l1", None, "w1")], &[], &[], Path::Socket);
            Arc::make_mut(&mut p.snap).terminals.partial = Some(partial);
            let r = verify_claim(&claim(H2, "t2:l2", "w1"), &p, NOW).unwrap_err();
            assert_eq!(r.reason, want, "{partial:?}");
            assert_eq!(r.data_age_ms, Some(1_500));
            // A row that is listed still verifies.
            assert!(verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW).is_ok());
        }
    }

    #[test]
    fn placeholder_tab() {
        let p = published(
            vec![term(H1, "pty:7:l1", None, "w1")],
            &[],
            &[],
            Path::Socket,
        );
        assert_eq!(
            reason(verify_claim(&claim(H1, "pty:7:l1", "w1"), &p, NOW)),
            VerifyReason::TabNotOpen
        );
    }

    /// Orca's row of a live worker without a tab: handle, recorded pane key and worktree match
    /// and an open dispatch names the terminal. Any local process can read all four, so none
    /// proves the caller: still refused.
    #[test]
    fn placeholder_tab_refused_despite_recorded_key_and_dispatch() {
        let mut row = term(H1, "pty:7:pty:7", Some("t1:l1"), "w1");
        row.orphaned = true;
        let mut w = worker(H1);
        w.worktree_id = Some("w1".into());
        w.dispatch_status = Some("dispatched".into());
        let p = published(vec![row], &[], &[w], Path::Socket);
        assert_eq!(
            reason(verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW)),
            VerifyReason::TabNotOpen
        );
    }

    #[test]
    fn worktree_mismatch() {
        let p = published(vec![term(H1, "t1:l1", None, "w1")], &[], &[], Path::Socket);
        assert_eq!(
            reason(verify_claim(&claim(H1, "t1:l1", "w2"), &p, NOW)),
            VerifyReason::WorktreeMismatch
        );
    }

    #[test]
    fn stale_cli_routed_section() {
        let p = published(vec![term(H1, "t1:l1", None, "w1")], &[], &[], Path::Cli);
        let r = verify_claim(&claim(H2, "t1:l1", "w1"), &p, NOW).unwrap_err();
        assert_eq!(r.reason, VerifyReason::Stale);
        assert_eq!(r.data_age_ms, Some(1_500));
    }

    #[test]
    fn orca_unavailable() {
        let mut p = published(vec![], &[], &[], Path::Socket);
        p.state = OrcaState::Unavailable {
            reason: pernix_orca::Reason::Unreachable,
            since: 0,
            last_good_read: None,
        };
        assert_eq!(
            reason(verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW)),
            VerifyReason::OrcaUnavailable
        );
        let p = published(vec![], &[], &[], Path::Socket);
        p.fresh[1].store(crate::orca::NEVER, Ordering::Relaxed); // never read
        assert_eq!(
            reason(verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW)),
            VerifyReason::OrcaUnavailable
        );
    }

    #[test]
    fn agent_from_row_then_claim() {
        let mut row = term(H1, "t1:l1", None, "w1");
        row.agent_identity = Some("claude".into());
        let p = published(vec![row], &[], &[], Path::Socket);
        let mut c = claim(H1, "t1:l1", "w1");
        c.agent = AgentName::new("codex");
        c.model = ModelName::new("opus-5");
        let a = verify_claim(&c, &p, NOW).unwrap();
        assert_eq!(
            (a.agent.as_str(), a.model.map(|m| m.to_string())),
            ("claude", Some("opus-5".into()))
        );
        let p = published(vec![term(H1, "t1:l1", None, "w1")], &[], &[], Path::Socket);
        assert_eq!(verify_claim(&c, &p, NOW).unwrap().agent.as_str(), "codex");
    }

    #[test]
    fn foreman_roots() {
        let rows = vec![term(H1, "t1:l1", None, "w1"), term(H2, "t2:l2", None, "w1")];
        // H1 coordinates a run; H2 coordinates one but is itself a dispatched worker.
        let p = published(rows, &[run(H1), run(H2)], &[worker(H2)], Path::Socket);
        assert!(
            verify_claim(&claim(H1, "t1:l1", "w1"), &p, NOW)
                .unwrap()
                .foreman
        );
        assert!(
            !verify_claim(&claim(H2, "t2:l2", "w1"), &p, NOW)
                .unwrap()
                .foreman
        );
        assert!(p.terms.is_foreman(H1));
        assert!(!p.terms.is_foreman(H2));
        assert_eq!(roots(&[run(H1), run(H1)], &[]).len(), 1);
    }

    /// A settled dispatch once run in the foreman's pane (pane reuse) keeps FM; an active one excludes it.
    #[test]
    fn foreman_roots_skip_settled_workers() {
        for (field, settled) in [("outcome", true), ("terminal_state", false)] {
            let mut w = worker(H1);
            let v = Some(if settled { "failed" } else { "active" }.into());
            match field {
                "outcome" => w.outcome = v,
                _ => w.terminal_state = v,
            }
            assert_eq!(
                roots(&[run(H1)], &[w]).len(),
                usize::from(settled),
                "{field}"
            );
        }
        let mut done = worker(H1);
        done.dispatch_status = Some("succeeded".into());
        assert_eq!(roots(&[run(H1)], &[done, worker(H1)]).len(), 0);
    }

    fn agent(pane: &str, state: &str) -> pernix_orca::Agent {
        pernix_orca::Agent {
            worktree_id: "w1".into(),
            pane_key: pane.into(),
            parent_pane_key: None,
            state: state.into(),
            agent_type: None,
            blocked: None,
            blocked_source: None,
        }
    }

    /// Terminal `H1` (pane `t1:l1`, recorded `t0:l0`, worktree `w1`), agent rows, both sections stamped `at`.
    fn pane_pub(agents: Vec<pernix_orca::Agent>, at: u64) -> Published {
        let mut p = published(
            vec![term(H1, "t1:l1", Some("t0:l0"), "w1")],
            &[],
            &[],
            Path::Socket,
        );
        Arc::make_mut(&mut p.snap).agents.rows = agents.into();
        p.fresh[1].store(at, Ordering::Relaxed);
        p.fresh[4].store(at, Ordering::Relaxed);
        p
    }

    const T_REQ: u64 = NOW - 500;

    #[test]
    fn rows_fresh_boundary() {
        let p = pane_pub(vec![], T_REQ - AGENT_FRESH_MS);
        assert!(rows_fresh(&p, T_REQ));
        assert_eq!(pane_state(&p, H1, T_REQ, NOW), Pane::Plain);
        let p = pane_pub(vec![], T_REQ - AGENT_FRESH_MS - 1);
        assert!(!rows_fresh(&p, T_REQ));
        assert_eq!(
            pane_state(&p, H1, T_REQ, NOW),
            Pane::Unknown {
                data_age_ms: Some(AGENT_FRESH_MS + 501)
            }
        );
    }

    #[test]
    fn terminals_stale_is_unknown() {
        let p = pane_pub(vec![], T_REQ);
        p.fresh[1].store(T_REQ - AGENT_FRESH_MS - 1, Ordering::Relaxed);
        assert!(!rows_fresh(&p, T_REQ));
        assert_eq!(
            pane_state(&p, H1, T_REQ, NOW),
            Pane::Unknown {
                data_age_ms: Some(500)
            }
        );
        p.fresh[1].store(crate::orca::NEVER, Ordering::Relaxed);
        assert!(!rows_fresh(&p, T_REQ));
    }

    #[test]
    fn s1_agent_rows() {
        let p = pane_pub(vec![agent("t9:l9", "working")], T_REQ);
        assert_eq!(pane_state(&p, H1, T_REQ, NOW), Pane::Plain);
        let p = pane_pub(vec![agent("t1:l1", "working")], T_REQ);
        assert_eq!(pane_state(&p, H1, T_REQ, NOW), Pane::Agent);
        let p = pane_pub(vec![agent("t0:l0", "working")], T_REQ);
        assert_eq!(pane_state(&p, H1, T_REQ, NOW), Pane::Agent);
        let p = pane_pub(vec![agent("t1:l1", "done")], T_REQ);
        assert_eq!(pane_state(&p, H1, T_REQ, NOW), Pane::Agent);
    }

    #[test]
    fn partial_worktrees() {
        let partial = Some(pernix_orca::Partial {
            shown: 1,
            total: Some(2),
            truncated: false,
            omitted_hosts: 0,
        });
        let wt = |id: &str| pernix_orca::Worktree {
            id: id.into(),
            repo_id: "r".into(),
            path: "/w".into(),
            branch: None,
            parent: None,
            main: None,
        };
        let mut p = pane_pub(vec![], T_REQ);
        let snap = Arc::make_mut(&mut p.snap);
        snap.worktrees.partial = partial;
        snap.worktrees.rows = vec![wt("w2")].into();
        assert_eq!(
            pane_state(&p, H1, T_REQ, NOW),
            Pane::Unknown {
                data_age_ms: Some(500)
            }
        );
        Arc::make_mut(&mut p.snap).worktrees.rows = vec![wt("w1")].into();
        assert_eq!(pane_state(&p, H1, T_REQ, NOW), Pane::Plain);
    }

    #[test]
    fn unavailable_and_missing_row() {
        let mut p = pane_pub(vec![], T_REQ);
        assert_eq!(pane_state(&p, H2, T_REQ, NOW), Pane::Unresolved);
        p.state = OrcaState::Unavailable {
            reason: pernix_orca::Reason::Unreachable,
            since: 0,
            last_good_read: None,
        };
        assert!(!rows_fresh(&p, T_REQ));
        assert_eq!(
            pane_state(&p, H1, T_REQ, NOW),
            Pane::Unknown {
                data_age_ms: Some(500)
            }
        );
    }

    #[test]
    fn cut_terminals_missing_pane_is_unknown() {
        let mut p = pane_pub(vec![], T_REQ);
        Arc::make_mut(&mut p.snap).terminals.partial = Some(part(true, Some(3), 0));
        assert_eq!(
            pane_state(&p, H2, T_REQ, NOW),
            Pane::Unknown {
                data_age_ms: Some(500)
            }
        );
        assert_eq!(pane_state(&p, H1, T_REQ, NOW), Pane::Plain);
        // Omitted other hosts only: R3.4 as before.
        Arc::make_mut(&mut p.snap).terminals.partial = Some(part(false, None, 2));
        assert_eq!(pane_state(&p, H2, T_REQ, NOW), Pane::Unresolved);
    }

    #[test]
    fn via_matches_channel() {
        assert!(via_ok(Via::Ui, Channel::Ui));
        assert!(via_ok(Via::Cli, Channel::CliHuman));
        assert!(via_ok(Via::Verbal, Channel::CliTerminal));
        assert!(via_ok(Via::AutoApprove, Channel::CliTerminal));
        assert!(!via_ok(Via::Ui, Channel::CliHuman));
        assert!(!via_ok(Via::Cli, Channel::CliTerminal));
        assert!(!via_ok(Via::Verbal, Channel::Ui));
        assert!(!via_ok(Via::Ui, Channel::System));
    }
}
