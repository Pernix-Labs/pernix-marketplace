//! Agents of an item that wait for the person (wait-permission D3, D5-D8, D16), from Orca reads
//! only. Engine memory only: nothing here writes an item, history line or commit (R1.6).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use pernix_model::text::{parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key};
use pernix_model::wire::{AgentWait, WaitKind, WaitRole};
use pernix_model::{AgentRole, DispatchId, IdemKey, ItemId, Millis};
use pernix_orca::{Agent, Terminal, Worker};
use pernix_rules::Fnv;

use crate::consult::{Consults, OpenTurn};
use crate::liveness::{LiveTracker, Open};
use crate::orca::Published;
use crate::pause::agent_row;

/// One waiting agent of an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wait {
    pub wait: AgentWait,
    /// The question's identity (D16): the same across a handle change, new for a new `since`.
    pub key: IdemKey,
}

/// `wt-` + 16 hex of `fnv(item, agent id, since)`; agent id = dispatch or consultation id (D16).
fn key(item: ItemId, id: &str, since: Millis) -> IdemKey {
    let mut h = Fnv::new();
    h.bytes(&item.raw())
        .count(id.len())
        .bytes(id.as_bytes())
        .bytes(&since.0.to_le_bytes());
    // 19 chars of `[a-z0-9-]` always fit the idem key shape.
    parse_idem_key(&format!("wt-{:016x}", h.finish())).unwrap_or_else(|_| unreachable!())
}

/// Kind (D4) of a wait from Orca's `agentWait` source and reason and whether the row is a
/// `permission` program. The one mapping of Orca's kind to ours (also for a failed start).
pub fn wait_kind(source: Option<&str>, reason: Option<&str>, permission: bool) -> WaitKind {
    match pernix_orca::wait_kind(source, reason, permission) {
        pernix_orca::WaitKind::Trust => WaitKind::Trust,
        pernix_orca::WaitKind::Permission => WaitKind::Permission,
        pernix_orca::WaitKind::SignIn => WaitKind::SignIn,
        pernix_orca::WaitKind::Other => WaitKind::Other,
    }
}

/// Kind (D4) and Orca's since (D3: `agentWait.since`, else `stateStartedAt` of a `permission`
/// row) of a waiting row.
fn kind_since(a: &Agent) -> (WaitKind, Option<Millis>) {
    let permission = a.program_kind.as_deref() == Some("permission");
    let kind = wait_kind(
        a.wait_source.as_deref(),
        a.wait_reason.as_deref(),
        permission,
    );
    let since = a
        .wait_since
        .or_else(|| a.state_started_at.filter(|_| permission))
        .map(Millis);
    (kind, since)
}

/// Role of a run worker from `<data>/role-starts/<terminal>` (D7): `<item id> <role>` of this
/// item with a known role, else `worker` (no file, an older CLI's empty file, unreadable, another
/// item).
pub fn role_file(data: &Path, item: ItemId, terminal: &str) -> WaitRole {
    // The handle shape keeps the path inside `role-starts`.
    if parse_handle(terminal).is_err() {
        return WaitRole::Worker;
    }
    let Ok(s) = std::fs::read_to_string(data.join("role-starts").join(terminal)) else {
        return WaitRole::Worker;
    };
    let mut w = s.split_whitespace();
    match (w.next(), w.next(), w.next()) {
        (Some(i), Some(r), None) if i == item.to_string() => {
            AgentRole::parse(r).map_or(WaitRole::Worker, Into::into)
        }
        _ => WaitRole::Worker,
    }
}

/// Waits of `item`, oldest first: its coordinator, its run workers, its experts (D5). Anything
/// else (D6) is not shown. `first_seen(agent id)`: since of a wait Orca gives no time for.
/// `role_of(dispatch, recorded terminal)`: called for a waiting run worker. The second value is
/// since when a run worker waits whose agent Orca does not name.
#[allow(clippy::too_many_arguments)]
pub fn waits_of(
    item: ItemId,
    open: Option<&Open>,
    live: &LiveTracker,
    workers: &[&Worker],
    consults: &[OpenTurn<'_>],
    p: &Published,
    first_seen: &mut impl FnMut(&str) -> Millis,
    role_of: &mut impl FnMut(&str, &str) -> WaitRole,
) -> (Vec<Wait>, Option<Millis>) {
    let mut out = Vec::new();
    let mut unnamed: Option<Millis> = None;
    // A waiting row on `t`: kind, since, handle.
    let mut waiting = |t: &Terminal, id: &str, fallback: Option<Millis>| {
        let a = agent_row(p, t).filter(|a| a.blocked == Some(true))?;
        let (kind, since) = kind_since(a);
        let since = since.or(fallback).unwrap_or_else(|| first_seen(id));
        Some((a, kind, since, parse_handle(&t.handle).ok()?))
    };
    if let Some(o) = open
        && let Some(t) = live.term(p, o)
        && let Some((_, kind, since, terminal)) = waiting(t, o.dispatch.as_str(), None)
    {
        out.push(Wait {
            wait: AgentWait {
                role: WaitRole::Coordinator,
                name: None,
                agent: o.agent,
                model: o.model,
                kind,
                since,
                terminal,
                dispatch: Some(o.dispatch),
            },
            key: key(item, o.dispatch.as_str(), since),
        });
    }
    for w in workers {
        let Some(h) = w.terminal_handle.as_deref() else {
            continue;
        };
        let Some(t) = p.terms.find(h, w.incarnation.as_deref()) else {
            continue;
        };
        let Some((a, kind, since, terminal)) = waiting(t, &w.dispatch_id, None) else {
            continue;
        };
        // shortcut: a row without a parseable agentType is left out of the list (coordinator
        // ruling), never guessed. It still raises the flag: list it once `AgentWait.agent` is optional.
        let Some(agent) = a
            .agent_type
            .as_deref()
            .and_then(|s| parse_agent_name(s).ok())
        else {
            unnamed = unnamed.into_iter().chain([since]).min();
            continue;
        };
        out.push(Wait {
            wait: AgentWait {
                role: role_of(&w.dispatch_id, h),
                name: None,
                agent,
                model: None,
                kind,
                since,
                terminal,
                dispatch: parse_dispatch_id(&w.dispatch_id).ok(),
            },
            key: key(item, &w.dispatch_id, since),
        });
    }
    for c in consults {
        // Waiting as the consult tracker sees it, so the list matches `expert_waiting`.
        let Some(first) = c.waiting_since else {
            continue;
        };
        let Some(t) = p.terms.find(c.terminal.as_str(), c.incarnation) else {
            continue;
        };
        let id = c.id.to_string();
        let Some((_, kind, since, terminal)) = waiting(t, &id, Some(first)) else {
            continue;
        };
        out.push(Wait {
            wait: AgentWait {
                role: WaitRole::Expert,
                name: Some(c.name.into()),
                agent: c.agent.agent,
                model: c.agent.model,
                kind,
                since,
                terminal,
                dispatch: None,
            },
            key: key(item, &id, since),
        });
    }
    out.sort_by_key(|w| w.wait.since);
    (out, unnamed)
}

/// Waits per item, refreshed on each liveness join (D8). Memory only.
#[derive(Debug, Default)]
pub struct Waits {
    by_item: HashMap<ItemId, Vec<Wait>>,
    /// Since when a run worker waits whose agent Orca does not name: flag only, not in the list.
    unnamed: HashMap<ItemId, Millis>,
    /// First-seen time per waiting agent id (D3, last case).
    first: HashMap<Box<str>, Millis>,
    /// Role per waiting run-worker dispatch, read once when it starts to wait (D7).
    roles: HashMap<Box<str>, WaitRole>,
    /// The open dispatch each item's non-expert waits were computed for.
    computed_for: HashMap<ItemId, DispatchId>,
}

impl Waits {
    /// `id`'s waits, oldest first.
    pub fn of(&self, id: ItemId) -> &[Wait] {
        self.by_item.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Items with at least one wait.
    pub fn items(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.by_item.keys().copied()
    }

    /// Since of `id`'s oldest non-expert wait (D9); experts keep `expert_waiting` (R5.4).
    pub fn agent_waiting(&self, id: ItemId) -> Option<Millis> {
        self.of(id)
            .iter()
            .filter(|w| w.wait.role != WaitRole::Expert)
            .map(|w| w.wait.since)
            .chain(self.unnamed.get(&id).copied())
            .min()
    }

    /// Drops `id`'s waits whose agent ended since the last join (R3.2): an expert wait whose
    /// turn is no longer open, any other wait when the item's open dispatch (`open`) is not the
    /// one it was computed for (none, or a restart's new record). Returns whether a wait was
    /// dropped.
    pub fn prune(&mut self, id: ItemId, open: Option<DispatchId>, consults: &Consults) -> bool {
        let same = open.is_some() && open == self.computed_for.get(&id).copied();
        let unnamed = !same && self.unnamed.remove(&id).is_some();
        let Some(v) = self.by_item.get_mut(&id) else {
            return unnamed;
        };
        let n = v.len();
        v.retain(|w| match w.wait.role {
            WaitRole::Expert => consults
                .open_turns()
                .any(|t| t.item == id && key(id, &t.id.to_string(), w.wait.since) == w.key),
            _ => same,
        });
        let dropped = unnamed || v.len() != n;
        if v.is_empty() {
            self.by_item.remove(&id);
        }
        dropped
    }

    /// Recomputes every item's waits from `p`; returns items whose list changed. Orca down or
    /// unsupported: nothing changes (R3.3). A cut worker list keeps the last state of run
    /// workers not in it.
    pub fn refresh(
        &mut self,
        p: &Published,
        open: &[Open],
        live: &LiveTracker,
        consults: &Consults,
        data: &Path,
        now: Millis,
    ) -> Vec<ItemId> {
        if !crate::orca::up(&p.state) {
            return Vec::new();
        }
        let cut = p.snap.workers.partial.is_some_and(|x| x.cut());
        let mut turns: HashMap<ItemId, Vec<OpenTurn<'_>>> = HashMap::new();
        for t in consults.open_turns() {
            turns.entry(t.item).or_default().push(t);
        }
        let mut items: Vec<ItemId> = open.iter().map(|o| o.item).collect();
        items.extend(turns.keys().copied());
        items.extend(self.by_item.keys().copied());
        items.sort_unstable();
        items.dedup();
        let (first, roles) = (&mut self.first, &mut self.roles);
        let mut used: HashSet<Box<str>> = HashSet::new();
        let mut next = HashMap::new();
        let mut unnamed = HashMap::new();
        for id in items {
            let o = open.iter().find(|o| o.item == id);
            let workers = o
                .map(|o| crate::pause::workers_of(p, o))
                .unwrap_or_default();
            let mut first_seen = |a: &str| {
                used.insert(a.into());
                *first.entry(a.into()).or_insert(now)
            };
            let mut role_of = |d: &str, t: &str| {
                *roles
                    .entry(d.into())
                    .or_insert_with(|| role_file(data, id, t))
            };
            let (mut v, since) = waits_of(
                id,
                o,
                live,
                &workers,
                turns.get(&id).map_or(&[], Vec::as_slice),
                p,
                &mut first_seen,
                &mut role_of,
            );
            if cut {
                let rows = &p.snap.workers.rows;
                let own = o.map(|o| o.dispatch);
                v.extend(
                    self.by_item
                        .get(&id)
                        .into_iter()
                        .flatten()
                        .filter(|w| {
                            // Experts have no dispatch; the open assignment's wait is `own`.
                            w.wait.dispatch.is_some_and(|d| {
                                Some(d) != own
                                    && !rows.iter().any(|r| *r.dispatch_id == *d.as_str())
                            })
                        })
                        .cloned(),
                );
                v.sort_by_key(|w| w.wait.since);
            }
            for w in &v {
                if let Some(d) = w.wait.dispatch {
                    used.insert(d.as_str().into());
                }
            }
            if !v.is_empty() {
                next.insert(id, v);
            }
            unnamed.extend(since.map(|s| (id, s)));
        }
        self.computed_for = open.iter().map(|o| (o.item, o.dispatch)).collect();
        first.retain(|k, _| used.contains(k));
        roles.retain(|k, _| used.contains(k));
        let mut changed: Vec<ItemId> = next
            .iter()
            .filter(|(id, v)| self.by_item.get(id) != Some(v))
            .map(|(id, _)| *id)
            .chain(
                self.by_item
                    .keys()
                    .filter(|id| !next.contains_key(id))
                    .copied(),
            )
            .chain(
                unnamed
                    .keys()
                    .chain(self.unnamed.keys())
                    .filter(|id| unnamed.get(id) != self.unnamed.get(id))
                    .copied(),
            )
            .collect();
        changed.sort_unstable();
        changed.dedup();
        self.by_item = next;
        self.unnamed = unnamed;
        changed
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use pernix_model::text::{parse_dispatch_id, parse_handle};
    use pernix_model::{AgentName, ConsultId, Handle, ModelName, RoleAgent};
    use pernix_orca::{Path as OrcaPath, Run};

    use super::*;
    use crate::verify::tests::{published, term};

    fn h(s: &str) -> Handle {
        parse_handle(s).unwrap()
    }

    fn item() -> ItemId {
        ItemId::from_raw([1; 5])
    }

    /// `agentWait` source, reason, since, and `programStatus.kind == "permission"`.
    type RowWait<'a> = (Option<&'a str>, Option<&'a str>, Option<i64>, bool);

    /// A row on pane `p<x>`, waiting when `wait` is given.
    fn agent(x: &str, wait: Option<RowWait<'_>>) -> Agent {
        let (source, reason, since, permission) = wait.unwrap_or_default();
        Agent {
            worktree_id: "w".into(),
            pane_key: format!("p{x}").into(),
            parent_pane_key: None,
            state: "blocked".into(),
            agent_type: Some("claude".into()),
            blocked: wait.is_some().then_some(true),
            blocked_source: None,
            address: Some(format!("term_{x}").into()),
            state_started_at: Some(700),
            last_assistant_message: None,
            program_kind: permission.then(|| "permission".into()),
            program_message: None,
            wait_source: source.map(Into::into),
            wait_reason: reason.map(Into::into),
            wait_since: since,
        }
    }

    fn worker(d: &str, run: &str, x: &str) -> Worker {
        Worker {
            dispatch_id: d.into(),
            task_id: None,
            run_id: Some(run.into()),
            terminal_handle: Some(format!("term_{x}").into()),
            terminal_state: Some("active".into()),
            dispatch_status: Some("running".into()),
            worktree_id: None,
            liveness: None,
            liveness_source: None,
            observed_at: None,
            outcome: None,
            requires_action: None,
            incarnation: None,
        }
    }

    /// Coordinator on `term_<coord>` (permission state), run `r1` of it with workers on `b`
    /// (approval prompt), `c` (no role file) and `e` (empty role file); run `r2` of worker `b`
    /// with a waiting worker on `d`; an expert on `f` (title wait, no since); `1` an unknown code.
    fn fixture(coord: &str) -> Published {
        let panes = [coord, "b", "c", "d", "e", "f", "1"];
        let rows = panes
            .iter()
            .map(|x| term(&format!("term_{x}"), &format!("p{x}"), None, "w"))
            .collect();
        let runs = [
            Run {
                id: "r1".into(),
                coordinator_handle: Some(format!("term_{coord}").into()),
            },
            Run {
                id: "r2".into(),
                coordinator_handle: Some("term_b".into()),
            },
        ];
        let workers = [
            worker("ctx_00000000000b", "r1", "b"),
            worker("ctx_00000000000c", "r1", "c"),
            worker("ctx_00000000000e", "r1", "e"),
            worker("ctx_00000000000d", "r2", "d"),
            worker("ctx_0000000000f0", "r1", "1"),
        ];
        let mut p = published(rows, &runs, &workers, OrcaPath::Socket);
        let s = Arc::make_mut(&mut p.snap);
        s.agents.rows = vec![
            agent(coord, Some((None, None, None, true))),
            agent(
                "b",
                Some((
                    Some("prompt-text"),
                    Some("agent-approval-prompt"),
                    Some(900),
                    false,
                )),
            ),
            agent("c", Some((Some("hook"), None, Some(950), false))),
            agent("d", Some((Some("hook"), None, Some(800), false))),
            agent("e", Some((Some("hook"), None, Some(960), false))),
            agent("f", Some((Some("title"), None, None, false))),
            agent(
                "1",
                Some((
                    Some("prompt-text"),
                    Some("agent-new-prompt"),
                    Some(990),
                    false,
                )),
            ),
        ]
        .into();
        s.runs.rows = runs.to_vec().into();
        s.workers.rows = workers.to_vec().into();
        p
    }

    fn open(coord: &str) -> Open {
        Open {
            item: item(),
            dispatch: parse_dispatch_id("ctx_00000000000a").unwrap(),
            handle: h(&format!("term_{coord}")),
            agent: AgentName::new("claude").unwrap(),
            model: Some(ModelName::new("claude-opus-5-5").unwrap()),
            started: Millis(0),
        }
    }

    /// A scratch data dir with role files: `b` architect, `e` empty as an older CLI wrote it.
    fn data(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pernix-waits-{}-{name}", std::process::id()));
        let r = d.join("role-starts");
        std::fs::create_dir_all(&r).unwrap();
        std::fs::write(r.join("term_b"), format!("{} architect\n", item())).unwrap();
        std::fs::write(r.join("term_e"), "").unwrap();
        d
    }

    fn run(coord: &str, data: &std::path::Path) -> Vec<Wait> {
        let p = fixture(coord);
        let o = open(coord);
        let live = LiveTracker::default();
        let workers = crate::pause::workers_of(&p, &o);
        let agent = RoleAgent {
            agent: AgentName::new("agy").unwrap(),
            model: None,
            effort: None,
        };
        let turns = [OpenTurn {
            item: item(),
            id: ConsultId::from_raw([7; 5]),
            terminal: h("term_f"),
            name: "PostgreSQL DBA",
            agent: &agent,
            waiting_since: Some(Millis(1000)),
            incarnation: None,
        }];
        waits_of(
            item(),
            Some(&o),
            &live,
            &workers,
            &turns,
            &p,
            &mut |_| Millis(5000),
            &mut |_, t| role_file(data, item(), t),
        )
        .0
    }

    #[test]
    fn waits_of_an_item() {
        let d = data("table");
        let v = run("a", &d);
        let got: Vec<_> = v
            .iter()
            .map(|w| {
                let w = &w.wait;
                (
                    w.role,
                    w.name.as_deref(),
                    w.agent.as_str(),
                    w.kind,
                    w.since.0,
                    w.terminal.as_str(),
                )
            })
            .collect();
        use WaitKind::{Other, Permission};
        use WaitRole::{Architect, Coordinator, Expert, Worker as W};
        assert_eq!(
            got,
            vec![
                // Coordinator: `permission` row without `agentWait.since` -> `stateStartedAt`.
                (Coordinator, None, "claude", Permission, 700, "term_a"),
                (Architect, None, "claude", Permission, 900, "term_b"),
                (W, None, "claude", Permission, 950, "term_c"),
                (W, None, "claude", Permission, 960, "term_e"),
                (W, None, "claude", Other, 990, "term_1"),
                // Expert: title wait without since -> the tracker's first-seen time.
                (
                    Expert,
                    Some("PostgreSQL DBA"),
                    "agy",
                    Permission,
                    1000,
                    "term_f"
                ),
            ],
            "the worker on term_d belongs to a run of a worker: not shown"
        );
        assert_eq!(
            v[0].wait.model.as_ref().map(|m| m.as_str()),
            Some("claude-opus-5-5")
        );
        assert!(
            v.iter()
                .all(|w| w.key.as_str().starts_with("wt-") && w.key.as_str().len() == 19)
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn handle_change_keeps_the_key() {
        let d = data("handle");
        let (before, after) = (run("a", &d), run("9", &d));
        assert_eq!(before[0].wait.terminal.as_str(), "term_a");
        assert_eq!(after[0].wait.terminal.as_str(), "term_9");
        assert_eq!(before[0].key, after[0].key);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
