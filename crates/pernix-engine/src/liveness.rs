//! Liveness join (R6, design C5, D5): open agent assignments joined to Orca rows on an Orca
//! change. Engine memory only: nothing here writes an item, history line or commit (R6.6).

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bytes::Bytes;
use pernix_model::text::parse_idem_key;
use pernix_model::wire::{
    ActorView, EventDetail, EventId, EventIdent, EventKind, EventView, LivenessState, LivenessView,
};
use pernix_model::{
    AgentName, Channel, DispatchHealth, DispatchId, EndReason, Flag, FlagKind, FlagReason, Handle,
    ItemId, Liveness, Millis, ModelName, Observations,
};
use pernix_orca::{OrcaState, Path, Sections, Terminal, Worker};
use pernix_rules::HEARTBEAT_GRACE;

use crate::events::{ActorKey, Audience, Meta};
use crate::orca::{NEVER, Published};

/// `working` while the last output or worker observation is at most this old (D5).
pub const WORKING_MS: i64 = 60_000;

/// One open agent assignment (`Core` index, kept on load and write).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub item: ItemId,
    pub dispatch: DispatchId,
    /// Record actor handle.
    pub handle: Handle,
    /// Record actor agent and model: authoritative for the assignee (C7, Q10).
    pub agent: AgentName,
    pub model: Option<ModelName>,
    pub started: Millis,
}

/// Last joined Orca facts per open dispatch.
#[derive(Debug, Default)]
pub struct LiveTracker {
    rows: HashMap<DispatchId, Track>,
    /// `Published::fresh` and the terminals slot of the last join: shared with the Orca
    /// thread, so the observation age stays current while nothing is joined (R6.3).
    fresh: Option<(Arc<[AtomicU64; 9]>, usize)>,
    /// Wall clock of the last join: a grace crossing since then is a flag change.
    at: i64,
    /// Dispatches recorded with Orca state `outcome_unknown`: no-heartbeat from the record
    /// time, no grace (D3a). Memory only; a restart falls back to the grace.
    unknown: HashSet<DispatchId>,
    /// Dispatches Orca reported outcome `succeeded`, kept after the record ends and the worker
    /// row goes (R2-7, model-rules R12.5). shortcut: memory only and never pruned (one id per
    /// succeeded dispatch per daemon run); prune by closed record if daemons run for months.
    succeeded: HashSet<DispatchId>,
}

#[derive(Clone, Debug)]
struct Track {
    /// Remembered on first resolve: the terminal survives an Orca restart's new handle (R6.4).
    pane: Option<Box<str>>,
    pty: Option<Box<str>>,
    /// `Working` = alive; `working` vs `idle` is decided at read time (R6.7).
    state: LivenessState,
    since: Millis,
    /// Orca agent row `state == "working"`.
    busy: bool,
    heartbeat: Option<Millis>,
    dispatch: Option<(DispatchHealth, Millis)>,
    /// `DEAD` bits whose watch line was sent (Q7 a2: once per dispatch and reason).
    raised: u8,
}

/// Dead-worker reasons with their `raised` bit; the bit is also the line's event group.
const DEAD: [(FlagReason, u8); 3] = [
    (FlagReason::TerminalGone, 1),
    (FlagReason::DispatchFailed, 2),
    (FlagReason::DispatchLost, 4),
];

/// Facts the flag rules read: liveness kind, dispatch, heartbeat after the record start, grace over.
type FlagKey = (Option<Liveness>, Option<DispatchHealth>, bool, bool);

impl Track {
    fn obs(&self) -> Observations {
        Observations {
            liveness: match self.state {
                LivenessState::Blocked => Some((Liveness::BlockedOnInput, self.since)),
                LivenessState::Gone => Some((Liveness::TerminalGone, self.since)),
                LivenessState::Working | LivenessState::Idle => {
                    Some((Liveness::Working, self.since))
                }
                LivenessState::Unknown => None,
            },
            dispatch: self.dispatch,
            last_heartbeat: self.heartbeat,
            seal: None,
            ci_auth: None,
            ci_stalled: None,
            expert_waiting: None,
            agent_waiting: None,
        }
    }

    fn key(&self, started: Millis, now: Millis) -> FlagKey {
        let o = self.obs();
        (
            o.liveness.map(|l| l.0),
            o.dispatch.map(|d| d.0),
            o.last_heartbeat.is_some_and(|h| h >= started),
            now >= grace_end(started),
        )
    }
}

fn grace_end(started: Millis) -> Millis {
    Millis(started.0.saturating_add(HEARTBEAT_GRACE))
}

/// Liveness joins only on a publish whose terminals, workers, agents or runs rows changed
/// (R6.8); runs place a run worker's wait (wait-permission D5).
pub fn joins(prev: &Published, next: &Published) -> bool {
    let (a, b) = (&prev.snap, &next.snap);
    !Arc::ptr_eq(&a.terminals.rows, &b.terminals.rows)
        || !Arc::ptr_eq(&a.workers.rows, &b.workers.rows)
        || !Arc::ptr_eq(&a.agents.rows, &b.agents.rows)
        || !Arc::ptr_eq(&a.runs.rows, &b.runs.rows)
}

/// D5 dispatch strings; unknown strings are no observation.
pub fn dispatch_health(w: &Worker) -> Option<DispatchHealth> {
    match (w.dispatch_status.as_deref(), w.outcome.as_deref()) {
        (Some("failed"), _) | (_, Some("failed")) => Some(DispatchHealth::Failed),
        (Some("abandoned" | "lost"), _) => Some(DispatchHealth::Lost),
        _ => None,
    }
}

/// Worker terminal, else remembered pane key, pty id, else the record handle's row or its live
/// agent's current one (R6.1).
fn resolve<'p>(
    p: &'p Published,
    w: Option<&Worker>,
    t: Option<&Track>,
    handle: &str,
) -> Option<&'p Terminal> {
    let rows = &p.snap.terminals.rows;
    let pane = t.and_then(|t| t.pane.as_deref());
    let pty = t.and_then(|t| t.pty.as_deref());
    w.and_then(|w| w.terminal_handle.as_deref())
        .and_then(|h| p.terms.row(h))
        .or_else(|| pane.and_then(|k| rows.iter().find(|r| *r.pane_key == *k)))
        .or_else(|| pty.and_then(|k| rows.iter().find(|r| r.pty_id.as_deref() == Some(k))))
        .or_else(|| p.terms.at(handle))
}

impl LiveTracker {
    /// Joins `open` to `p` (one pass over `open`, R6.9); returns items whose flag facts changed.
    /// Orca down or unsupported: nothing changes (R6.3).
    pub fn update(&mut self, p: &Published, open: &[Open], now: Millis) -> Vec<ItemId> {
        let mut changed = Vec::new();
        if matches!(
            p.state,
            OrcaState::Unavailable { .. } | OrcaState::Unsupported { .. }
        ) {
            return changed;
        }
        let ages = p.ages(p.at);
        let ix = ages.iter().position(|a| a.0 == Sections::TERMINALS);
        // `gone` needs a complete socket read of the terminals list (D5). Other hosts left out
        // alone do not cut it: the caller's terminals are local (orca-reader R4.5 ruling O2).
        let terms_fresh = ix.is_some_and(|i| ages[i].1 == Path::Socket && ages[i].2.is_some())
            && !p.snap.terminals.partial.is_some_and(|x| x.cut());
        let workers_cut = p.snap.workers.partial.is_some_and(|x| x.cut());
        if let Some(i) = ix {
            self.fresh = Some((Arc::clone(&p.fresh), i));
        }
        self.rows
            .retain(|d, _| open.iter().any(|o| o.dispatch == *d));
        self.unknown
            .retain(|d| open.iter().any(|o| o.dispatch == *d));
        let snap = &p.snap;
        // Every row, not only open records: an outcome seen after a `dropped` end counts (R2-7).
        for w in snap.workers.rows.iter() {
            if w.outcome.as_deref() == Some("succeeded")
                && let Ok(d) = pernix_model::text::parse_dispatch_id(&w.dispatch_id)
            {
                self.succeeded.insert(d);
            }
        }
        for o in open {
            let worker = snap
                .workers
                .rows
                .iter()
                .find(|w| *w.dispatch_id == *o.dispatch.as_str());
            let before = self
                .rows
                .get(&o.dispatch)
                .map(|t| t.key(o.started, Millis(self.at)));
            let term = resolve(p, worker, self.rows.get(&o.dispatch), o.handle.as_str());
            let agent =
                term.and_then(|r| snap.agents.rows.iter().find(|a| a.pane_key == r.pane_key));
            let t = self.rows.entry(o.dispatch).or_insert_with(|| Track {
                pane: None,
                pty: None,
                state: LivenessState::Unknown,
                since: now,
                busy: false,
                heartbeat: None,
                dispatch: None,
                raised: 0,
            });
            if let Some(r) = term {
                if t.pane.as_deref() != Some(&*r.pane_key) {
                    t.pane = Some(r.pane_key.clone());
                }
                if t.pty != r.pty_id {
                    t.pty.clone_from(&r.pty_id);
                }
            }
            let hb = term
                .and_then(|r| r.last_output_at)
                .max(worker.and_then(|w| w.observed_at))
                .map(Millis);
            t.heartbeat = t.heartbeat.max(hb);
            t.busy = agent.is_some_and(|a| &*a.state == "working");
            let state = if agent.is_some_and(|a| a.blocked == Some(true)) {
                Some(LivenessState::Blocked)
            } else if term.is_some() {
                Some(LivenessState::Working)
            } else if worker.is_some_and(|w| w.terminal_handle.is_none()) {
                // Chat worker: no terminal to watch (NG9).
                Some(LivenessState::Unknown)
            } else if terms_fresh
                && match worker {
                    Some(w) => w.terminal_state.as_deref() != Some("active"),
                    // A cut worker list may hold this worker's live row (F4).
                    None => !workers_cut,
                }
            {
                Some(LivenessState::Gone)
            } else {
                None
            };
            if let Some(s) = state
                && s != t.state
            {
                t.state = s;
                t.since = now;
            }
            let health = worker.and_then(dispatch_health);
            if t.dispatch.map(|d| d.0) != health {
                t.dispatch = health.map(|h| (h, now));
            }
            if before != Some(t.key(o.started, now)) {
                changed.push(o.item);
            }
        }
        self.at = now.0;
        changed
    }

    /// Dead-worker reasons of the `changed` items' open records not yet announced, marked
    /// announced: one watch line per (dispatch, reason) for the record's life (Q7 a2, R-2).
    pub fn attention_events(
        &mut self,
        open: &[Open],
        changed: &[ItemId],
    ) -> Vec<(ItemId, FlagReason, DispatchId)> {
        let mut out = Vec::new();
        for o in open.iter().filter(|o| changed.contains(&o.item)) {
            let Some(t) = self.rows.get_mut(&o.dispatch) else {
                continue;
            };
            let f = t.obs();
            let now = [
                f.liveness.is_some_and(|l| l.0 == Liveness::TerminalGone),
                f.dispatch.is_some_and(|d| d.0 == DispatchHealth::Failed),
                f.dispatch.is_some_and(|d| d.0 == DispatchHealth::Lost),
            ];
            for ((reason, bit), on) in DEAD.into_iter().zip(now) {
                if on && t.raised & bit == 0 {
                    t.raised |= bit;
                    out.push((o.item, reason, o.dispatch));
                }
            }
        }
        out
    }

    /// The terminal row the join resolves for `o` (wait-permission D5 1).
    pub fn term<'p>(&self, p: &'p Published, o: &Open) -> Option<&'p Terminal> {
        let w = p
            .snap
            .workers
            .rows
            .iter()
            .find(|w| *w.dispatch_id == *o.dispatch.as_str());
        resolve(p, w, self.rows.get(&o.dispatch), o.handle.as_str())
    }

    /// Marks `d` as started with an unknown outcome (D3a): no-heartbeat skips the grace.
    pub fn mark_unknown(&mut self, d: DispatchId) {
        self.unknown.insert(d);
    }

    /// Flag facts of `d` (`seal` left to the caller).
    /// Orca reported `d`'s outcome `succeeded`, now or before its row went (R2-7).
    pub fn succeeded(&self, d: &DispatchId) -> bool {
        self.succeeded.contains(d)
    }

    pub fn obs(&self, d: &DispatchId) -> Observations {
        self.rows.get(d).map(Track::obs).unwrap_or_default()
    }

    /// The no-heartbeat flag of `o` at read time, so the grace crossing shows without an Orca
    /// change (same rule as pernix-rules flags; R6.5).
    pub fn no_heartbeat(&self, o: &Open, now: Millis) -> Option<Flag> {
        let due = if self.unknown.contains(&o.dispatch) {
            o.started
        } else {
            grace_end(o.started)
        };
        let hb = self.rows.get(&o.dispatch).and_then(|t| t.heartbeat);
        (now >= due && hb.is_none_or(|h| h < o.started)).then_some(Flag {
            kind: FlagKind::Attention,
            reason: FlagReason::NoHeartbeat,
            raised_at: due,
        })
    }

    /// Wire liveness of an open record; `working` vs `idle` at `now` (R6.7). `mono`: the Orca
    /// clock, for the observation age.
    pub fn view(&self, d: &DispatchId, started: Millis, now: Millis, mono: u64) -> LivenessView {
        let observed_age_ms = self.fresh.as_ref().and_then(|(f, i)| {
            let t = f[*i].load(Ordering::Relaxed);
            (t != NEVER).then(|| mono.saturating_sub(t))
        });
        let Some(t) = self.rows.get(d) else {
            return LivenessView {
                state: LivenessState::Unknown,
                since: started,
                heartbeat: None,
                observed_age_ms,
            };
        };
        let quiet = t.heartbeat.map(|h| Millis(h.0.saturating_add(WORKING_MS)));
        let idle = t.state == LivenessState::Working && !t.busy && quiet.is_none_or(|q| now > q);
        LivenessView {
            state: if idle { LivenessState::Idle } else { t.state },
            since: if idle {
                quiet.map_or(t.since, |q| q.max(t.since))
            } else {
                t.since
            },
            heartbeat: t.heartbeat,
            observed_age_ms,
        }
    }
}

/// Open records whose terminal is gone, with the end reason: `done` when Orca's worker row
/// says the dispatch succeeded, now or before its row went, else `dropped` (assignee-start
/// R6.6 as amended, E9, R2-7).
pub fn gone_ends(live: &LiveTracker, open: &[Open]) -> Vec<(ItemId, DispatchId, EndReason)> {
    open.iter()
        .filter(|o| {
            live.obs(&o.dispatch)
                .liveness
                .is_some_and(|l| l.0 == Liveness::TerminalGone)
        })
        .map(|o| {
            let r = if live.succeeded(&o.dispatch) {
                EndReason::Done
            } else {
                EndReason::Dropped
            };
            (o.item, o.dispatch, r)
        })
        .collect()
}

/// `end-` + 16 hex of `fnv64(item ‖ dispatch)`: a repeat of the same end replays.
pub fn end_key(item: ItemId, d: &DispatchId) -> pernix_model::IdemKey {
    let mut h = pernix_rules::Fnv::new();
    h.bytes(&item.raw()).bytes(d.as_str().as_bytes());
    // 20 chars of `[a-z0-9-]` always fit the idem key shape.
    parse_idem_key(&format!("end-{:016x}", h.finish())).unwrap_or_else(|_| unreachable!())
}

/// The `attention` watch frame of `(item, reason, dispatch)` and its match `Meta`: identity
/// (item, dispatch id as key, reason bit as group), system actor, pos 0 (not in the event log).
pub fn attention_frame(
    boot: u64,
    item: ItemId,
    reason: FlagReason,
    dispatch: &DispatchId,
    at: Millis,
) -> Option<(Meta, Bytes)> {
    let group = DEAD.iter().find(|d| d.0 == reason)?.1.into();
    let key = parse_idem_key(dispatch.as_str()).ok()?;
    let summary = match reason {
        FlagReason::TerminalGone => "worker terminal gone",
        FlagReason::DispatchFailed => "worker dispatch failed",
        _ => "worker dispatch lost",
    };
    let v = EventView {
        id: EventId {
            item,
            key: dispatch.as_str(),
            group,
        },
        pos: 0,
        boot,
        at,
        actor: ActorView::System,
        channel: Channel::System,
        kind: EventKind::Attention,
        summary: summary.into(),
        detail: EventDetail::Attention {
            reason,
            dispatch: *dispatch,
        },
        thread: None,
    };
    let mut b = Vec::with_capacity(320);
    // Writes into a `Vec` cannot fail; serializing borrowed wire views cannot fail.
    let _ = write!(b, "id: {boot:016x}-0\nevent: ev\ndata: ");
    let _ = serde_json::to_writer(&mut b, &v);
    b.extend_from_slice(b"\n\n");
    let meta = Meta {
        id: EventIdent { item, key, group },
        actor: ActorKey::System,
        thread: None,
        audience: Audience::All,
        at,
    };
    Some((meta, Bytes::from(b)))
}
