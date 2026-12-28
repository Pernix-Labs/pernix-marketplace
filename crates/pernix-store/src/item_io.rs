//! Item load (all files of one item dir) and save by snapshot diff (R2-R5, R7, R12, D6, D9).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use pernix_model::text::{
    check_body, check_branch, check_title, parse_agent_name, parse_machine_name, parse_model_name,
    parse_project_key, parse_repo_key,
};
use pernix_model::{
    Actor, ActorRef, Assignee, AttachmentId, ConsultLine, Dependency, DispatchId, DocKind, DocSet,
    ExpertAssignLine, GitSha, History, Id, IdError, Item, ItemId, ItemType, MachineName, Millis,
    NoteId, Op, Priority, QaState, ReviewState, Skips, Stage, StartBlockedLine, TextError, Thread,
    ThreadId, ThreadState,
};

use crate::attach::{self, io_err};
use crate::crash::{self, CrashPoint};
use crate::error::{Corruption, StoreError};
use crate::frontmatter::{self, FM_MAX, FmError, Reader, Value, Writer};
use crate::layout::{
    ACTORS, ASSIGNMENTS, ATTACHMENT_DIR, ATTACHMENTS, CONSULTATIONS, HISTORY, ITEM_EXPERTS,
    ITEM_MD, ITEM_STARTS, NOTES, QA, REVIEWS, SEAL, STATE_JSON, THREAD_DIR, TMP_PREFIX, media_ext,
};
use crate::lines::{self, ActorTable, NotesRec, ThreadRec};
use crate::seal;
use crate::text::{
    ActorText, LEGACY_ONE_OFF, OutcomeText, TimeText, category_name, doc_kind_name, effort_name,
    fnv1a, fnv1a_from, item_type_name, legacy_one_off, parse_category, parse_doc_kind,
    parse_effort, parse_item_type, parse_outcome, parse_priority, parse_size, parse_stage,
    parse_status, parse_time, parse_until, priority_name, size_name, stage_name, status_name,
    until_name,
};

type R<T> = Result<T, Corruption>;

/// Snapshot of one keyed record as last written: key, FNV-1a of its line (no LF), its `w`.
type Snap<K> = (K, u64, Millis);

/// What the store last wrote for one item: append-only line counts and snapshot hashes (D6).
#[derive(Clone, Debug, Default)]
pub struct Persisted {
    rev: u32,
    /// `None` = never written.
    wrote: Option<Millis>,
    /// `item.md` `machine` as last read or written (F3a).
    machine: Machine,
    /// FNV-1a of `item.md` and `state.json`; 0 = never written.
    unit: u64,
    state: u64,
    actors: usize,
    history: usize,
    attachments: usize,
    submissions: usize,
    assignments: Vec<Snap<DispatchId>>,
    reviews: Vec<Snap<u16>>,
    runs: Vec<Snap<AttachmentId>>,
    /// Hash 0 = deleted (a `del` line is the latest).
    notes: Vec<Snap<NoteId>>,
    threads: Vec<ThreadSnap>,
    /// FNV-1a of each `JSONL` file as last read or written; 0 = missing.
    jsonl: [u64; 10],
}

/// Append-only files with a hash in `Persisted::jsonl`, in slot order.
const JSONL: [&str; 10] = [
    ACTORS,
    ATTACHMENTS,
    ASSIGNMENTS,
    NOTES,
    REVIEWS,
    QA,
    HISTORY,
    CONSULTATIONS,
    ITEM_EXPERTS,
    ITEM_STARTS,
];

impl Persisted {
    fn h(&mut self, rel: &str) -> &mut u64 {
        let i = JSONL.iter().position(|j| *j == rel).expect("a JSONL file");
        &mut self.jsonl[i]
    }
}

/// `false` when a file the store wrote no longer has the bytes it wrote (a hand edit).
pub(crate) fn verify(dir: &Path, p: &Persisted) -> Result<bool, StoreError> {
    let mut chunk = [0u8; 8192];
    let fixed = JSONL.iter().zip(p.jsonl);
    for (rel, want) in fixed.chain([(&ITEM_MD, p.unit), (&STATE_JSON, p.state)]) {
        if file_hash(&dir.join(rel), &mut chunk)? != want {
            return Ok(false);
        }
    }
    for t in &p.threads {
        let path = dir.join(format!("{THREAD_DIR}/{}.jsonl", t.id));
        if file_hash(&path, &mut chunk)? != t.hash {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Streamed FNV-1a of the file at `path`; 0 when it does not exist.
fn file_hash(path: &Path, chunk: &mut [u8]) -> Result<u64, StoreError> {
    let mut f = match File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        r => r.map_err(io_err(path))?,
    };
    let mut h = fnv1a(&[]);
    loop {
        match io::Read::read(&mut f, chunk) {
            Ok(0) => return Ok(h),
            Ok(n) => h = fnv1a_from(h, &chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_err(path)(e)),
        }
    }
}

#[derive(Clone, Debug)]
struct ThreadSnap {
    id: ThreadId,
    posts: usize,
    /// Latest state line; `None` = only the implicit open state of the `open` line.
    state: Option<(u64, Millis)>,
    /// FNV-1a of the file; 0 = missing.
    hash: u64,
}

/// Machine name (DS11) whose `Debug` never shows the name (R5.8).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Machine(pub(crate) Option<MachineName>);

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Machine(..)"
        } else {
            "Machine(None)"
        })
    }
}

/// Files a save wrote (full paths), for `update-index`.
#[derive(Debug, Default)]
pub struct Touched {
    pub paths: Vec<PathBuf>,
}

// ---------------------------------------------------------------- item.md (R2)

/// Renders `item.md` with write revision `rev`, write time `wrote` and writer `machine`.
pub(crate) fn render_md(
    item: &Item,
    rev: u32,
    wrote: Millis,
    machine: Machine,
    out: &mut Vec<u8>,
) -> R<()> {
    let actor = |r: ActorRef| -> R<String> {
        Ok(match r {
            ActorRef::Human => "human".into(),
            ActorRef::System => "system".into(),
            ActorRef::Agent(i) => {
                let a = item.actors.get(usize::from(i)).ok_or(Corruption::Name)?;
                ActorText(&Actor::Agent(*a)).to_string()
            }
        })
    };
    let assignee = match item.assignee {
        Assignee::None => None,
        Assignee::Human => Some(actor(ActorRef::Human)?),
        Assignee::Agent(i) => Some(actor(ActorRef::Agent(i))?),
    };
    let created_by = actor(item.created_by)?;
    let mut w = Writer::new(out);
    w.tokens("id", &item.id.to_string());
    w.tokens("type", item_type_name(item.ty));
    w.tokens("status", status_name(item.status));
    w.tokens("statusSince", &TimeText(item.status_since).to_string());
    w.text("title", &item.title);
    w.tokens("project", item.project.as_str());
    w.tokens("repo", item.repo.as_str());
    if let Some(a) = &item.agent {
        w.tokens("agent", a.as_str());
    }
    if let Some(m) = &item.model {
        w.tokens("model", m.as_str());
    }
    if let Some(e) = &item.effort {
        w.tokens("effort", effort_name(e));
    }
    if let Some(a) = &assignee {
        w.tokens("assignee", a);
    }
    w.list(
        "blockedBy",
        item.deps.iter().map(|d| {
            format!(
                "{} {} {}",
                d.target,
                until_name(d.until),
                TimeText(d.added_at)
            )
        }),
    );
    w.list(
        "skips",
        Stage::ALL
            .into_iter()
            .filter(|s| item.skips.contains(*s))
            .map(stage_name),
    );
    if let Some(set) = item.auto_approve {
        w.list(
            "autoApprove",
            DocKind::ALL
                .into_iter()
                .filter(|d| set.contains(*d))
                .map(doc_kind_name),
        );
    }
    if let Some(b) = item.auto_merge {
        w.bool("autoMerge", b);
    }
    if let Some(b) = item.needs_qa {
        w.bool("needsQa", b);
    }
    if let Some(b) = &item.branch {
        w.tokens("branch", b);
    }
    if let Some(h) = &item.head {
        w.tokens("head", &h.to_string());
    }
    w.tokens("createdBy", &created_by);
    w.bool("humanGo", item.human_go);
    w.list("relatesTo", item.relates_to.iter().map(ToString::to_string));
    if let Some(o) = item.outcome {
        w.tokens("outcome", &OutcomeText(o).to_string());
    }
    w.int("rev", u64::from(rev));
    w.tokens("wrote", &TimeText(wrote).to_string());
    if let Some(m) = machine.0 {
        w.tokens("machine", m.as_str());
    }
    // After `machine`: an older pernixd reads the head in order and stops at the first unknown key.
    if let Some(p) = item.priority {
        w.tokens("priority", priority_name(p));
    }
    if let Some(s) = item.size {
        w.tokens("size", size_name(s));
    }
    if let Some(c) = item.category {
        w.tokens("category", category_name(c));
    }
    w.finish();
    out.extend_from_slice(item.description.as_bytes());
    Ok(())
}

/// Review 2 F2: `FrontmatterTooLarge` when the `item.md` head block would exceed what the
/// reader accepts. Rendered at the widest `rev`, so later bumps stay under the cap. A render
/// failure passes here and is reported by the save itself.
pub(crate) fn check_md(item: &Item, buf: &mut Vec<u8>) -> Result<(), StoreError> {
    buf.clear();
    let widest = Machine(parse_machine_name(&"m".repeat(64)).ok());
    let size = match render_md(item, u32::MAX, Millis(0), widest, buf) {
        Ok(()) => buf.len() - item.description.len(),
        Err(_) => 0,
    };
    if size > FM_MAX {
        return Err(StoreError::FrontmatterTooLarge {
            item: item.id,
            limit: FM_MAX as u64,
            size: size as u64,
        });
    }
    Ok(())
}

/// Renders the LWW unit (D8): `item.md` into `md`, `state.json` into `state`.
#[allow(dead_code)] // shortcut: no caller, the planned merge-test reuse never landed; delete or use it when a caller arrives.
pub(crate) fn render_unit(
    item: &Item,
    rev: u32,
    wrote: Millis,
    machine: Machine,
    md: &mut Vec<u8>,
    state: &mut Vec<u8>,
) -> R<()> {
    render_md(item, rev, wrote, machine, md)?;
    lines::write_state(item, state)
}

type L<T> = Result<T, (u32, Corruption)>;

const fn fm(e: FmError) -> Corruption {
    Corruption::Frontmatter(e)
}

/// Parses `item.md` into an item with empty collections, plus `rev`, `wrote` and `machine`.
#[allow(clippy::too_many_lines)] // one arm per key
fn read_md(bytes: &[u8], actors: &mut ActorTable) -> L<(Item, u32, Millis, Machine)> {
    let (head, desc) = frontmatter::split(bytes).map_err(|(l, e)| (l, fm(e)))?;
    let close = u32::try_from(head.iter().filter(|&&b| b == b'\n').count()).unwrap_or(u32::MAX) + 2;
    let mut id = None;
    let mut ty = None;
    let mut legacy = false;
    let mut status = None;
    let mut since = None;
    let mut title = None;
    let mut project = None;
    let mut repo = None;
    let (mut agent, mut model, mut effort) = (None, None, None);
    let mut assignee = Assignee::None;
    let mut deps = None;
    let mut skips = None;
    let mut auto_approve = None;
    let mut auto_merge = None;
    let mut needs_qa = None;
    let (mut branch, mut sha) = (None, None);
    let mut created_by = None;
    let mut human_go = None;
    let mut relates_to = None;
    let mut outcome = None;
    let mut rev = None;
    let mut wrote = None;
    let mut machine = Machine(None);
    let (mut priority, mut size, mut category) = (None, None, None);
    for f in Reader::new(head) {
        let f = f.map_err(|(l, e)| (l, fm(e)))?;
        let at = |r: Corruption| (f.line, r);
        let list = || match f.value {
            Value::List(l) => Ok(l),
            _ => Err(at(fm(FmError::BadScalar))),
        };
        let s = f.value.as_str().unwrap_or_default();
        let time = |s: &str| parse_time(s).ok_or_else(|| at(Corruption::Time));
        let line = f.line;
        match f.key {
            "id" => id = Some(item_id(s).map_err(at)?),
            "type" => {
                legacy = s == LEGACY_ONE_OFF;
                ty = Some(name(line, parse_item_type(s))?);
            }
            "status" => status = Some(name(line, parse_status(s))?),
            "statusSince" => since = Some(time(s)?),
            "title" => {
                txt(line, check_title(s))?;
                title = Some(Box::<str>::from(s));
            }
            "project" => project = Some(txt(line, parse_project_key(s))?),
            "repo" => repo = Some(txt(line, parse_repo_key(s))?),
            "agent" => agent = Some(txt(line, parse_agent_name(s))?),
            "model" => model = Some(txt(line, parse_model_name(s))?),
            "effort" => effort = Some(name(line, parse_effort(s))?),
            "assignee" => {
                assignee = match actors.resolve(s).map_err(at)? {
                    ActorRef::Human => Assignee::Human,
                    ActorRef::Agent(i) => Assignee::Agent(i),
                    ActorRef::System => return Err(at(Corruption::Name)),
                };
            }
            "blockedBy" => {
                let mut v = Vec::new();
                for e in list()?.iter() {
                    let e = e.as_str().unwrap_or_default();
                    let mut p = e.split(' ');
                    let (Some(t), Some(u), Some(a), None) =
                        (p.next(), p.next(), p.next(), p.next())
                    else {
                        return Err(at(Corruption::Name));
                    };
                    v.push(Dependency {
                        target: item_id(t).map_err(at)?,
                        until: name(line, parse_until(u))?,
                        added_at: time(a)?,
                    });
                }
                deps = Some(v);
            }
            "skips" => {
                let mut v = Skips::NONE;
                for e in list()?.iter() {
                    v = v.with(name(line, parse_stage(e.as_str().unwrap_or_default()))?);
                }
                skips = Some(v);
            }
            "autoApprove" => {
                let mut v = DocSet::NONE;
                for e in list()?.iter() {
                    v = v.with(name(line, parse_doc_kind(e.as_str().unwrap_or_default()))?);
                }
                auto_approve = Some(v);
            }
            "autoMerge" => auto_merge = Some(s == "true"),
            "needsQa" => needs_qa = Some(s == "true"),
            "branch" => branch = Some(Box::<str>::from(txt(line, check_branch(s))?)),
            "head" => sha = Some(txt(line, GitSha::parse(s))?),
            "createdBy" => created_by = Some(actors.resolve(s).map_err(at)?),
            "humanGo" => human_go = Some(s == "true"),
            "relatesTo" => {
                let ids = list()?
                    .iter()
                    .map(|e| item_id(e.as_str().unwrap_or_default()));
                relates_to = Some(ids.collect::<R<Box<[_]>>>().map_err(at)?);
            }
            "outcome" => outcome = Some(name(line, parse_outcome(s))?),
            "rev" => rev = Some(s.parse::<u32>().map_err(|_| at(fm(FmError::BadScalar)))?),
            "wrote" => wrote = Some(time(s)?),
            "machine" => machine = Machine(Some(txt(line, parse_machine_name(s))?)),
            "priority" => priority = Some(name(line, parse_priority(s))?),
            "size" => size = Some(name(line, parse_size(s))?),
            "category" => category = Some(name(line, parse_category(s))?),
            _ => return Err(at(fm(FmError::UnknownKey))),
        }
    }
    let desc = core::str::from_utf8(desc).map_err(|_| (close + 1, fm(FmError::BadByte)))?;
    check_body(desc).map_err(|e| (close + 1, Corruption::Value(e)))?;
    let missing = (close, fm(FmError::MissingKey));
    let (status, skips) = (status.ok_or(missing)?, skips.ok_or(missing)?);
    let mut ty = ty.ok_or(missing)?;
    if legacy {
        (ty, needs_qa) = legacy_one_off(skips, status);
    }
    let item = Item {
        id: id.ok_or(missing)?,
        ty,
        status,
        status_since: since.ok_or(missing)?,
        title: title.ok_or(missing)?,
        description: desc.into(),
        project: project.ok_or(missing)?,
        repo: repo.ok_or(missing)?,
        agent,
        model,
        effort,
        priority,
        size,
        category,
        assignee,
        deps: deps.ok_or(missing)?,
        skips,
        auto_approve,
        auto_merge,
        needs_qa,
        spike: None,
        docs: None,
        branch,
        head: sha,
        review: ReviewState::default(),
        qa: QaState::default(),
        pr: None,
        assignments: Vec::new(),
        attachments: Vec::new(),
        threads: Vec::new(),
        notes: Vec::new(),
        submissions: Vec::new(),
        actors: Vec::new(),
        created_by: created_by.ok_or(missing)?,
        human_go: human_go.ok_or(missing)?,
        relates_to: relates_to.ok_or(missing)?,
        outcome,
        history: History::default(),
        start_request: None,
        dag: None,
    };
    Ok((item, rev.ok_or(missing)?, wrote.ok_or(missing)?, machine))
}

fn name<T>(line: u32, v: Option<T>) -> L<T> {
    v.ok_or((line, Corruption::Name))
}

fn txt<T>(line: u32, r: Result<T, TextError>) -> L<T> {
    r.map_err(|e| (line, Corruption::Value(e)))
}

fn item_id(s: &str) -> R<ItemId> {
    Id::parse(s).map_err(Corruption::Id)
}

// ---------------------------------------------------------------- load (R3, R5)

/// Reads `path` into `buf`; `false` when the file does not exist.
fn read_opt(path: &Path, buf: &mut Vec<u8>) -> Result<bool, StoreError> {
    buf.clear();
    let mut f = match File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        r => r.map_err(io_err(path))?,
    };
    io::Read::read_to_end(&mut f, buf).map_err(io_err(path))?;
    Ok(true)
}

fn read(path: &Path, buf: &mut Vec<u8>) -> Result<(), StoreError> {
    if read_opt(path, buf)? {
        Ok(())
    } else {
        Err(io_err(path)(io::ErrorKind::NotFound.into()))
    }
}

/// `lines::each_line` plus a CR check: serde would accept CR as JSON whitespace (R3.6).
fn jsonl<'b>(
    path: &Path,
    bytes: &'b [u8],
    mut f: impl FnMut(&'b [u8]) -> R<()>,
) -> Result<(), StoreError> {
    lines::each_line(path, bytes, |l| {
        if l.contains(&b'\r') {
            return Err(Corruption::Json);
        }
        f(l)
    })
}

fn corrupt(path: &Path, line: u32, reason: Corruption) -> StoreError {
    StoreError::Corrupt {
        path: path.to_path_buf(),
        line,
        reason,
    }
}

/// Loads every file of item dir `dir`; `buf` is the reused read buffer.
#[allow(clippy::too_many_lines)] // one block per file of the layout
pub fn load_dir(dir: &Path, buf: &mut Vec<u8>) -> Result<(Item, Persisted), StoreError> {
    let mut p = Persisted::default();
    let mut actors = ActorTable::default();

    let path = dir.join(ACTORS);
    if read_opt(&path, buf)? {
        *p.h(ACTORS) = fnv1a(buf);
        jsonl(&path, buf, |l| lines::read_actor(l, &mut actors))?;
    }
    p.actors = actors.actors().len();

    let path = dir.join(ITEM_MD);
    read(&path, buf)?;
    p.unit = fnv1a(buf);
    let (mut item, rev, wrote, machine) =
        read_md(buf, &mut actors).map_err(|(line, r)| corrupt(&path, line, r))?;
    (p.rev, p.wrote, p.machine) = (rev, Some(wrote), machine);

    let path = dir.join(STATE_JSON);
    read(&path, buf)?;
    p.state = fnv1a(buf);
    lines::read_state(buf, &mut item, &mut actors).map_err(|r| corrupt(&path, 1, r))?;
    // A legacy report-only One-Off loads as a Spike with no state.json `spike` key (R1.9).
    if item.ty == ItemType::Spike && item.spike.is_none() {
        item.spike = Some(Box::default());
    }

    let path = dir.join(ATTACHMENTS);
    if read_opt(&path, buf)? {
        *p.h(ATTACHMENTS) = fnv1a(buf);
        jsonl(&path, buf, |l| {
            item.attachments
                .push(lines::read_attachment(l, &mut actors)?);
            Ok(())
        })?;
    }
    p.attachments = item.attachments.len();

    let path = dir.join(ASSIGNMENTS);
    if read_opt(&path, buf)? {
        *p.h(ASSIGNMENTS) = fnv1a(buf);
        let mut rows = Vec::new();
        jsonl(&path, buf, |l| {
            let (r, w) = lines::read_assignment(l, &mut actors)?;
            rows.push((r.dispatch, w, (r, fnv1a(l), w)));
            Ok(())
        })?;
        for (r, h, w) in lines::fold(rows) {
            p.assignments.push((r.dispatch, h, w));
            item.assignments.push(r);
        }
    }

    let path = dir.join(THREAD_DIR);
    let entries = match fs::read_dir(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        r => Some(r.map_err(io_err(&path))?),
    };
    for e in entries.into_iter().flatten() {
        let path = e.map_err(io_err(&path))?.path();
        let (t, s) = read_thread(&path, buf, &mut actors)?;
        item.threads.push(t);
        p.threads.push(s);
    }

    let path = dir.join(NOTES);
    if read_opt(&path, buf)? {
        *p.h(NOTES) = fnv1a(buf);
        let mut rows = Vec::new();
        jsonl(&path, buf, |l| {
            match lines::read_notes_line(l, &mut actors)? {
                NotesRec::Note(n, w) => rows.push((n.id, w, (n.id, Some(n), fnv1a(l), w))),
                NotesRec::Del(id, w) => rows.push((id, w, (id, None, 0, w))),
                NotesRec::Sub(s) => item.submissions.push(s),
            }
            Ok(())
        })?;
        for (id, n, h, w) in lines::fold(rows) {
            p.notes.push((id, h, w));
            item.notes.extend(n);
        }
    }
    p.submissions = item.submissions.len();

    // Lines stay out of `Item` (`load_consults`); the hash keeps hand edits visible.
    if read_opt(&dir.join(CONSULTATIONS), buf)? {
        *p.h(CONSULTATIONS) = fnv1a(buf);
    }
    // Same for `experts.jsonl` (it_6ecb454421 D1): an item without it loads as before.
    if read_opt(&dir.join(ITEM_EXPERTS), buf)? {
        *p.h(ITEM_EXPERTS) = fnv1a(buf);
    }
    // Same for `starts.jsonl` (wait-permission D14).
    if read_opt(&dir.join(ITEM_STARTS), buf)? {
        *p.h(ITEM_STARTS) = fnv1a(buf);
    }

    let path = dir.join(REVIEWS);
    if read_opt(&path, buf)? {
        *p.h(REVIEWS) = fnv1a(buf);
        let mut rows = Vec::new();
        jsonl(&path, buf, |l| {
            let (r, w) = lines::read_review(l, &mut actors)?;
            rows.push((r.n, w, (r, fnv1a(l), w)));
            Ok(())
        })?;
        for (r, h, w) in lines::fold(rows) {
            p.reviews.push((r.n, h, w));
            item.review.rounds.push(r);
        }
    }

    let path = dir.join(QA);
    if read_opt(&path, buf)? {
        *p.h(QA) = fnv1a(buf);
        let mut rows = Vec::new();
        jsonl(&path, buf, |l| {
            let (r, w) = lines::read_qa_run(l, &mut actors)?;
            rows.push((r.attachment, w, (r, fnv1a(l), w)));
            Ok(())
        })?;
        for (r, h, w) in lines::fold(rows) {
            p.runs.push((r.attachment, h, w));
            item.qa.runs.push(r);
        }
    }

    let path = dir.join(HISTORY);
    if read_opt(&path, buf)? {
        *p.h(HISTORY) = fnv1a(buf);
        let mut events = Vec::new();
        jsonl(&path, buf, |l| {
            events.push(lines::read_event(
                l,
                &mut actors,
                &item.assignments,
                &item.qa.runs,
            )?);
            Ok(())
        })?;
        item.history = lines::history(events).map_err(|r| corrupt(&path, 0, r))?;
    }
    p.history = item.history.len();
    legacy_auto_merge(&mut item);
    legacy_priority(&mut item);
    legacy_auto_approve(&mut item);

    // Thread order: `thread-opened` order in history, others last by (at, id).
    let opened: Vec<ThreadId> = item
        .history
        .as_slice()
        .iter()
        .filter_map(|e| match e.op {
            Op::ThreadOpened { thread, .. } => Some(thread),
            _ => None,
        })
        .collect();
    item.threads.sort_by_key(|t| {
        let pos = opened.iter().position(|x| *x == t.id);
        (pos.unwrap_or(usize::MAX), t.at, t.id)
    });

    item.actors = actors.into_actors();
    Ok((item, p))
}

/// A stored Medium with no priority event to Medium was never set: the old create wrote it with
/// no event. Loads unset; a later save drops the key, as `legacy_auto_merge` does.
fn legacy_priority(item: &mut Item) {
    if item.priority == Some(Priority::Medium)
        && !item.history.as_slice().iter().any(|e| {
            matches!(
                e.op,
                Op::Priority {
                    to: Priority::Medium,
                    ..
                }
            )
        })
    {
        item.priority = None;
    }
}

/// D3, R9.6: a stored `false` on a non-terminal item with no `auto-merge` event can only be a
/// legacy never-set item (every explicit value the daemon writes carries an event), so it loads unset.
fn legacy_auto_merge(item: &mut Item) {
    if item.auto_merge == Some(false)
        && !item.status.is_terminal()
        && !item
            .history
            .as_slice()
            .iter()
            .any(|e| matches!(e.op, Op::AutoMerge { .. }))
    {
        item.auto_merge = None;
    }
}

/// auto-approve-default D3: a stored all-three set on a non-terminal Spec is own only when the
/// latest `auto-approve` event is not part of a type change (a retype writes all three, DF5)
/// and sets all three; otherwise it is a legacy never-set item and loads unset. The three are
/// the legacy docs: an own set kept here never gains test cases (R3.7). A Task's stored `[]`
/// (P1's create wrote it with no event) follows the same rule, so it loads unset (R3.6).
fn legacy_auto_approve(item: &mut Item) {
    let legacy = match item.ty {
        ItemType::Spec => DocSet::LEGACY_ALL,
        ItemType::Task => DocSet::NONE,
        ItemType::Spike => return,
    };
    if item.auto_approve != Some(legacy) || item.status.is_terminal() {
        return;
    }
    let events = item.history.as_slice();
    let backed = events
        .iter()
        .rev()
        .find(|e| matches!(e.op, Op::AutoApprove { .. }))
        .is_some_and(|a| {
            matches!(
                a.op,
                Op::AutoApprove { to: Some(s), .. } if s == legacy
            ) && !events
                .iter()
                .any(|e| e.key == a.key && matches!(e.op, Op::Type { .. }))
        });
    if !backed {
        item.auto_approve = None;
    }
}

/// Reads `threads/<th>.jsonl`: `open` line first, then posts and state snapshots.
fn read_thread(
    path: &Path,
    buf: &mut Vec<u8>,
    actors: &mut ActorTable,
) -> Result<(Thread, ThreadSnap), StoreError> {
    let id = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".jsonl"))
        .ok_or(Corruption::Name)
        .and_then(|n| Id::parse(n).map_err(|e: IdError| Corruption::Id(e)))
        .map_err(|r| corrupt(path, 0, r))?;
    read(path, buf)?;
    let hash = fnv1a(buf);
    let mut open = None;
    let mut posts = Vec::new();
    let mut states = Vec::new();
    jsonl(path, buf, |l| {
        match (lines::read_thread_line(l, actors)?, open.is_some()) {
            (ThreadRec::Open { by, at, title }, false) => open = Some((by, at, title)),
            (ThreadRec::Post(p), true) => posts.push(p),
            (ThreadRec::State(s, w), true) => states.push(((), w, (s, fnv1a(l), w))),
            _ => return Err(Corruption::Name),
        }
        Ok(())
    })?;
    let (by, at, title) = open.ok_or_else(|| corrupt(path, 1, Corruption::Name))?;
    let state = lines::fold(states).pop();
    let snap = ThreadSnap {
        id,
        posts: posts.len(),
        state: state.as_ref().map(|s| (s.1, s.2)),
        hash,
    };
    let t = Thread {
        id,
        opened_by: by,
        at,
        state: state.map_or(ThreadState::Open, |s| s.0),
        posts,
        title,
    };
    Ok((t, snap))
}

// ---------------------------------------------------------------- save (D6, R8, R12)

/// Temp file + rename writer for one item dir; records what it wrote.
struct Out<'a> {
    dir: &'a Path,
    crash: Option<CrashPoint>,
    touched: &'a mut Vec<PathBuf>,
}

impl Out<'_> {
    fn tmp(path: &Path) -> PathBuf {
        let mut name = std::ffi::OsString::from(TMP_PREFIX);
        name.push(path.file_name().unwrap_or_default());
        path.with_file_name(name)
    }

    fn commit(&mut self, tmp: &Path, path: PathBuf) -> Result<(), StoreError> {
        crash::hit(self.crash, CrashPoint::AfterTmpWrite);
        fs::rename(tmp, &path).map_err(io_err(&path))?;
        crash::hit(self.crash, CrashPoint::AfterRename);
        self.touched.push(path);
        Ok(())
    }

    /// Whole-file replace: tmp + rename.
    fn replace(&mut self, rel: &str, bytes: &[u8]) -> Result<(), StoreError> {
        let path = self.dir.join(rel);
        let tmp = Self::tmp(&path);
        fs::write(&tmp, bytes).map_err(io_err(&tmp))?;
        crate::repo::land_dictionary(bytes)?;
        self.commit(&tmp, path)
    }

    /// JSONL append: `fs::copy` + append + rename, so the file is replaced atomically (R8.1).
    /// `h` is the file's hash slot, carried over the appended bytes.
    fn append(&mut self, rel: &str, bytes: &[u8], h: &mut u64) -> Result<(), StoreError> {
        if bytes.is_empty() {
            return Ok(());
        }
        let path = self.dir.join(rel);
        let tmp = Self::tmp(&path);
        let mut f = match fs::copy(&path, &tmp) {
            Ok(_) => OpenOptions::new().append(true).open(&tmp),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if let Some(d) = path.parent() {
                    fs::create_dir_all(d).map_err(io_err(d))?;
                }
                File::create(&tmp)
            }
            Err(e) => Err(e),
        }
        .map_err(io_err(&tmp))?;
        f.write_all(bytes).map_err(io_err(&tmp))?;
        drop(f);
        crate::repo::land_dictionary(bytes)?;
        self.commit(&tmp, path)?;
        *h = fnv1a_from(if *h == 0 { fnv1a(&[]) } else { *h }, bytes);
        Ok(())
    }
}

/// D6 snapshot step: re-renders the record with its stored `w`; when that matches the stored
/// hash nothing is written, else the line is appended to `buf` with `w = max(now, stored w)`
/// (the later line wins a `w` tie, so the new line always wins the fold).
fn snap<K: PartialEq + Copy>(
    prev: &mut Vec<Snap<K>>,
    key: K,
    now: Millis,
    buf: &mut Vec<u8>,
    render: impl Fn(Millis, &mut Vec<u8>) -> R<()>,
) -> R<()> {
    let start = buf.len();
    let slot = prev.iter().position(|s| s.0 == key);
    if let Some(i) = slot {
        let (_, h, w) = prev[i];
        render(w, buf)?;
        let same = fnv1a(&buf[start..buf.len() - 1]) == h;
        buf.truncate(start);
        if same {
            return Ok(());
        }
    }
    let w = slot.map_or(now, |i| prev[i].2.max(now));
    render(w, buf)?;
    let s = (key, fnv1a(&buf[start..buf.len() - 1]), w);
    match slot {
        Some(i) => prev[i] = s,
        None => prev.push(s),
    }
    Ok(())
}

/// Lines of `consultations.jsonl` in file order; none when the file is missing. Read leniently
/// on purpose (experts D11): a line this version cannot decode, such as a new line kind from a
/// newer pernixd, is skipped, and unknown keys are ignored, so it never hides the other chats.
pub fn load_consults(dir: &Path, buf: &mut Vec<u8>) -> Result<Vec<ConsultLine>, StoreError> {
    let path = dir.join(CONSULTATIONS);
    let mut out = Vec::new();
    if read_opt(&path, buf)? {
        jsonl(&path, buf, |l| {
            out.extend(serde_json::from_slice(l).ok());
            Ok(())
        })?;
    }
    Ok(out)
}

/// Appends `line` to `consultations.jsonl` on the journal path of `notes.jsonl` (copy, append,
/// rename) and carries `p`'s hash over it. A sealed item writes nothing and returns `Sealed`.
pub fn append_consult(
    dir: &Path,
    item: ItemId,
    p: &mut Persisted,
    line: &ConsultLine,
    buf: &mut Vec<u8>,
    crash: Option<CrashPoint>,
) -> Result<Touched, StoreError> {
    if fs::symlink_metadata(dir.join(SEAL)).is_ok() {
        return Err(StoreError::Sealed { item });
    }
    buf.clear();
    serde_json::to_writer(&mut *buf, line)
        .map_err(|_| corrupt(&dir.join(CONSULTATIONS), 0, Corruption::Json))?;
    buf.push(b'\n');
    let mut paths = Vec::new();
    let mut out = Out {
        dir,
        crash,
        touched: &mut paths,
    };
    out.append(CONSULTATIONS, buf, p.h(CONSULTATIONS))?;
    Ok(Touched { paths })
}

/// Lines of `experts.jsonl` in file order; none when the file is missing. Read leniently, as
/// `load_consults` (it_6ecb454421 D2): a line this version cannot decode is skipped.
pub fn load_expert_assigns(
    dir: &Path,
    buf: &mut Vec<u8>,
) -> Result<Vec<ExpertAssignLine>, StoreError> {
    let path = dir.join(ITEM_EXPERTS);
    let mut out = Vec::new();
    if read_opt(&path, buf)? {
        jsonl(&path, buf, |l| {
            out.extend(serde_json::from_slice(l).ok());
            Ok(())
        })?;
    }
    Ok(out)
}

/// Appends `line` to `experts.jsonl`, as `append_consult` does for its file. A sealed item
/// writes nothing and returns `Sealed`.
pub fn append_expert_assign(
    dir: &Path,
    item: ItemId,
    p: &mut Persisted,
    line: &ExpertAssignLine,
    buf: &mut Vec<u8>,
    crash: Option<CrashPoint>,
) -> Result<Touched, StoreError> {
    if fs::symlink_metadata(dir.join(SEAL)).is_ok() {
        return Err(StoreError::Sealed { item });
    }
    buf.clear();
    serde_json::to_writer(&mut *buf, line)
        .map_err(|_| corrupt(&dir.join(ITEM_EXPERTS), 0, Corruption::Json))?;
    buf.push(b'\n');
    let mut paths = Vec::new();
    let mut out = Out {
        dir,
        crash,
        touched: &mut paths,
    };
    out.append(ITEM_EXPERTS, buf, p.h(ITEM_EXPERTS))?;
    Ok(Touched { paths })
}

/// Lines of `starts.jsonl` in file order; none when the file is missing. Read leniently, as
/// `load_expert_assigns` (wait-permission D14): a line this version cannot decode is skipped.
pub fn load_start_blocked_lines(
    dir: &Path,
    buf: &mut Vec<u8>,
) -> Result<Vec<StartBlockedLine>, StoreError> {
    let path = dir.join(ITEM_STARTS);
    let mut out = Vec::new();
    if read_opt(&path, buf)? {
        jsonl(&path, buf, |l| {
            out.extend(serde_json::from_slice(l).ok());
            Ok(())
        })?;
    }
    Ok(out)
}

/// Appends `line` to `starts.jsonl`, as `append_expert_assign` does for its file. A sealed item
/// writes nothing and returns `Sealed`. A line whose `key` is already in the file writes nothing
/// and touches no path (R4.5).
pub fn append_start_blocked(
    dir: &Path,
    item: ItemId,
    p: &mut Persisted,
    line: &StartBlockedLine,
    buf: &mut Vec<u8>,
    crash: Option<CrashPoint>,
) -> Result<Touched, StoreError> {
    if fs::symlink_metadata(dir.join(SEAL)).is_ok() {
        return Err(StoreError::Sealed { item });
    }
    if load_start_blocked_lines(dir, buf)?
        .iter()
        .any(|l| l.key == line.key)
    {
        return Ok(Touched { paths: Vec::new() });
    }
    buf.clear();
    serde_json::to_writer(&mut *buf, line)
        .map_err(|_| corrupt(&dir.join(ITEM_STARTS), 0, Corruption::Json))?;
    buf.push(b'\n');
    let mut paths = Vec::new();
    let mut out = Out {
        dir,
        crash,
        touched: &mut paths,
    };
    out.append(ITEM_STARTS, buf, p.h(ITEM_STARTS))?;
    Ok(Touched { paths })
}

/// Writes what changed since `p` into `dir` and updates `p`. Attachment bytes come from
/// `staging`; `buf` is the reused render buffer; `crash` arms the R17.6 abort points.
/// A sealed item (`seal` exists) writes nothing and returns `Sealed` (R12.3); a terminal
/// item without `seal` gets it written last (D9).
pub fn save_dir(
    dir: &Path,
    item: &Item,
    p: &mut Persisted,
    staging: &Path,
    now: Millis,
    buf: &mut Vec<u8>,
    crash: Option<CrashPoint>,
) -> Result<Touched, StoreError> {
    let mut paths = Vec::new();
    let machine = p.machine; // no `Repo` here: keep the marker as read
    save_into(dir, item, p, staging, now, buf, crash, machine, &mut paths)?;
    Ok(Touched { paths })
}

/// `save_dir` recording each file in `touched` as it lands, so a failed save still tells
/// the caller what it renamed.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)] // one block per file of the layout
pub(crate) fn save_into(
    dir: &Path,
    item: &Item,
    p: &mut Persisted,
    staging: &Path,
    now: Millis,
    buf: &mut Vec<u8>,
    crash: Option<CrashPoint>,
    machine: Machine,
    touched: &mut Vec<PathBuf>,
) -> Result<(), StoreError> {
    let seal_path = dir.join(SEAL);
    if fs::symlink_metadata(&seal_path).is_ok() {
        return Err(StoreError::Sealed { item: item.id });
    }
    let mut np = p.clone();
    let mut out = Out {
        dir,
        crash,
        touched,
    };
    let actors = &item.actors[..];
    let bad = |rel: &str| {
        let path = dir.join(rel);
        move |r| corrupt(&path, 0, r)
    };

    // Attachment bytes before any line references them (R4).
    for (i, a) in item.attachments.iter().enumerate().skip(p.attachments) {
        let rel = format!("{ATTACHMENT_DIR}/{}.{}", a.id, media_ext(&a.media));
        let dest = dir.join(&rel);
        let staged = attach::staged_path(staging, &a.hash);
        // Same bytes attached twice in one save: the first `take` consumed the staged file.
        let twin = item.attachments[..i].iter().find(|b| b.hash == a.hash);
        match twin {
            Some(b) if !staged.exists() => {
                let src = dir.join(format!("{ATTACHMENT_DIR}/{}.{}", b.id, media_ext(&b.media)));
                let tmp = Out::tmp(&dest);
                fs::copy(&src, &tmp).map_err(io_err(&src))?;
                out.commit(&tmp, dest)?;
            }
            _ => {
                attach::take(staging, &a.hash, &dest)?;
                out.touched.push(dest);
            }
        }
    }

    buf.clear();
    for a in &actors[p.actors.min(actors.len())..] {
        lines::write_actor(a, buf).map_err(bad(ACTORS))?;
    }
    out.append(ACTORS, buf, np.h(ACTORS))?;
    np.actors = actors.len();

    buf.clear();
    for a in item.attachments.iter().skip(p.attachments) {
        lines::write_attachment(a, actors, buf).map_err(bad(ATTACHMENTS))?;
    }
    out.append(ATTACHMENTS, buf, np.h(ATTACHMENTS))?;
    np.attachments = item.attachments.len();

    buf.clear();
    for r in &item.assignments {
        snap(&mut np.assignments, r.dispatch, now, buf, |w, b| {
            lines::write_assignment(r, actors, w, b)
        })
        .map_err(bad(ASSIGNMENTS))?;
    }
    out.append(ASSIGNMENTS, buf, np.h(ASSIGNMENTS))?;

    for t in &item.threads {
        let rel = format!("{THREAD_DIR}/{}.jsonl", t.id);
        let slot = np.threads.iter().position(|s| s.id == t.id);
        let mut s = slot.map_or(
            ThreadSnap {
                id: t.id,
                posts: 0,
                state: None,
                hash: 0,
            },
            |i| np.threads[i].clone(),
        );
        buf.clear();
        if slot.is_none() {
            lines::write_thread_open(t.opened_by, t.at, t.title.as_deref(), actors, buf)
                .map_err(bad(&rel))?;
        }
        for post in t.posts.iter().skip(s.posts) {
            lines::write_post(post, actors, buf).map_err(bad(&rel))?;
        }
        s.posts = t.posts.len();
        let start = buf.len();
        let same = match s.state {
            None => t.state == ThreadState::Open,
            Some((h, w)) => {
                lines::write_thread_state(&t.state, actors, w, buf).map_err(bad(&rel))?;
                let same = fnv1a(&buf[start..buf.len() - 1]) == h;
                buf.truncate(start);
                same
            }
        };
        if !same {
            let w = s.state.map_or(now, |x| x.1.max(now));
            lines::write_thread_state(&t.state, actors, w, buf).map_err(bad(&rel))?;
            s.state = Some((fnv1a(&buf[start..buf.len() - 1]), w));
        }
        out.append(&rel, buf, &mut s.hash)?;
        match slot {
            Some(i) => np.threads[i] = s,
            None => np.threads.push(s),
        }
    }

    buf.clear();
    for n in &item.notes {
        snap(&mut np.notes, n.id, now, buf, |w, b| {
            lines::write_note(n, actors, w, b)
        })
        .map_err(bad(NOTES))?;
    }
    for s in &mut np.notes {
        if s.1 != 0 && !item.notes.iter().any(|n| n.id == s.0) {
            s.2 = s.2.max(now);
            s.1 = 0;
            lines::write_note_del(s.0, s.2, buf).map_err(bad(NOTES))?;
        }
    }
    for s in item.submissions.iter().skip(p.submissions) {
        lines::write_submission(s, actors, buf).map_err(bad(NOTES))?;
    }
    np.submissions = item.submissions.len();
    out.append(NOTES, buf, np.h(NOTES))?;

    buf.clear();
    for r in &item.review.rounds {
        snap(&mut np.reviews, r.n, now, buf, |w, b| {
            lines::write_review(r, actors, w, b)
        })
        .map_err(bad(REVIEWS))?;
    }
    out.append(REVIEWS, buf, np.h(REVIEWS))?;

    buf.clear();
    for r in &item.qa.runs {
        snap(&mut np.runs, r.attachment, now, buf, |w, b| {
            lines::write_qa_run(r, actors, w, b)
        })
        .map_err(bad(QA))?;
    }
    out.append(QA, buf, np.h(QA))?;

    buf.clear();
    for e in item.history.as_slice().iter().skip(p.history) {
        lines::write_event(e, actors, &item.assignments, &item.qa.runs, buf)
            .map_err(bad(HISTORY))?;
    }
    out.append(HISTORY, buf, np.h(HISTORY))?;
    np.history = item.history.len();

    // LWW unit (D8): `rev` +1 and `wrote = now` only when `item.md` or `state.json` changed.
    buf.clear();
    lines::write_state(item, buf).map_err(bad(STATE_JSON))?;
    let state = fnv1a(buf);
    let state_changed = state != p.state;
    if state_changed {
        out.replace(STATE_JSON, buf)?;
        np.state = state;
    }
    buf.clear();
    render_md(item, p.rev, p.wrote.unwrap_or(Millis(0)), p.machine, buf).map_err(bad(ITEM_MD))?;
    if state_changed || fnv1a(buf) != p.unit {
        (np.rev, np.wrote, np.machine) = (p.rev.saturating_add(1), Some(now), machine);
        buf.clear();
        render_md(item, np.rev, now, machine, buf).map_err(bad(ITEM_MD))?;
        out.replace(ITEM_MD, buf)?;
        np.unit = fnv1a(buf);
    }

    if item.status.is_terminal() {
        let v = seal::compute(dir, buf)?;
        seal::write(dir, &v)?;
        out.touched.push(seal_path);
    }
    *p = np;
    Ok(())
}

/// Creates the dir of a new item and writes all of it, recording files in `touched`.
#[allow(clippy::too_many_arguments)] // `save_into` inputs plus the dir
pub fn create_dir(
    dir: &Path,
    item: &Item,
    staging: &Path,
    now: Millis,
    buf: &mut Vec<u8>,
    crash: Option<CrashPoint>,
    machine: Machine,
    touched: &mut Vec<PathBuf>,
) -> Result<Persisted, StoreError> {
    if let Some(d) = dir.parent() {
        fs::create_dir_all(d).map_err(io_err(d))?;
    }
    fs::create_dir(dir).map_err(io_err(dir))?;
    let mut p = Persisted::default();
    save_into(
        dir, item, &mut p, staging, now, buf, crash, machine, touched,
    )?;
    Ok(p)
}
