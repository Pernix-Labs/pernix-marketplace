//! Agent claim verification (R4.3-R4.6): rules a/b over the terminals section, foreman roots.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pernix_model::text::parse_agent_name;
use pernix_model::wire::VerifyReason;
use pernix_model::{AgentActor, AgentName, Channel, Handle, ModelName, Via};
use pernix_orca::{OrcaState, Path, Run, Sections, Terminal, Worker};
use pernix_rules::Fnv;

use crate::orca::Published;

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

/// Sorted hashes of run coordinators that are not dispatched workers.
pub fn roots(runs: &[Run], workers: &[Worker]) -> Box<[u64]> {
    let dispatched: HashSet<&str> = workers
        .iter()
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
        model: claim
            .model
            .or_else(|| ModelName::new(UNKNOWN))
            .expect("`unknown` fits ModelName"),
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
            last_read: 0,
        }
    }

    fn published(rows: Vec<Terminal>, runs: &[Run], workers: &[Worker], path: Path) -> Published {
        let rows: Arc<[Terminal]> = rows.into();
        let mut snap = Snapshot::empty();
        snap.terminals.rows = Arc::clone(&rows);
        let mut paths = [(Sections::STATUS, Path::Socket); 9];
        paths[1] = (Sections::TERMINALS, path);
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
        assert_eq!(a.model.as_str(), "unknown");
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
        assert_eq!((a.agent.as_str(), a.model.as_str()), ("claude", "opus-5"));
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
