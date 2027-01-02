//! Help terminals (Help chats 1, design section 2): which Orca terminals belong to Help, kept in
//! `<data>/help/terminals.json`, who a caller from one of them is, and the label of a file source.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::{fs, io};

use pernix_model::chat::{ChatId, HelpState, HelpView, NoAnswerReason};
use pernix_model::wire::WaitKind;
use pernix_model::{Handle, Millis, RoleAgent};
use pernix_orca::{Agent, Path as ReadPath, Sections, Worker};
use serde_json::{Value, json};

use crate::core::DataDir;
use crate::identity::{Identities, Proc};
use crate::orca::{NEVER, Published, up};
use crate::pause::agent_row;
use crate::roots::write_atomic;
use crate::verify::{Claim, TermIndex, cut};
use crate::waits::wait_kind;
use crate::watch::over;

/// The list, relative to the data dir.
pub const FILE: &str = "help/terminals.json";

/// State of the setup, relative to the data dir.
pub const SETUP_FILE: &str = "help/setup.json";
/// Owner of the terminal of setup.
pub const SETUP: &str = "setup";
/// Help terminals that may be open at once, those being started and the one of setup included.
pub const MAX_TERMINALS: usize = 3;
/// A terminal without a running turn is closed after this time.
pub const IDLE_MS: u64 = 15 * 60_000;
/// Most bytes of earlier messages typed into a new terminal.
pub const REPLAY_MAX: usize = 64 << 10;

/// One thing for the help lane to do in Orca, decided under the core lock and done off it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HelpJob {
    /// Make the help folder and its entry in Orca.
    Setup {
        agent: RoleAgent,
    },
    /// Open a terminal for `owner` (a chat id or `setup`).
    Start {
        owner: Box<str>,
        agent: RoleAgent,
        /// Folders Antigravity may read; empty for the others.
        folders: Vec<PathBuf>,
    },
    /// Type question `n` of `chat`. Its turn already holds `sent`.
    Type {
        chat: ChatId,
        n: u32,
        handle: Handle,
        text: Box<str>,
    },
    /// Press Escape `times` times.
    Escape {
        handle: Handle,
        times: u8,
    },
    Close {
        handle: Handle,
    },
}

/// How a job ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HelpResult {
    /// The entry of the folder in Orca, or why there is none.
    Setup(Result<Box<str>, Box<str>>),
    Started {
        owner: Box<str>,
        result: Result<Handle, StartFail>,
    },
    Typed {
        chat: ChatId,
        n: u32,
        result: Typed,
    },
    Escaped {
        handle: Handle,
    },
    /// `ok`: Orca closed it.
    Closed {
        handle: Handle,
        ok: bool,
    },
}

/// Why no terminal is known after a start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartFail {
    /// The agent is known to be missing or signed out: nothing was started.
    Missing,
    SignedOut,
    /// Orca could not be reached.
    Unreachable,
    /// Orca doesn't know the help folder.
    Folder,
    /// Definitely not opened.
    Failed,
    /// No clear answer: a terminal may be open. The next list tells.
    Unclear,
}

/// What is known about a typed question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Done,
    /// Definitely not typed.
    Failed,
    /// No clear answer: it counts as typed and is never typed again (R9.6).
    Unclear,
}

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
    /// Boot id of the computer when the list was last in use: process start times can repeat
    /// after another boot.
    pub boot: Option<Box<str>>,
    /// The list before this one could not be read. Until the second complete Orca list the terminals
    /// in the help folder are not known; kept on disk, so it holds over another restart too.
    pub damaged: bool,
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
        boot: v.get("boot").and_then(text),
        damaged: v.get("damaged").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn to_json(t: &Terminals) -> Value {
    let handles = |hs: &[Handle]| hs.iter().map(|h| json!(h.as_str())).collect::<Vec<_>>();
    let procs = |ps: &[Proc]| {
        ps.iter()
            .map(|p| json!([p.pid, p.start]))
            .collect::<Vec<_>>()
    };
    let mut v = json!({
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
    });
    if let Some(b) = &t.boot {
        v["boot"] = json!(b);
    }
    if t.damaged {
        v["damaged"] = json!(true);
    }
    v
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
    /// Per terminal opened or listed since the start: monotonic ms of its opening or of the
    /// newest view that listed it. An older view says nothing about it.
    seen: HashMap<Handle, u64>,
    /// Entries a list no longer had, until the lane took note of them.
    gone: Vec<Entry>,
}

/// The help terminals of this service.
#[derive(Debug, Default)]
pub struct Help {
    state: Mutex<State>,
    /// The help folder, once the service named it.
    folder: OnceLock<PathBuf>,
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
        // Without an incarnation the handle may name another terminal now: `works` matches such a
        // row live, it is not kept.
        let Some(i) = w
            .incarnation
            .as_deref()
            .filter(|i| t.incarnation_row(i).is_some())
        else {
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
    pub fn names(&self, h: &str) -> bool {
        self.handle.as_str() == h || self.later.iter().any(|l| l.as_str() == h)
    }

    /// Whether `h` is this terminal's now.
    fn is(&self, h: Handle, t: &TermIndex) -> bool {
        self.names(h.as_str()) && !taken(h, self.incarnation.as_deref(), t)
            || self.row(t).is_some_and(|r| r.handle.as_ref() == h.as_str())
    }

    /// Whether the terminal list of `p` holds this terminal.
    pub fn listed(&self, p: &Published) -> bool {
        p.snap
            .terminals
            .rows
            .iter()
            .any(|r| match &self.incarnation {
                Some(i) if r.incarnation.is_some() => r.incarnation.as_ref() == Some(i),
                _ => self.names(&r.handle),
            })
    }

    /// Its row now: by incarnation, else by a handle that is still its own.
    pub fn now<'t>(&self, t: &'t TermIndex) -> Option<&'t pernix_orca::Terminal> {
        self.row(t).or_else(|| {
            let hs = std::iter::once(&self.handle).chain(&self.later);
            let mine = |h: &&Handle| !taken(**h, self.incarnation.as_deref(), t);
            hs.filter(mine).find_map(|h| t.row(h.as_str()))
        })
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
    /// Reads the list. Missing: empty. Damaged: moved aside, and a new list says `damaged`. A
    /// damaged file that can't be moved aside is never written over.
    pub fn load(data: &DataDir, now: Millis) -> Help {
        let (list, writable) = match read(data, now) {
            Read::List(t) => (t, true),
            Read::Damaged { kept } => {
                let list = Terminals {
                    damaged: true,
                    ..Terminals::default()
                };
                (list, kept)
            }
        };
        let damaged = list.damaged;
        let help = Help {
            state: Mutex::new(State {
                list,
                ..State::default()
            }),
            folder: OnceLock::new(),
            data: writable.then(|| data.clone()),
            save_lock: Mutex::new(()),
        };
        if damaged && writable {
            help.save();
        }
        help
    }

    /// Names the help folder, before the first request is answered.
    pub fn set_folder(&self, folder: PathBuf) {
        let _ = self.folder.set(folder);
    }

    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.get().map(PathBuf::as_path)
    }

    /// The list could not be read, and no two complete Orca lists were looked at since (design
    /// "Error handling").
    pub fn damaged(&self) -> bool {
        lock(&self.state).list.damaged
    }

    /// The terminals in the help folder are recorded; the caller saves.
    pub(crate) fn repaired(&self) {
        lock(&self.state).list.damaged = false;
    }

    /// No help terminal and no run of Help: every caller is treated as without Help.
    pub fn is_empty(&self) -> bool {
        let list = &lock(&self.state).list;
        list.terminals.is_empty() && list.runs.is_empty() && !list.damaged
    }

    /// While the list is damaged: an agent in the help folder is Help, and a terminal Orca has not
    /// shown yet may be one.
    fn suspect(&self, o: &Origin<'_>, p: &Published) -> Option<Found> {
        let folder = spellings(self.folder.get()?);
        let snap = &p.snap;
        let look = |h: Handle| {
            let unclear = Some(Found::Unclear { handle: h });
            let Some(r) = p.terms.row(h.as_str()) else {
                return unclear;
            };
            let mut places = snap.worktrees.rows.iter();
            let Some(w) = places.find(|w| w.id == r.worktree_id) else {
                // Missing in a complete read: it is not the help folder.
                return unclear.filter(|_| all_read(p).is_none());
            };
            if !folder.iter().any(|f| f == Path::new(&*w.path)) {
                return None;
            }
            if r.agent_identity.is_some() || agent_row(p, r).is_some() {
                return Some(Found::Help {
                    handle: h,
                    chat: None,
                });
            }
            unclear.filter(|_| read_at(p, Sections::AGENTS).is_none())
        };
        let found: Vec<Found> = o.named().filter_map(look).collect();
        let sure = found.iter().find(|f| matches!(f, Found::Help { .. }));
        sure.or_else(|| found.first()).copied()
    }

    /// Writes the list, one line on a failure; memory keeps it. `false`: it is not on disk.
    pub fn save(&self) -> bool {
        let Some(data) = &self.data else { return false };
        let _save = lock(&self.save_lock);
        let text = to_json(&lock(&self.state).list).to_string();
        let done =
            fs::create_dir_all(data.0.join("help")).and_then(|()| write_atomic(data, FILE, &text));
        if let Err(e) = &done {
            eprintln!(
                "pernixd: help terminals {}: {e}",
                data.0.join(FILE).display()
            );
        }
        done.is_ok()
    }

    /// Takes the boot id of the computer: terminals and processes of another boot are gone, and
    /// their numbers can name others now. Returns the entries that went.
    pub fn booted(&self, boot: &str) -> Vec<Entry> {
        let mut s = lock(&self.state);
        let list = &mut s.list;
        if list.boot.as_deref() == Some(boot) {
            return Vec::new();
        }
        // A file without a boot id of its own is of this boot when its entries are.
        let other = list.boot.is_some() || list.terminals.iter().any(|e| *e.boot != *boot);
        list.boot = Some(boot.into());
        if other {
            list.workers.iter_mut().for_each(|m| m.procs.clear());
            list.starting.clear();
        }
        let (kept, gone) = std::mem::take(&mut list.terminals)
            .into_iter()
            .partition(|e| *e.boot == *boot);
        list.terminals = kept;
        gone
    }

    /// The entries a list no longer had since the last call.
    pub fn take_gone(&self) -> Vec<Entry> {
        std::mem::take(&mut lock(&self.state).gone)
    }

    /// The help terminals that are open.
    pub fn entries(&self) -> Vec<Entry> {
        lock(&self.state).list.terminals.clone()
    }

    /// The terminals being started.
    pub fn starting(&self) -> Vec<Starting> {
        lock(&self.state).list.starting.clone()
    }

    /// Notes a terminal about to be created. `false`: not on disk, so it must not be created.
    pub fn mark(&self, m: Starting) -> bool {
        let owner = m.owner.clone();
        {
            let list = &mut lock(&self.state).list;
            list.starting.retain(|x| x.owner != owner);
            list.starting.push(m);
        }
        let saved = self.save();
        if !saved {
            self.unmark(&owner);
        }
        saved
    }

    /// Drops the mark of `owner`; the caller saves.
    pub fn unmark(&self, owner: &str) {
        lock(&self.state)
            .list
            .starting
            .retain(|m| *m.owner != *owner);
    }

    /// Records a created terminal in place of its mark. `opened`: monotonic ms, older views don't
    /// know it. `false`: not on disk, so it gets no question and is closed.
    pub fn open(&self, e: Entry, opened: u64) -> bool {
        {
            let mut s = lock(&self.state);
            s.seen.insert(e.handle, opened);
            s.list.starting.retain(|m| m.owner != e.owner);
            s.list.terminals.push(e);
        }
        self.save()
    }

    /// Setup is over or runs anew: what it opened so far is no longer its terminal, also after a
    /// restart. The caller saves.
    pub(crate) fn retire(&self, h: Handle) {
        let mut s = lock(&self.state);
        let mut all = s.list.terminals.iter_mut();
        if let Some(e) = all.find(|e| e.handle == h) {
            e.owner = RETIRED.into();
        }
    }

    /// Drops the entry of a terminal that is closed or gone; the caller saves.
    pub fn drop_entry(&self, h: Handle) {
        let mut s = lock(&self.state);
        s.list.terminals.retain(|e| e.handle != h);
        s.seen.remove(&h);
    }

    /// Takes one Orca view in: runs of Help, new handles, then terminals that are gone. `true`
    /// when the list changed: the caller saves it.
    pub fn fold(&self, p: &Published) -> bool {
        let t = &*p.terms;
        let (runs, workers) = (&p.snap.runs, &p.snap.workers.rows);
        let mut s = lock(&self.state);
        let State {
            list, seen, gone, ..
        } = &mut *s;
        if list.terminals.is_empty() && list.runs.is_empty() || !up(&p.state) {
            return false;
        }
        let before = list.clone();
        // When its terminals were read: a publish for another section is newer than its rows here.
        let read = read_at(p, Sections::TERMINALS).unwrap_or(0);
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
            // The first view that lists a new terminal names its incarnation and pane.
            if e.incarnation.is_none()
                && read > seen.get(&e.handle).copied().unwrap_or(0)
                && let Some(r) = t.row(e.handle.as_str())
            {
                e.incarnation.clone_from(&r.incarnation);
                e.pane = Some(r.pane_key.clone());
            }
            if let Some(h) = e.row(t).and_then(|r| Handle::new(&r.handle))
                && !e.names(h.as_str())
            {
                e.later.push(h);
            }
        }
        let socket = p.paths.contains(&(Sections::TERMINALS, ReadPath::Socket));
        if socket && !p.snap.terminals.rows.is_empty() && !cut(&p.snap) {
            list.terminals.retain(|e| {
                let listed = e.listed(p);
                let at = seen.get(&e.handle).copied().unwrap_or(0);
                if listed {
                    seen.insert(e.handle, at.max(read));
                }
                let keep = listed || read <= at;
                if !keep {
                    gone.push(e.clone());
                }
                keep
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
        if list.damaged
            && let Some(f) = self.suspect(o, p)
        {
            return Some(f);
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

/// `text` without control characters except line end and tab.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// What is typed for question `n`. The first line is fixed, so the text never begins with `/` or
/// `!`. `earlier`: the messages before it, newest first, for a terminal that doesn't know them;
/// the newest up to `REPLAY_MAX` are typed, older ones are named by the command that reads them.
pub fn typed_text<'a>(
    chat: ChatId,
    n: u32,
    question: &str,
    earlier: impl Iterator<Item = (&'a str, &'a str)>,
) -> Box<str> {
    let mut parts = Vec::new();
    let (mut size, mut more) = (0, false);
    for (who, text) in earlier {
        let part = format!("{who}: {}\n\n", clean(text));
        size += part.len();
        if size > REPLAY_MAX {
            more = true;
            break;
        }
        parts.push(part);
    }
    let mut out = format!("Chat {chat}, question {n}.\n\n");
    if more {
        out.extend([
            "Older messages: pernix chat read ",
            &chat.to_string(),
            "\n\n",
        ]);
    }
    if !parts.is_empty() {
        out.push_str("Earlier messages, oldest first:\n\n");
        out.extend(parts.into_iter().rev());
        out.push_str("The question now:\n\n");
    }
    out.push_str(&clean(question));
    out.into()
}

/// Orca cuts the last message of an agent here, in characters.
pub(crate) const ORCA_MESSAGE_MAX: usize = 8000;

/// The sentence for the person about a question without an answer.
pub(crate) fn no_answer_text(agent: &str, reason: NoAnswerReason) -> Box<str> {
    use NoAnswerReason as R;
    let name = agent_name(agent);
    let mut text = match reason {
        R::AgentMissing => format!("{name} is not installed."),
        R::NotSignedIn => format!("{name} is not signed in."),
        R::CouldNotStart => format!("{name} could not start."),
        R::Ended => format!("{name} ended."),
        R::TerminalClosed => format!("The terminal of {name} was closed."),
        R::OrcaUnreachable => "Pernix can't reach Orca.".into(),
        R::ComputerRestarted => "The computer was restarted.".into(),
        R::NoText => format!("{name} ended its work without an answer."),
        R::HelpNotReady => "Help isn't ready.".into(),
    };
    if agent == "opencode" && matches!(reason, R::CouldNotStart | R::NoText) {
        text.push_str(" It may not be signed in. Open OpenCode once on the computer to check.");
    }
    text.into()
}

/// Display name of a Help agent.
pub(crate) fn agent_name(agent: &str) -> &str {
    match agent {
        "claude" => "Claude",
        "opencode" => "OpenCode",
        "antigravity" => "Antigravity",
        other => other,
    }
}

/// The sentence for the person while `agent` waits at the computer.
pub fn wait_text(agent: &str, kind: WaitKind) -> Box<str> {
    let name = agent_name(agent);
    match kind {
        WaitKind::Trust => format!(
            "{name} asks once whether it may work in this folder. Choose Yes at the computer."
        ),
        WaitKind::Permission => {
            format!("{name} asks for a permission. Answer it at the computer.")
        }
        WaitKind::SignIn => format!("{name} needs you to sign in. Sign in at the computer."),
        WaitKind::Other => {
            format!("{name} waits for an answer. Look at its terminal at the computer.")
        }
    }
    .into()
}

/// `setup.json`. `state` is one of the four stored ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupFile {
    pub state: HelpState,
    pub agent: Option<RoleAgent>,
    pub reason: Option<Box<str>>,
    /// Orca's id of the folder's entry.
    pub repo: Option<Box<str>>,
    /// Starts of the agent in this run of setup, counted before each.
    pub tries: u32,
}

impl SetupFile {
    pub fn none(reason: Option<&str>) -> SetupFile {
        SetupFile {
            state: HelpState::NotSetUp,
            agent: None,
            reason: reason.map(Into::into),
            repo: None,
            tries: 0,
        }
    }

    /// Missing: not set up. Damaged: the same with a reason; the file stays until the next change.
    pub fn load(data: &DataDir) -> SetupFile {
        use HelpState::{NotSetUp, Ready, Starting, Waiting};
        let path = data.0.join(SETUP_FILE);
        match fs::read(&path).map(|b| SetupFile::parse(&b)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => SetupFile::none(None),
            Ok(Some(f)) if matches!(f.state, NotSetUp | Starting | Waiting | Ready) => f,
            _ => {
                eprintln!("pernixd: help setup {}: can't be read", path.display());
                SetupFile::none(Some("The state of the setup could not be read."))
            }
        }
    }

    fn parse(b: &[u8]) -> Option<SetupFile> {
        let v: Value = serde_json::from_slice(b).ok()?;
        if v.get("v")?.as_u64()? != 1 {
            return None;
        }
        Some(SetupFile {
            state: serde_json::from_value(v.get("state")?.clone()).ok()?,
            agent: serde_json::from_value(v.get("agent")?.clone()).ok()?,
            reason: v.get("reason").and_then(text),
            repo: v.get("repo").and_then(text),
            tries: u32::try_from(v.get("tries")?.as_u64()?).ok()?,
        })
    }

    pub fn save(&self, data: &DataDir) -> io::Result<()> {
        fs::create_dir_all(data.0.join("help"))?;
        let v = json!({
            "v": 1,
            "state": self.state,
            "agent": self.agent,
            "reason": self.reason,
            "repo": self.repo,
            "tries": self.tries,
        });
        write_atomic(data, SETUP_FILE, &v.to_string())
    }

    /// A setup runs.
    pub fn runs(&self) -> bool {
        matches!(self.state, HelpState::Starting | HelpState::Waiting)
    }
}

/// Owner of a terminal that a start without a clear end may have left in the help folder. It counts
/// as Help, and is closed once an agent shows in it.
pub(crate) const ORPHAN: &str = "orphan";
/// Owner of a terminal found in the help folder after the list was damaged. It counts as Help, takes
/// no place and is never closed by the service.
pub(crate) const UNKNOWN: &str = "unknown";
/// Owner of a terminal of a setup that is over. It counts as Help until the service closed it.
pub(crate) const RETIRED: &str = "retired";

/// What a folder or start job is for. Its result changes nothing newer.
#[derive(Clone, Debug)]
pub(crate) struct StartOf {
    /// The question, or the run of setup.
    pub n: u32,
    pub agent: RoleAgent,
    /// The folders the agent is told.
    pub folders: Vec<PathBuf>,
}

/// What a call about help terminals knows besides the core.
#[derive(Clone, Copy, Debug)]
pub struct HelpCtx<'a> {
    pub p: &'a Published,
    /// Boot id of the computer.
    pub boot: &'a str,
    pub folder: &'a Path,
}

/// Two reads that began after a moment: one may have been under way then.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TwoReads {
    after: u64,
    last: Option<u64>,
}

impl TwoReads {
    pub(crate) fn since(after: u64) -> TwoReads {
        TwoReads { after, last: None }
    }

    /// Takes the time of the newest read; `true` at the second one.
    pub(crate) fn saw(&mut self, at: u64) -> bool {
        let first = *self.last.get_or_insert(at);
        if first <= self.after {
            self.last = (at > self.after).then_some(at);
            return false;
        }
        at > first
    }
}

/// A stop on its way to the agent (R10.1, R10.2).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Stop {
    Close,
    Escape,
    /// The Escape job is under way.
    Pressing,
    /// Escape is pressed: the agent must be idle in one of the next two reads.
    Pressed(TwoReads),
}

/// What memory knows of one open terminal.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Term {
    /// The question that is being typed.
    pub typing: Option<u32>,
    pub close: bool,
    /// Close was asked for and failed at this time: asked again after a newer list.
    pub closing: Option<u64>,
    /// Opened since the service started.
    pub new: bool,
    /// The agent was seen in it since the service started.
    pub agent: bool,
    /// Agent reads without it after that.
    pub left: Option<TwoReads>,
    /// Its handle at the last look; `None` before the first.
    pub handle: Option<Handle>,
    /// The question whose attempt is counted already (R2.8).
    pub attempt: Option<u32>,
    pub idle_since: Option<u64>,
    /// The question, already typed, the agent was seen busy with.
    pub worked: Option<u32>,
    /// After the typing: the agent must begin.
    pub begin: Option<TwoReads>,
    /// Lists without it.
    pub missing: Option<TwoReads>,
}

/// Memory of the help lane, under the core lock.
#[derive(Debug)]
pub(crate) struct Lane {
    pub setup: SetupFile,
    /// `setup` is not on disk.
    pub unsaved: bool,
    /// What the agent of setup waits for; unknown after a restart.
    pub wait: Option<WaitKind>,
    /// Current handle of the terminal of setup.
    pub terminal: Option<Handle>,
    /// Number of the setup since the service started.
    pub run: u32,
    /// The folder and its entry are made in this run.
    pub folder: bool,
    /// Setup ended or begins anew: the terminal it had is closed.
    pub retired: bool,
    /// Setup or start jobs under way, by owner.
    pub jobs: HashMap<Box<str>, StartOf>,
    /// Starts without a clear answer, by owner, with the time of the answer.
    pub unclear: HashMap<Box<str>, (u64, StartOf)>,
    pub terms: HashMap<Handle, Term>,
    pub stops: HashMap<ChatId, Stop>,
    /// The first complete list after the start was looked at.
    pub swept: bool,
    /// When that one was read, while the list is damaged: a later one ends the damage.
    pub first_read: Option<u64>,
    /// Reads without any terminal while one should be there.
    pub empty: Option<TwoReads>,
}

impl Lane {
    pub(crate) fn load(data: &DataDir) -> Lane {
        Lane {
            setup: SetupFile::load(data),
            unsaved: false,
            wait: None,
            terminal: None,
            run: 0,
            folder: false,
            retired: false,
            jobs: HashMap::new(),
            unclear: HashMap::new(),
            terms: HashMap::new(),
            stops: HashMap::new(),
            swept: false,
            first_read: None,
            empty: None,
        }
    }

    pub(crate) fn view(&self) -> HelpView {
        let f = &self.setup;
        let agent = f.agent.as_ref().map(|a| a.agent);
        let name = agent
            .as_ref()
            .map_or("The agent", |a| agent_name(a.as_str()));
        let waiting = f.state == HelpState::Waiting;
        HelpView {
            state: f.state,
            agent,
            terminal: self.terminal.filter(|_| waiting),
            reason: f.reason.clone(),
            text: match f.state {
                HelpState::Starting => format!("{name} is starting.").into(),
                HelpState::Waiting => wait_text(
                    agent.as_ref().map_or("The agent", |a| a.as_str()),
                    self.wait.unwrap_or(WaitKind::Other),
                ),
                HelpState::Ready => "Help is ready.".into(),
                _ => "Set up Help.".into(),
            },
            agents: Vec::new(),
        }
    }
}

/// What the agent of a terminal does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doing {
    /// No agent row: it has not begun, or it ended.
    Nothing,
    Works,
    Asks(WaitKind),
    /// Idle, since this wall time when Orca says so.
    Idle(Option<Millis>),
}

pub(crate) fn doing(a: Option<&Agent>) -> Doing {
    let Some(a) = a else { return Doing::Nothing };
    if a.blocked == Some(true) {
        let permission = a.program_kind.as_deref() == Some("permission");
        let (source, reason) = (a.wait_source.as_deref(), a.wait_reason.as_deref());
        return Doing::Asks(wait_kind(source, reason, permission));
    }
    match &*a.state {
        "working" => Doing::Works,
        "waiting" | "blocked" => Doing::Asks(WaitKind::Other),
        _ => Doing::Idle(a.state_started_at.map(Millis)),
    }
}

/// Monotonic ms of the last good read of section `s`; `None` = never.
pub(crate) fn read_at(p: &Published, s: Sections) -> Option<u64> {
    let i = p.paths.iter().position(|(x, _)| *x == s)?;
    Some(p.fresh[i].load(Ordering::Acquire)).filter(|t| *t != NEVER)
}

/// When the oldest of the terminals, worktrees and agents was read; `None` while one of them was
/// never read or is cut.
pub(crate) fn all_read(p: &Published) -> Option<u64> {
    let whole = |c: Option<pernix_orca::Partial>| !c.is_some_and(|c| c.cut());
    if !complete(p) || !whole(p.snap.worktrees.partial) || !whole(p.snap.agents.partial) {
        return None;
    }
    let all = [Sections::TERMINALS, Sections::WORKTREES, Sections::AGENTS];
    all.into_iter().map(|s| read_at(p, s)).min().flatten()
}

/// Whether `p` holds a complete terminal list from Orca itself.
pub(crate) fn complete(p: &Published) -> bool {
    up(&p.state)
        && p.paths.contains(&(Sections::TERMINALS, ReadPath::Socket))
        && read_at(p, Sections::TERMINALS).is_some()
        && !cut(&p.snap)
}

/// The help folder as written and as resolved: Orca may list either. The folder need not exist.
pub fn spellings(folder: &Path) -> [PathBuf; 2] {
    let real = folder.ancestors().find_map(|a| {
        let rest = folder.strip_prefix(a).ok()?;
        Some(fs::canonicalize(a).ok()?.join(rest))
    });
    // Joining an empty rest adds a slash, which no comparison of paths sees.
    [folder.into(), real.unwrap_or_else(|| folder.into())]
}

/// The terminals in the help folder, each with whether an agent is listed in it.
pub(crate) fn in_folder(c: &HelpCtx<'_>) -> Vec<(Handle, bool)> {
    let snap = &c.p.snap;
    let folder = spellings(c.folder);
    let here = |id: &str| {
        let mut w = snap.worktrees.rows.iter();
        w.any(|w| *w.id == *id && folder.iter().any(|f| f == Path::new(&*w.path)))
    };
    let rows = snap.terminals.rows.iter();
    rows.filter(|r| here(&r.worktree_id))
        .filter_map(|r| {
            let agent = r.agent_identity.is_some() || agent_row(c.p, r).is_some();
            Some((Handle::new(&r.handle)?, agent))
        })
        .collect()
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
            // Also while the list is damaged, when an agent in the folder is Help of no chat.
            help.set_folder("/help".into());
            lock(&help.state).list.damaged = true;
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
        assert!(bad.damaged() && bad.entries().is_empty());
        // Another start before Orca was read still knows it.
        assert!(Help::load(&data, Millis(7)).damaged());
        let copy = data.0.join("help/terminals.json.bad-7");
        assert_eq!(fs::read(copy).unwrap(), b"{");
        // The copy can't be made (a folder with a file has its name): nothing writes over the list.
        fs::write(data.0.join(FILE), "{").unwrap();
        fs::create_dir_all(data.0.join("help/terminals.json.bad-8/x")).unwrap();
        Help::load(&data, Millis(8)).save();
        assert_eq!(fs::read(data.0.join(FILE)).unwrap(), b"{");
    }
}
