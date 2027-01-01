//! Help terminals (Help chats 1, design section 2): which Orca terminals belong to Help, kept in
//! `<data>/help/terminals.json`, who a caller from one of them is, and the label of a file source.

use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use pernix_model::chat::ChatId;
use pernix_model::{Handle, Millis};
use pernix_orca::{Path as ReadPath, Sections, Worker};
use serde_json::{Value, json};

use crate::core::DataDir;
use crate::identity::{Identities, Proc};
use crate::orca::{Published, up};
use crate::roots::write_atomic;
use crate::verify::{Claim, TermIndex, cut};
use crate::watch::over;

/// The list, relative to the data dir.
pub const FILE: &str = "help/terminals.json";

/// One help terminal. `owner` is a chat id or `setup`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub owner: Box<str>,
    pub handle: Handle,
    /// Handles Orca gave the terminal later.
    pub later: Vec<Handle>,
    pub incarnation: Option<Box<str>>,
    pub pane: Option<Box<str>>,
    /// Agent processes seen in it.
    pub procs: Vec<Proc>,
    pub folders: Vec<PathBuf>,
    pub boot: Box<str>,
    pub at: Millis,
}

/// A terminal the service is about to create; `before` are the handles Orca listed then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Starting {
    pub owner: Box<str>,
    pub before: Vec<Handle>,
    pub at: Millis,
}

/// A terminal Orca listed as a worker of `run`, a run of Help. It stays one until Orca lists the
/// run or the terminal no more, under whatever handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub run: Box<str>,
    pub incarnation: Box<str>,
    /// Every handle Orca gave the terminal since it was listed, oldest first.
    pub handles: Vec<Handle>,
    /// Agent processes seen in it.
    pub procs: Vec<Proc>,
}

/// `terminals.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Terminals {
    pub terminals: Vec<Entry>,
    pub starting: Vec<Starting>,
    /// Orca runs that a help agent or one of its workers coordinates.
    pub runs: Vec<Box<str>>,
    pub workers: Vec<Member>,
}

fn list<T>(v: &Value, key: &str, f: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    v.get(key)?.as_array()?.iter().map(f).collect()
}

fn text(v: &Value) -> Option<Box<str>> {
    v.as_str().map(Into::into)
}

fn handle(v: &Value) -> Option<Handle> {
    Handle::new(v.as_str()?)
}

fn proc(v: &Value) -> Option<Proc> {
    let [pid, start] = v.as_array()?.as_slice() else {
        return None;
    };
    Some(Proc {
        pid: u32::try_from(pid.as_u64()?).ok()?,
        start: start.as_u64()?,
    })
}

fn entry(v: &Value) -> Option<Entry> {
    Some(Entry {
        owner: text(v.get("for")?)?,
        handle: handle(v.get("handle")?)?,
        later: list(v, "later", handle)?,
        incarnation: v.get("incarnation").and_then(text),
        pane: v.get("pane").and_then(text),
        procs: list(v, "procs", proc)?,
        folders: list(v, "folders", |f| Some(f.as_str()?.into()))?,
        boot: text(v.get("boot")?)?,
        at: Millis(v.get("at")?.as_i64()?),
    })
}

fn starting(v: &Value) -> Option<Starting> {
    Some(Starting {
        owner: text(v.get("for")?)?,
        before: list(v, "before", handle)?,
        at: Millis(v.get("at")?.as_i64()?),
    })
}

fn member(v: &Value) -> Option<Member> {
    Some(Member {
        run: text(v.get("run")?)?,
        incarnation: text(v.get("incarnation")?)?,
        handles: list(v, "handles", handle)?,
        procs: list(v, "procs", proc)?,
    })
}

fn parse(b: &[u8]) -> Option<Terminals> {
    let v: Value = serde_json::from_slice(b).ok()?;
    if v.get("v")?.as_u64()? != 1 {
        return None;
    }
    Some(Terminals {
        terminals: list(&v, "terminals", entry)?,
        starting: list(&v, "starting", starting)?,
        runs: list(&v, "runs", text)?,
        workers: match v.get("workers") {
            Some(_) => list(&v, "workers", member)?,
            None => Vec::new(),
        },
    })
}

fn to_json(t: &Terminals) -> Value {
    let handles = |hs: &[Handle]| hs.iter().map(|h| json!(h.as_str())).collect::<Vec<_>>();
    let procs = |ps: &[Proc]| {
        ps.iter()
            .map(|p| json!([p.pid, p.start]))
            .collect::<Vec<_>>()
    };
    json!({
        "v": 1,
        "terminals": t.terminals.iter().map(|e| json!({
            "for": e.owner,
            "handle": e.handle.as_str(),
            "later": handles(&e.later),
            "incarnation": e.incarnation,
            "pane": e.pane,
            "procs": procs(&e.procs),
            "folders": e.folders.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>(),
            "boot": e.boot,
            "at": e.at.0,
        })).collect::<Vec<_>>(),
        "starting": t.starting.iter().map(|s| json!({
            "for": s.owner,
            "before": handles(&s.before),
            "at": s.at.0,
        })).collect::<Vec<_>>(),
        "runs": t.runs,
        "workers": t.workers.iter().map(|m| json!({
            "run": m.run,
            "incarnation": m.incarnation,
            "handles": handles(&m.handles),
            "procs": procs(&m.procs),
        })).collect::<Vec<_>>(),
    })
}

/// What was read from the list file.
enum Read {
    List(Terminals),
    /// Damaged or of an unknown version. `kept`: the copy beside it was made.
    Damaged {
        kept: bool,
    },
}

fn read(data: &DataDir, now: Millis) -> Read {
    let path = data.0.join(FILE);
    let got = match fs::read(&path) {
        Ok(b) => parse(&b),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Terminals::default()),
        Err(_) => None,
    };
    if let Some(t) = got {
        return Read::List(t);
    }
    let bad = path.with_file_name(format!("terminals.json.bad-{}", now.0));
    let moved = fs::rename(&path, &bad);
    match &moved {
        Ok(()) => eprintln!(
            "pernixd: help terminals damaged, moved to {}",
            bad.display()
        ),
        Err(e) => eprintln!("pernixd: help terminals {}: {e}", path.display()),
    }
    Read::Damaged {
        kept: moved.is_ok(),
    }
}

/// Where a request comes from: what its process chain shows, and what it claims.
#[derive(Clone, Copy, Debug, Default)]
pub struct Origin<'a> {
    pub handles: &'a [Handle],
    pub procs: &'a [Proc],
    pub claim: Option<&'a Claim>,
}

impl Origin<'_> {
    fn named(&self) -> impl Iterator<Item = Handle> + '_ {
        let claimed = self.claim.map(|c| c.handle);
        self.handles.iter().copied().chain(claimed)
    }
}

/// Who a caller is when Help has to do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// A help terminal; `chat` is `None` for the one of setup.
    Help {
        handle: Handle,
        chat: Option<ChatId>,
    },
    /// A worker of a run that Help or one of its workers coordinates (R6.15).
    Worker { handle: Handle },
    /// The handle was the one of a live help terminal and now names another terminal, and the
    /// process is known from neither (R6.7).
    Unclear { handle: Handle },
}

#[derive(Debug, Default)]
struct State {
    list: Terminals,
    /// Handles that counted as foreman before, so they need no further read (design "The gap").
    foremen: Vec<Handle>,
}

/// The help terminals of this service.
#[derive(Debug, Default)]
pub struct Help {
    state: Mutex<State>,
    damaged: bool,
    data: Option<DataDir>,
    /// Held over a whole save, taken before `state`.
    save_lock: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `h` now names a terminal that isn't the one of incarnation `i`.
fn taken(h: Handle, i: Option<&str>, t: &TermIndex) -> bool {
    let now = t.row(h.as_str()).and_then(|r| r.incarnation.as_deref());
    matches!((now, i), (Some(now), Some(i)) if now != i)
}

/// The incarnation of the terminal that `h` names or named: of its row, else of the worker of Help
/// or the recorded agent that had the handle before Orca gave its terminal a new one.
fn incarnation(h: &str, list: &Terminals, t: &TermIndex, ids: &Identities) -> Option<Box<str>> {
    if let Some(r) = t.row(h) {
        return r.incarnation.clone();
    }
    let member = list.workers.iter().find(|m| m.names(h));
    member.map(|m| m.incarnation.clone()).or_else(|| {
        let now = ids.handles(h, t);
        now.iter()
            .find_map(|x| t.row(x.as_str())?.incarnation.clone())
    })
}

/// Whether the terminal of incarnation `i`, or else of handle `h`, is a worker of a run of Help.
/// An unsettled row of another run takes it out: Orca reuses terminals.
fn works(i: Option<&str>, h: &str, list: &Terminals, workers: &[Worker], t: &TermIndex) -> bool {
    let now = i.and_then(|i| t.incarnation_row(i)).map(|r| &*r.handle);
    let mine = |w: &&Worker| match (i, w.incarnation.as_deref()) {
        (Some(a), Some(b)) => a == b,
        _ => w
            .terminal_handle
            .as_deref()
            .is_some_and(|x| x == h || now == Some(x)),
    };
    let ours = |w: &Worker| w.run_id.as_ref().is_some_and(|r| list.runs.contains(r));
    let listed = list.workers.iter().any(|m| i == Some(&*m.incarnation));
    (listed || workers.iter().filter(mine).any(ours))
        && !workers.iter().filter(mine).any(|w| !ours(w) && !over(w))
}

/// Keeps the terminals of the workers of Help's runs, each with its handles so far.
fn enrol(list: &mut Terminals, workers: &[Worker], t: &TermIndex) {
    for w in workers {
        let Some(run) = w.run_id.as_ref().filter(|r| list.runs.contains(r)) else {
            continue;
        };
        let h = w.terminal_handle.as_deref();
        let i = w
            .incarnation
            .as_deref()
            .or_else(|| t.row(h?)?.incarnation.as_deref());
        let Some(i) = i.filter(|i| t.incarnation_row(i).is_some()) else {
            continue;
        };
        let same = |m: &Member| m.run == *run && *m.incarnation == *i;
        let k = list.workers.iter().position(same).unwrap_or_else(|| {
            list.workers.push(Member {
                run: run.clone(),
                incarnation: i.into(),
                handles: Vec::new(),
                procs: Vec::new(),
            });
            list.workers.len() - 1
        });
        if let Some(h) = h.and_then(Handle::new).filter(|h| !taken(*h, Some(i), t)) {
            list.workers[k].add(h);
        }
    }
    for m in &mut list.workers {
        if let Some(h) = t
            .incarnation_row(&m.incarnation)
            .and_then(|r| Handle::new(&r.handle))
        {
            m.add(h);
        }
    }
}

impl Member {
    fn names(&self, h: &str) -> bool {
        self.handles.iter().any(|x| x.as_str() == h)
    }

    fn add(&mut self, h: Handle) {
        if !self.handles.contains(&h) {
            self.handles.push(h);
        }
    }
}

impl Entry {
    /// Whether Orca ever gave this terminal the handle `h`.
    fn names(&self, h: &str) -> bool {
        self.handle.as_str() == h || self.later.iter().any(|l| l.as_str() == h)
    }

    /// Whether `h` is this terminal's now.
    fn is(&self, h: Handle, t: &TermIndex) -> bool {
        self.names(h.as_str()) && !taken(h, self.incarnation.as_deref(), t)
            || self.row(t).is_some_and(|r| r.handle.as_ref() == h.as_str())
    }

    fn row<'t>(&self, t: &'t TermIndex) -> Option<&'t pernix_orca::Terminal> {
        self.incarnation
            .as_deref()
            .and_then(|i| t.incarnation_row(i))
    }

    fn found(&self) -> Found {
        Found::Help {
            handle: self.handle,
            chat: ChatId::parse(&self.owner).ok(),
        }
    }
}

impl Help {
    /// Reads the list. Missing: empty. Damaged: moved aside, empty, and `damaged` says so. A
    /// damaged file that can't be moved aside is never written over.
    pub fn load(data: &DataDir, now: Millis) -> Help {
        let (list, damaged, writable) = match read(data, now) {
            Read::List(t) => (t, false, true),
            Read::Damaged { kept } => (Terminals::default(), true, kept),
        };
        Help {
            state: Mutex::new(State {
                list,
                foremen: Vec::new(),
            }),
            damaged,
            data: writable.then(|| data.clone()),
            save_lock: Mutex::new(()),
        }
    }

    /// The list could not be read at start. The help lane acts on it (design "Error handling").
    pub fn damaged(&self) -> bool {
        self.damaged
    }

    /// No help terminal and no run of Help: every caller is treated as without Help.
    pub fn is_empty(&self) -> bool {
        let s = lock(&self.state);
        s.list.terminals.is_empty() && s.list.runs.is_empty()
    }

    /// Writes the list, one line on a failure; memory keeps it.
    pub fn save(&self) {
        let Some(data) = &self.data else { return };
        let _save = lock(&self.save_lock);
        let text = to_json(&lock(&self.state).list).to_string();
        let done =
            fs::create_dir_all(data.0.join("help")).and_then(|()| write_atomic(data, FILE, &text));
        if let Err(e) = done {
            eprintln!(
                "pernixd: help terminals {}: {e}",
                data.0.join(FILE).display()
            );
        }
    }

    /// Takes one Orca view in: runs of Help, new handles, then terminals that are gone. `true`
    /// when the list changed: the caller saves it.
    pub fn fold(&self, p: &Published) -> bool {
        let t = &*p.terms;
        let (runs, workers) = (&p.snap.runs, &p.snap.workers.rows);
        let mut s = lock(&self.state);
        let list = &mut s.list;
        if list.terminals.is_empty() && list.runs.is_empty() || !up(&p.state) {
            return false;
        }
        let before = list.clone();
        // A view from before the first read has no rows: an empty section says nothing.
        if !runs.rows.is_empty() && !runs.partial.is_some_and(|c| c.cut()) {
            list.runs.retain(|r| runs.rows.iter().any(|x| x.id == *r));
            let Terminals { runs, workers, .. } = &mut *list;
            workers.retain(|m| runs.contains(&m.run));
        }
        // Workers of a run may coordinate runs of their own, so until nothing is added.
        loop {
            enrol(list, workers, t);
            let n = list.runs.len();
            for r in runs.rows.iter() {
                let Some(c) = r.coordinator_handle.as_deref() else {
                    continue;
                };
                let ours = Handle::new(c)
                    .is_some_and(|h| list.terminals.iter().any(|e| e.is(h, t)))
                    || works(
                        incarnation(c, list, t, p.terms.ids()).as_deref(),
                        c,
                        list,
                        workers,
                        t,
                    );
                if ours && !list.runs.contains(&r.id) {
                    list.runs.push(r.id.clone());
                }
            }
            if list.runs.len() == n {
                break;
            }
        }
        for e in &mut list.terminals {
            if let Some(h) = e.row(t).and_then(|r| Handle::new(&r.handle))
                && !e.names(h.as_str())
            {
                e.later.push(h);
            }
        }
        // shortcut: entries come only from the file, so every read is newer than they are. Once
        // the service adds entries, a read from before the terminal opened must not remove them.
        let socket = p.paths.contains(&(Sections::TERMINALS, ReadPath::Socket));
        if socket && !p.snap.terminals.rows.is_empty() && !cut(&p.snap) {
            list.terminals.retain(|e| match &e.incarnation {
                Some(i) => p.snap.terminals.rows.iter().any(|r| {
                    r.incarnation.as_ref() == Some(i)
                        || r.incarnation.is_none() && e.names(&r.handle)
                }),
                None => p.snap.terminals.rows.iter().any(|r| e.names(&r.handle)),
            });
            list.workers.retain(|m| {
                p.snap.terminals.rows.iter().any(|r| {
                    r.incarnation.as_ref() == Some(&m.incarnation)
                        || r.incarnation.is_none() && m.names(&r.handle)
                })
            });
        }
        *list != before
    }

    /// Steps 3 and 4 of design section 2. `None`: Help has nothing to do with the caller.
    /// The list and the process chain are local, so this holds while Orca is down (R6.6).
    pub fn find(&self, o: &Origin<'_>, p: &Published, ids: &Identities) -> Option<Found> {
        let list = lock(&self.state).list.clone();
        let t = &*p.terms;
        let in_help = |e: &&Entry| o.procs.iter().any(|x| e.procs.contains(x));
        if let Some(e) = list.terminals.iter().find(in_help) {
            return Some(e.found());
        }
        // Certain matches over all entries first. The outermost process, then the claim: a help
        // agent sets what it claims and starts, not what it was started with (R6.3).
        let claimed = o.claim.map(|c| c.handle);
        let mut certain = o.handles.iter().rev().chain(&claimed);
        if let Some(e) = certain.find_map(|h| list.terminals.iter().find(|e| e.is(*h, t))) {
            return Some(e.found());
        }
        let pane = o.claim.map(|c| &*c.pane);
        let mut unclear = None;
        for e in &list.terminals {
            let own = e.incarnation.as_deref();
            // The terminal that now has the handle or the pane of this one.
            let by_handle = o.named().find(|h| e.names(h.as_str()));
            let by_pane = pane.filter(|x| e.pane.as_deref() == Some(x));
            let other = match (by_handle, by_pane) {
                (Some(h), _) => t.row(h.as_str()),
                (None, Some(x)) => match t.pane_row(x).ok().flatten() {
                    Some(r) if r.incarnation.is_some() && r.incarnation.as_deref() != own => {
                        Some(r)
                    }
                    _ => return Some(e.found()),
                },
                (None, None) => continue,
            };
            let known = other
                .and_then(|r| r.incarnation.as_deref())
                .is_some_and(|i| o.procs.iter().any(|x| ids.ran(*x, i)));
            if !known {
                unclear.get_or_insert(Found::Unclear { handle: e.handle });
            }
        }
        if unclear.is_some() {
            return unclear;
        }
        let workers = &p.snap.workers.rows;
        // Its process first: its handle may name another terminal now.
        let ran = |m: &&Member| {
            let seen = |x| m.procs.contains(x) || ids.ran(*x, &m.incarnation);
            o.procs.iter().any(seen)
        };
        let known = list.workers.iter().filter(ran).find_map(|m| {
            let h = *m.handles.first()?;
            works(Some(&m.incarnation), h.as_str(), &list, workers, t).then_some(h)
        });
        known
            .or_else(|| {
                o.named().find(|h| {
                    let i = incarnation(h.as_str(), &list, t, ids);
                    works(i.as_deref(), h.as_str(), &list, workers, t)
                })
            })
            .map(|handle| Found::Worker { handle })
    }

    /// Keeps the agent process of a help terminal or of a worker of Help while its handle is
    /// beyond doubt. `true` when it is new: the caller saves.
    pub fn saw(&self, h: Handle, proc: Proc, t: &TermIndex) -> bool {
        let mut s = lock(&self.state);
        let Terminals {
            terminals, workers, ..
        } = &mut s.list;
        let sure =
            |i: Option<&str>| i.is_some_and(|i| t.incarnation_row(i).is_some()) && !taken(h, i, t);
        let entries = terminals
            .iter_mut()
            .filter(|e| e.names(h.as_str()) && sure(e.incarnation.as_deref()))
            .map(|e| &mut e.procs);
        let members = workers
            .iter_mut()
            .filter(|m| m.names(h.as_str()) && sure(Some(&m.incarnation)))
            .map(|m| &mut m.procs);
        let mut new = false;
        for procs in entries.chain(members) {
            if !procs.contains(&proc) {
                procs.push(proc);
                new = true;
            }
        }
        new
    }

    /// Whether `h` is a help terminal.
    pub fn has(&self, h: &str, t: &TermIndex) -> bool {
        Handle::new(h).is_some_and(|h| lock(&self.state).list.terminals.iter().any(|e| e.is(h, t)))
    }

    /// Whether `run` is a run that Help or one of its workers coordinates.
    pub fn owns_run(&self, run: &str) -> bool {
        lock(&self.state).list.runs.iter().any(|r| **r == *run)
    }

    /// Whether `h` counted as foreman before.
    pub fn foreman_known(&self, h: Handle) -> bool {
        lock(&self.state).foremen.contains(&h)
    }

    pub fn note_foreman(&self, h: Handle) {
        let mut s = lock(&self.state);
        if !s.foremen.contains(&h) {
            s.foremen.push(h);
        }
    }
}

/// Label of a file source (R9.2): the repo's name, `/`, the path in the repo. The deepest repo
/// wins. Else the whole path, also for a path with `..`.
pub fn label<'a>(path: &str, repos: impl Iterator<Item = (&'a str, &'a Path)>) -> Box<str> {
    let p = Path::new(path);
    if p.components().any(|c| c == Component::ParentDir) {
        return path.into();
    }
    repos
        .filter(|(name, root)| !name.is_empty() && p.starts_with(root))
        .max_by_key(|(_, root)| root.as_os_str().len())
        .map_or_else(
            || path.into(),
            |(name, root)| {
                let rest = p.strip_prefix(root).unwrap_or(p).to_string_lossy();
                format!("{name}/{rest}").into()
            },
        )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn label_table() {
        let all = [
            ("weather", Path::new("/p/weather")),
            ("maps", Path::new("/p/weather/lib/maps")),
        ];
        // (path, repos on the board, label)
        let cases = [
            (
                "/p/weather/docs/limits.md",
                &all[..],
                "weather/docs/limits.md",
            ),
            ("/p/weather/lib/maps/a.rs", &all[..], "maps/a.rs"),
            ("/p/weather2/a.md", &all[..], "/p/weather2/a.md"),
            ("/etc/hosts", &all[..], "/etc/hosts"),
            ("/p/weather/../x.md", &all[..], "/p/weather/../x.md"),
            (
                "/p/weather/docs/limits.md",
                &[],
                "/p/weather/docs/limits.md",
            ),
        ];
        for (path, repos, want) in cases {
            assert_eq!(&*label(path, repos.iter().copied()), want, "{path}");
        }
    }

    /// Terminal 2 now has the first handle and the pane of terminal 1, which lives on under
    /// another handle: its agent is found whatever the order of the entries, and whatever it claims.
    #[test]
    fn a_certain_match_wins_over_an_unclear_one() {
        use crate::verify::tests::{claim, published, term};

        let entry = |owner: &str, h: &str, i: &str, pane: &str| Entry {
            owner: owner.into(),
            handle: Handle::new(h).unwrap(),
            later: Vec::new(),
            incarnation: Some(i.into()),
            pane: Some(pane.into()),
            procs: Vec::new(),
            folders: Vec::new(),
            boot: "B".into(),
            at: Millis(0),
        };
        let one = entry("ch_0000000001", "term_a1", "inc-1", "t1:l1");
        let two = entry("ch_0000000002", "term_b2", "inc-2", "t2:l2");
        let row = |h: &str, pane: &str, i: &str| {
            let mut r = term(h, pane, None, "w");
            r.incarnation = Some(i.into());
            r
        };
        let rows = vec![
            row("term_c3", "t3:l3", "inc-1"),
            row("term_a1", "t1:l1", "inc-2"),
        ];
        let p = published(rows, &[], &[], ReadPath::Socket);
        let (a1, b2, c3) = (one.handle, two.handle, Handle::new("term_c3").unwrap());
        // (handles of the chain, nearest first; claimed handle and pane)
        let cases = [
            (vec![a1], "term_a1", "t1:l1"),
            (vec![b2], "term_b2", "t1:l1"),
            (vec![b2], "term_c3", "t3:l3"),
            (vec![c3, b2], "term_c3", "t3:l3"),
        ];
        for terminals in [vec![one.clone(), two.clone()], vec![two.clone(), one]] {
            let help = Help::default();
            lock(&help.state).list.terminals = terminals;
            for (handles, h, pane) in &cases {
                let c = claim(h, pane, "w");
                let o = Origin {
                    handles,
                    procs: &[],
                    claim: Some(&c),
                };
                let found = help.find(&o, &p, &Identities::default());
                assert_eq!(found, Some(two.found()), "{handles:?} {h} {pane}");
            }
        }
    }

    #[test]
    fn list_round_trip_and_damage() {
        let dir = crate::testutil::Scratch::new("help");
        let data = DataDir(dir.to_path_buf());
        assert!(Help::load(&data, Millis(1)).is_empty());
        let text = r#"{"v":1,"terminals":[{"for":"ch_0a1b2c3d4e","handle":"term_a","later":["term_b"],"incarnation":"inc-1","pane":"t1:l1","procs":[[4711,1798800000]],"folders":["/p/a"],"boot":"5F2C","at":5}],"starting":[{"for":"setup","before":["term_c"],"at":6}],"runs":["run_9"],"workers":[{"run":"run_9","incarnation":"inc-4","handles":["term_d"],"procs":[[4712,1798800001]]}]}"#;
        fs::create_dir(data.0.join("help")).unwrap();
        fs::write(data.0.join(FILE), text).unwrap();
        let help = Help::load(&data, Millis(1));
        assert!(!help.is_empty() && !help.damaged());
        help.save();
        let back: Value = serde_json::from_slice(&fs::read(data.0.join(FILE)).unwrap()).unwrap();
        assert_eq!(back, serde_json::from_str::<Value>(text).unwrap());
        fs::write(data.0.join(FILE), "{").unwrap();
        let bad = Help::load(&data, Millis(7));
        assert!(bad.is_empty() && bad.damaged());
        let copy = data.0.join("help/terminals.json.bad-7");
        assert_eq!(fs::read(copy).unwrap(), b"{");
        // The copy can't be made (a folder with a file has its name): nothing writes over the list.
        fs::write(data.0.join(FILE), "{").unwrap();
        fs::create_dir_all(data.0.join("help/terminals.json.bad-8/x")).unwrap();
        Help::load(&data, Millis(8)).save();
        assert_eq!(fs::read(data.0.join(FILE)).unwrap(), b"{");
    }
}
