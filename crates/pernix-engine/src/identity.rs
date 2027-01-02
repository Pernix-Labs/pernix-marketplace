//! Agent identity records (design C2): which agent processes used which terminal incarnation, so
//! an agent whose Orca handle changed is recognised by its own recorded process. Local file
//! `<data>/identities.json`, never shared.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use pernix_model::wire::VerifyReason;
use pernix_model::{AgentActor, Handle, Millis};
use pernix_orca::{Sections, Terminal};
use serde_json::{Value, json};

use crate::core::DataDir;
use crate::help::Help;
use crate::orca::{self, Published};
use crate::roots::write_atomic;
use crate::verify::{Claim, NotVerified, TermIndex, age, verify_claim};

pub const FILE: &str = "identities.json";

/// Start time of a pid, or why it has none (`NotFound` or ESRCH: no such process).
pub type StartOf = Arc<dyn Fn(u32) -> io::Result<u64> + Send + Sync>;

const DAY_MS: i64 = 86_400_000;

/// An agent process: pid and its start time (a reused pid has another start time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub start: u64,
}

/// The agent process that asks, with the handle and pane its environment names.
#[derive(Clone, Debug)]
pub struct Caller {
    pub proc: Proc,
    pub handle: Handle,
    pub pane: Option<Box<str>>,
}

/// How fresh the terminals read is for a claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Never records (`AckWho`).
    Ack,
    /// No terminals read since the request.
    Old,
    /// The read in `p` started after the request.
    Fresh,
}

#[derive(Clone, Copy, Debug)]
pub struct Accepted {
    pub actor: AgentActor,
    /// The records changed: the caller saves them.
    pub save: bool,
}

/// One terminal incarnation: its handles over time and the agent processes that used it.
#[derive(Clone, Debug)]
struct Rec {
    incarnation: Box<str>,
    handle: Handle,
    at: Millis,
    later: Vec<(Handle, Millis)>,
    procs: Vec<Proc>,
}

pub struct Identities {
    recs: Mutex<Vec<Rec>>,
    data: Option<DataDir>,
    start_of: StartOf,
    /// Held over a whole save, taken before `recs` (never the reverse).
    save_lock: Mutex<()>,
    /// The help terminals, checked before any other identity (Help chats 1).
    help: Help,
}

/// One claim as `verify` sees it.
struct Ask<'a> {
    claim: &'a Claim,
    caller: Option<&'a Caller>,
    p: &'a Published,
    mono: u64,
    now: Millis,
    look: Look,
}

impl Ask<'_> {
    fn refuse(&self, reason: VerifyReason, moved: bool) -> NotVerified {
        NotVerified {
            reason,
            data_age_ms: age(self.p, Sections::TERMINALS, self.mono),
            moved,
        }
    }

    /// Another handle holds the pane, or the caller's handle was replaced (R1.9, R5.7).
    fn moved(&self) -> NotVerified {
        self.refuse(VerifyReason::NoRow, true)
    }
}

impl Default for Identities {
    fn default() -> Identities {
        Identities {
            recs: Mutex::new(Vec::new()),
            data: None,
            start_of: Arc::new(|_: u32| -> io::Result<u64> {
                Err(io::ErrorKind::Unsupported.into())
            }),
            save_lock: Mutex::new(()),
            help: Help::default(),
        }
    }
}

impl fmt::Debug for Identities {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identities")
            .field("records", &lock(&self.recs).len())
            .field("data", &self.data)
            .finish()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// "No such process": `NotFound`, or ESRCH on unix.
fn gone(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound || (cfg!(unix) && e.raw_os_error() == Some(3))
}

/// Whether a record names `h`: as its handle or one of its later handles.
fn names(r: &Rec, h: &str) -> bool {
    r.handle.as_str() == h || r.later.iter().any(|(x, _)| x.as_str() == h)
}

/// Reads `<data>/identities.json`. Missing: empty. Damaged: moved aside, one line, empty.
pub fn load(data: &DataDir, now: Millis, start_of: StartOf) -> Identities {
    let path = data.0.join(FILE);
    let _ = fs::remove_file(data.0.join(format!("{FILE}.tmp")));
    let recs = match fs::read(&path) {
        Ok(b) => parse(&b).unwrap_or_else(|| {
            damaged(&path, now);
            Vec::new()
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(_) => {
            damaged(&path, now);
            Vec::new()
        }
    };
    Identities {
        recs: Mutex::new(recs),
        data: Some(data.clone()),
        start_of,
        save_lock: Mutex::new(()),
        help: Help::load(data, now),
    }
}

fn damaged(path: &Path, now: Millis) {
    let bad = path.with_file_name(format!("{FILE}.bad-{}", now.0));
    match fs::rename(path, &bad) {
        Ok(()) => eprintln!("pernixd: identities damaged, moved to {}", bad.display()),
        Err(e) => eprintln!("pernixd: identities {}: {e}", path.display()),
    }
}

fn parse(b: &[u8]) -> Option<Vec<Rec>> {
    let v: Value = serde_json::from_slice(b).ok()?;
    if v.get("v")?.as_u64()? != 1 {
        return None;
    }
    v.get("terminals")?.as_array()?.iter().map(rec).collect()
}

fn rec(v: &Value) -> Option<Rec> {
    let incarnation = v.get("incarnation")?.as_str()?;
    if incarnation.is_empty() {
        return None;
    }
    let later = v
        .get("later")?
        .as_array()?
        .iter()
        .map(|e| {
            let [h, m] = e.as_array()?.as_slice() else {
                return None;
            };
            Some((Handle::new(h.as_str()?)?, Millis(m.as_i64()?)))
        })
        .collect::<Option<Vec<_>>>()?;
    let procs = v
        .get("procs")?
        .as_array()?
        .iter()
        .map(|e| {
            let [pid, start] = e.as_array()?.as_slice() else {
                return None;
            };
            Some(Proc {
                pid: u32::try_from(pid.as_u64()?).ok()?,
                start: start.as_u64()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Rec {
        incarnation: incarnation.into(),
        handle: Handle::new(v.get("handle")?.as_str()?)?,
        at: Millis(v.get("at")?.as_i64()?),
        later,
        procs,
    })
}

fn to_json(recs: &[Rec]) -> String {
    let terminals: Vec<Value> = recs
        .iter()
        .map(|r| {
            json!({
                "incarnation": r.incarnation,
                "handle": r.handle.as_str(),
                "at": r.at.0,
                "later": r.later.iter().map(|(h, m)| json!([h.as_str(), m.0])).collect::<Vec<_>>(),
                "procs": r.procs.iter().map(|p| json!([p.pid, p.start])).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "v": 1, "terminals": terminals }).to_string()
}

impl Identities {
    pub fn help(&self) -> &Help {
        &self.help
    }

    /// Whether process `p` is recorded for terminal incarnation `i`.
    pub(crate) fn ran(&self, p: Proc, i: &str) -> bool {
        lock(&self.recs)
            .iter()
            .any(|r| &*r.incarnation == i && r.procs.contains(&p))
    }

    /// Writes the records to `<data>/identities.json`: save lock, copy under the records lock,
    /// then the atomic write. A failed write logs one line and keeps the records in memory.
    pub fn save(&self) {
        let Some(data) = &self.data else { return };
        let _save = lock(&self.save_lock);
        let recs: Vec<Rec> = lock(&self.recs).clone();
        if let Err(e) = write_atomic(data, FILE, &to_json(&recs)) {
            eprintln!("pernixd: identities {}: {e}", data.0.join(FILE).display());
        }
    }

    /// Records copied out: the records lock is not held by the caller.
    fn matching(&self, pred: impl Fn(&Rec) -> bool) -> Vec<Rec> {
        lock(&self.recs)
            .iter()
            .filter(|r| pred(r))
            .cloned()
            .collect()
    }

    fn start_is(&self, p: Proc) -> bool {
        matches!((self.start_of)(p.pid), Ok(s) if s == p.start)
    }

    /// A record is live when one of its processes is still the same process.
    fn alive(&self, r: &Rec) -> bool {
        r.procs.iter().any(|p| self.start_is(*p))
    }

    /// Cleanup (C2): drops a process that is gone or reused. A read error other than "no such
    /// process" keeps it. Then drops a record with no process, no row for its incarnation, and
    /// `at` older than a day.
    fn clean(&self, recs: &mut Vec<Rec>, t: &TermIndex, now: Millis) {
        for r in recs.iter_mut() {
            r.procs.retain(|p| match (self.start_of)(p.pid) {
                Ok(s) => s == p.start,
                Err(e) => !gone(&e),
            });
        }
        recs.retain(|r| {
            !(r.procs.is_empty()
                && t.incarnation_row(&r.incarnation).is_none()
                && now.saturating_sub(r.at).0 > DAY_MS)
        });
    }

    /// Whether `verify` must read terminals first: the caller's process is not recorded for its
    /// row's incarnation, and the record (if any) has no change yet (C2 "When recorded").
    pub fn needs_read(&self, claim: &Claim, caller: Option<&Caller>, p: &Published) -> bool {
        let Some(c) = caller.filter(|c| c.handle == claim.handle) else {
            return false;
        };
        let t = &*p.terms;
        let Some(i) = t
            .row(claim.handle.as_str())
            .and_then(|r| t.incarnation_of(r))
        else {
            return false;
        };
        match self.matching(|r| &*r.incarnation == i).first() {
            None => true,
            Some(r) => !r.procs.contains(&c.proc) && r.handle == claim.handle && r.later.is_empty(),
        }
    }

    /// Decides a claim (C2 "verify"). Records changes in memory; the caller saves when `save`.
    pub fn verify(
        &self,
        claim: &Claim,
        caller: Option<&Caller>,
        p: &Published,
        mono: u64,
        now: Millis,
        look: Look,
    ) -> Result<Accepted, NotVerified> {
        let a = Ask {
            claim,
            caller,
            p,
            mono,
            now,
            look,
        };
        let actor = match verify_claim(claim, p, mono) {
            Ok(actor) => actor,
            Err(e) if e.reason == VerifyReason::NoRow => return self.by_pane(e, &a),
            Err(e) => return Err(e),
        };
        let t = &*p.terms;
        let Some(i) = t
            .row(claim.handle.as_str())
            .and_then(|r| t.incarnation_of(r))
        else {
            return Ok(Accepted { actor, save: false });
        };
        let (res, pushed) = {
            let mut recs = lock(&self.recs);
            self.decide(&mut recs, i, &a, actor)
        };
        if let Some((h1, h2)) = pushed {
            eprintln!("pernixd: terminal {h1} now has handle {h2}");
        }
        res
    }

    /// Steps 3-5 for a row that holds the claimed handle. Returns the second handle added to a
    /// record, for the log line written after the lock is released.
    fn decide(
        &self,
        recs: &mut Vec<Rec>,
        i: &str,
        a: &Ask<'_>,
        actor: AgentActor,
    ) -> (Result<Accepted, NotVerified>, Option<(Handle, Handle)>) {
        let claimed = a.claim.handle;
        let own = a.caller.filter(|c| c.handle == claimed);
        let Some(k) = recs.iter().position(|r| &*r.incarnation == i) else {
            // Step 3: no record for this incarnation.
            if a.caller
                .is_some_and(|c| c.handle != claimed && c.pane.as_deref() == Some(&*a.claim.pane))
            {
                return (Err(a.moved()), None);
            }
            if a.look == Look::Ack || (a.look == Look::Old && own.is_some()) {
                return (Ok(Accepted { actor, save: false }), None);
            }
            let procs: Vec<Proc> = own.map(|c| c.proc).into_iter().collect();
            let added = !procs.is_empty();
            recs.push(Rec {
                incarnation: i.into(),
                handle: claimed,
                at: a.now,
                later: Vec::new(),
                procs,
            });
            if added {
                self.clean(recs, &a.p.terms, a.now);
            }
            return (Ok(Accepted { actor, save: true }), None);
        };
        if recs[k].handle == claimed && recs[k].later.is_empty() {
            // Step 4: same handle, never changed.
            let Some(c) = own.filter(|c| !recs[k].procs.contains(&c.proc)) else {
                return (Ok(Accepted { actor, save: false }), None);
            };
            return match a.look {
                Look::Ack => (Ok(Accepted { actor, save: false }), None),
                Look::Old => {
                    let reason = if orca::up(&a.p.state) {
                        VerifyReason::AgentStateUnknown
                    } else {
                        VerifyReason::OrcaUnavailable
                    };
                    (Err(a.refuse(reason, false)), None)
                }
                Look::Fresh => {
                    recs[k].procs.push(c.proc);
                    self.clean(recs, &a.p.terms, a.now);
                    (Ok(Accepted { actor, save: true }), None)
                }
            };
        }
        // Step 5: another handle, or changed before.
        let rec = &recs[k];
        let known = a
            .caller
            .is_some_and(|c| c.handle == rec.handle && rec.procs.contains(&c.proc));
        if !known {
            return (Err(a.moved()), None);
        }
        let actor = AgentActor {
            handle: rec.handle,
            ..actor
        };
        let h1 = rec.handle;
        let new = claimed != h1 && !rec.later.iter().any(|(h, _)| *h == claimed);
        if new && a.look != Look::Ack {
            recs[k].later.push((claimed, a.now));
            return (Ok(Accepted { actor, save: true }), Some((h1, claimed)));
        }
        (Ok(Accepted { actor, save: false }), None)
    }

    /// Step 6: no row holds the claimed handle. The pane's one row decides, through its record.
    fn by_pane(&self, e: NotVerified, a: &Ask<'_>) -> Result<Accepted, NotVerified> {
        let t = &*a.p.terms;
        let row = match t.pane_row(&a.claim.pane) {
            Ok(None) => return Err(e),
            Err(()) => return Err(a.moved()),
            Ok(Some(row)) => row,
        };
        let Some(i) = t.incarnation_of(row) else {
            return Err(a.moved());
        };
        let claimed = a.claim.handle;
        let known = |r: &Rec| {
            a.caller
                .is_some_and(|c| c.handle == r.handle && r.procs.contains(&c.proc))
        };
        let Some(rec) = self
            .matching(|r| &*r.incarnation == i && names(r, claimed.as_str()))
            .into_iter()
            .find(known)
        else {
            return Err(a.moved());
        };
        let Some(row_handle) = Handle::new(&row.handle) else {
            return Err(a.moved());
        };
        // K1: the new row must verify before its handle is stored or logged.
        let shown = Claim {
            handle: row_handle,
            ..a.claim.clone()
        };
        let mut actor = verify_claim(&shown, a.p, a.mono)?;
        actor.handle = rec.handle;
        let pushed = {
            let mut recs = lock(&self.recs);
            let Some(r) = recs.iter_mut().find(|r| &*r.incarnation == i) else {
                return Err(a.moved());
            };
            let new = !names(r, row_handle.as_str());
            if new && a.look != Look::Ack {
                r.later.push((row_handle, a.now));
                Some(r.handle)
            } else {
                None
            }
        };
        if let Some(h1) = pushed {
            eprintln!("pernixd: terminal {h1} now has handle {row_handle}");
        }
        Ok(Accepted {
            actor,
            save: pushed.is_some(),
        })
    }

    /// The record of `h`: the one of its row's incarnation, else one that names `h` and has a row.
    fn record_for(&self, h: &str, t: &TermIndex) -> Option<Rec> {
        let by_row = t
            .row(h)
            .and_then(|r| t.incarnation_of(r))
            .and_then(|i| self.matching(|r| &*r.incarnation == i).into_iter().next());
        by_row.or_else(|| {
            self.matching(|r| names(r, h) && t.incarnation_row(&r.incarnation).is_some())
                .into_iter()
                .next()
        })
    }

    /// The row of the agent's live terminal for `h`, as `TermIndex::at` falls back to it (C3).
    pub fn row<'t>(&self, h: &str, t: &'t TermIndex) -> Option<&'t Terminal> {
        self.matching(|r| r.handle.as_str() == h)
            .iter()
            .filter(|r| self.alive(r))
            .find_map(|r| t.incarnation_row(&r.incarnation))
    }

    /// Every handle of the agent behind `h`: its first, its later ones, its row's current one.
    pub fn handles(&self, h: &str, t: &TermIndex) -> Vec<Handle> {
        let Some(r) = self.record_for(h, t) else {
            return Handle::new(h).into_iter().collect();
        };
        let current = t
            .incarnation_row(&r.incarnation)
            .and_then(|row| Handle::new(&row.handle));
        let mut out: Vec<Handle> = Vec::new();
        for x in std::iter::once(r.handle)
            .chain(r.later.iter().map(|(x, _)| *x))
            .chain(current)
        {
            if !out.contains(&x) {
                out.push(x);
            }
        }
        out
    }

    /// The agent's first handle while its process is live; `h` otherwise (C3).
    pub fn first(&self, h: Handle, t: &TermIndex) -> Handle {
        match self.record_for(h.as_str(), t) {
            Some(r) if self.alive(&r) => r.handle,
            _ => h,
        }
    }

    /// Test seam: a record for `incarnation` with `handle` and `later`, no process.
    #[cfg(test)]
    pub(crate) fn push_record(&self, incarnation: &str, handle: &str, later: &[&str]) {
        let at = Millis(0);
        lock(&self.recs).push(Rec {
            incarnation: incarnation.into(),
            handle: Handle::new(handle).unwrap(),
            at,
            later: later
                .iter()
                .map(|h| (Handle::new(h).unwrap(), at))
                .collect(),
            procs: Vec::new(),
        });
    }
}

#[cfg(test)]
mod tests {
    use pernix_orca::Path;

    use super::*;
    use crate::testutil::Scratch;
    use crate::verify::tests::{NOW, claim, published, term};

    const PANE: &str = "t1:l1";
    const I1: &str = "inc-1";
    const I2: &str = "inc-2";
    const H1: &str = "term_a1";
    const H2: &str = "term_b2";
    const H3: &str = "term_c3";
    const P1: (u32, u64) = (10, 100);
    const P2: (u32, u64) = (11, 110);

    /// Start times of the processes listed in `live`; any other pid is no such process.
    fn starts(live: &Arc<Mutex<Vec<(u32, u64)>>>) -> StartOf {
        let live = Arc::clone(live);
        Arc::new(move |pid: u32| {
            lock(&live)
                .iter()
                .find(|p| p.0 == pid)
                .map(|p| p.1)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        })
    }

    fn row(handle: &str, pane: &str, inc: Option<&str>) -> Terminal {
        let mut t = term(handle, pane, None, "w1");
        t.incarnation = inc.map(Into::into);
        t
    }

    fn caller(p: (u32, u64), handle: &str, pane: &str) -> Caller {
        Caller {
            proc: Proc {
                pid: p.0,
                start: p.1,
            },
            handle: Handle::new(handle).unwrap(),
            pane: Some(pane.into()),
        }
    }

    /// One request, its terminal rows and live processes, and the outcome it must have.
    struct Step {
        rows: Vec<Terminal>,
        live: Vec<(u32, u64)>,
        pane: &'static str,
        /// The caller process and the handle in its environment; `None` for a bare claim.
        caller: Option<((u32, u64), &'static str)>,
        claim: &'static str,
        look: Look,
        want: Result<(&'static str, bool), (VerifyReason, bool)>,
        /// Records held after the request.
        recs: usize,
    }

    fn step(
        rows: Vec<Terminal>,
        live: &[(u32, u64)],
        caller: Option<((u32, u64), &'static str)>,
        claim: &'static str,
        look: Look,
        want: Result<(&'static str, bool), (VerifyReason, bool)>,
        recs: usize,
    ) -> Step {
        Step {
            rows,
            live: live.to_vec(),
            pane: PANE,
            caller,
            claim,
            look,
            want,
            recs,
        }
    }

    fn accept(h: &'static str, save: bool) -> Result<(&'static str, bool), (VerifyReason, bool)> {
        Ok((h, save))
    }

    fn refuse(
        reason: VerifyReason,
        moved: bool,
    ) -> Result<(&'static str, bool), (VerifyReason, bool)> {
        Err((reason, moved))
    }

    /// Design "The proof" and "pernixd restart, damage, several changes", one case per row.
    fn cases() -> Vec<(&'static str, Vec<Step>)> {
        let fresh = Look::Fresh;
        let at_h1 = || vec![row(H1, PANE, Some(I1))];
        let at_h2 = || vec![row(H2, PANE, Some(I1))];
        vec![
            (
                "kept handle",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, false),
                        1,
                    ),
                ],
            ),
            (
                "H1 after change",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        at_h2(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        at_h2(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, false),
                        1,
                    ),
                ],
            ),
            (
                "H2 sent",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        at_h2(),
                        &[P1],
                        Some((P1, H1)),
                        H2,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                ],
            ),
            (
                "H1 -> H2 -> H1",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        at_h2(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, false),
                        1,
                    ),
                    // An unrecorded process claiming H1 after a change is refused (R5.2).
                    step(
                        at_h1(),
                        &[P1, P2],
                        Some((P2, H1)),
                        H1,
                        fresh,
                        refuse(VerifyReason::NoRow, true),
                        1,
                    ),
                ],
            ),
            (
                "unknown process",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        at_h1(),
                        &[P1, P2],
                        Some((P2, H1)),
                        H1,
                        Look::Old,
                        refuse(VerifyReason::AgentStateUnknown, false),
                        1,
                    ),
                    step(
                        at_h1(),
                        &[P1, P2],
                        Some((P2, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                ],
            ),
            (
                "reused pid",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    // Pid 10 now has another start time: that process is not recorded.
                    step(
                        at_h2(),
                        &[(10, 999)],
                        Some(((10, 999), H1)),
                        H1,
                        fresh,
                        refuse(VerifyReason::NoRow, true),
                        1,
                    ),
                ],
            ),
            (
                "other incarnation",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        vec![row(H2, PANE, Some(I2))],
                        &[P1],
                        Some((P1, H1)),
                        H2,
                        fresh,
                        refuse(VerifyReason::NoRow, true),
                        1,
                    ),
                ],
            ),
            (
                "new terminal, own handle",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        vec![row(H1, PANE, Some(I2))],
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        2,
                    ),
                ],
            ),
            (
                "ack and old record nothing",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        Look::Ack,
                        accept(H1, false),
                        0,
                    ),
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        Look::Old,
                        accept(H1, false),
                        0,
                    ),
                ],
            ),
            (
                "new row with placeholder tab",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        vec![Terminal {
                            recorded_pane_key: Some(PANE.into()),
                            ..row(H2, "pty:7:l1", Some(I1))
                        }],
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        refuse(VerifyReason::TabNotOpen, false),
                        1,
                    ),
                ],
            ),
            (
                "missing and repeated incarnation",
                vec![
                    step(
                        vec![row(H1, PANE, None)],
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, false),
                        0,
                    ),
                    step(
                        vec![row(H1, PANE, Some(I1)), row(H3, "t3:l3", Some(I1))],
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, false),
                        0,
                    ),
                ],
            ),
            (
                "changed handle, missing or repeated incarnation",
                vec![
                    step(
                        at_h1(),
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        accept(H1, true),
                        1,
                    ),
                    step(
                        vec![row(H2, PANE, None)],
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        refuse(VerifyReason::NoRow, true),
                        1,
                    ),
                    step(
                        vec![row(H2, PANE, Some(I1)), row(H3, "t3:l3", Some(I1))],
                        &[P1],
                        Some((P1, H1)),
                        H1,
                        fresh,
                        refuse(VerifyReason::NoRow, true),
                        1,
                    ),
                ],
            ),
        ]
    }

    /// Every case of `cases` ends with the outcome and record count its steps name.
    #[test]
    fn verify_cases() {
        let dir = Scratch::new("identity-cases");
        let data = DataDir(dir.to_path_buf());
        for (name, steps) in cases() {
            let live = Arc::new(Mutex::new(Vec::new()));
            let ids = load(&data, Millis(0), starts(&live));
            for (n, s) in steps.iter().enumerate() {
                *lock(&live) = s.live.clone();
                let p = published(s.rows.clone(), &[], &[], Path::Socket);
                let c = s.caller.map(|(p, h)| caller(p, h, s.pane));
                let before = to_json(&lock(&ids.recs));
                let got = ids
                    .verify(
                        &claim(s.claim, s.pane, "w1"),
                        c.as_ref(),
                        &p,
                        NOW,
                        Millis(NOW as i64),
                        s.look,
                    )
                    .map(|a| (a.actor.handle.to_string(), a.save))
                    .map_err(|e| (e.reason, e.moved));
                let want = s.want.map(|(h, save)| (h.to_string(), save));
                assert_eq!(got, want, "{name} step {n}");
                assert_eq!(lock(&ids.recs).len(), s.recs, "{name} step {n} records");
                if s.want.is_err() {
                    assert_eq!(
                        to_json(&lock(&ids.recs)),
                        before,
                        "{name} step {n} changed records"
                    );
                }
            }
        }
    }

    fn at(h: &str, pane: &str) -> Vec<Terminal> {
        vec![row(h, pane, Some(I1))]
    }

    fn rec_at(inc: &str, h: &str, at: i64, procs: &[(u32, u64)]) -> Rec {
        Rec {
            incarnation: inc.into(),
            handle: Handle::new(h).unwrap(),
            at: Millis(at),
            later: Vec::new(),
            procs: procs
                .iter()
                .map(|&(pid, start)| Proc { pid, start })
                .collect(),
        }
    }

    /// Missing file loads empty and writes nothing; a saved file loads back the same; a damaged
    /// file is moved aside and loads empty; cleanup drops gone and reused processes and an
    /// old, unlisted, empty record, and nothing else.
    #[test]
    fn save_load_damage_and_cleanup() {
        let dir = Scratch::new("identity-file");
        let data = DataDir(dir.to_path_buf());
        let live = Arc::new(Mutex::new(vec![P1]));
        let ids = load(&data, Millis(1), starts(&live));
        assert!(!dir.join(FILE).exists());
        let p = published(at(H1, PANE), &[], &[], Path::Socket);
        let c = caller(P1, H1, PANE);
        let a = ids
            .verify(
                &claim(H1, PANE, "w1"),
                Some(&c),
                &p,
                NOW,
                Millis(NOW as i64),
                Look::Fresh,
            )
            .unwrap();
        assert!(a.save);
        ids.save();
        let back = load(&data, Millis(2), starts(&live));
        assert_eq!(
            to_json(&lock(&back.recs)),
            to_json(&lock(&ids.recs)),
            "saved file loads back"
        );
        fs::write(
            dir.join(format!("{FILE}.tmp")),
            br#"{"v":1,"terminals":[]}"#,
        )
        .unwrap();
        let beside = load(&data, Millis(3), starts(&live));
        assert_eq!(
            to_json(&lock(&beside.recs)),
            to_json(&lock(&ids.recs)),
            "leftover tmp, whole file loads"
        );
        fs::write(dir.join(FILE), b"{not json").unwrap();
        let damaged = load(&data, Millis(77), starts(&live));
        assert!(dir.join("identities.json.bad-77").exists());
        assert!(!dir.join(FILE).exists());
        assert!(lock(&damaged.recs).is_empty());

        let refusing: StartOf = Arc::new(|pid: u32| -> io::Result<u64> {
            match pid {
                10 => Ok(999),
                11 => Err(io::ErrorKind::NotFound.into()),
                _ => Err(io::ErrorKind::PermissionDenied.into()),
            }
        });
        let mut only = Identities {
            recs: Mutex::new(vec![
                rec_at(I1, H1, 0, &[(10, 100), (11, 110), (12, 120)]),
                rec_at(I2, H2, 0, &[(11, 110)]),
                rec_at(I1, H3, DAY_MS, &[]),
            ]),
            ..Identities::default()
        };
        only.start_of = refusing;
        only.clean(
            &mut lock(&only.recs),
            &TermIndex::default(),
            Millis(DAY_MS + 1),
        );
        let left: Vec<(Box<str>, Vec<Proc>)> = lock(&only.recs)
            .iter()
            .map(|r| (r.handle.as_str().into(), r.procs.clone()))
            .collect();
        assert_eq!(
            left,
            vec![
                (
                    H1.into(),
                    vec![Proc {
                        pid: 12,
                        start: 120
                    }]
                ),
                (H3.into(), vec![]),
            ]
        );
    }
}
