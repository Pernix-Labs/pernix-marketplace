//! Help chats on disk and in memory (Help chats 1, design sections 4 and 5): `<data>/chats/<id>/`
//! with `chat.json` and one `<n>.json` per entry. Every change is written first, then taken into
//! memory. Memory keeps each chat's head and what its `ChatHead` needs; entries are read on demand.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use pernix_model::chat::{
    AgentFile, Author, ChatEntry, ChatFile, ChatHead, ChatId, ChatQuestion, ChatView, EntryFile,
    Hit, HitWhere, NoAnswerReason, Turn, TurnFile, TurnState,
};
use pernix_model::wire::WaitKind;
use pernix_model::{Handle, Millis, RuleError};
use pernix_rules::Fnv;

use crate::clock::Entropy;
use crate::core::{CoreError, DataDir};
use crate::roots::write_atomic;

pub(crate) const DIR: &str = "chats";
const HEAD: &str = "chat.json";
/// Folder prefix of a chat being written or removed; load removes it.
const TMP: &str = "tmp-";
const V: u32 = 1;
/// Draws for an id that is not taken.
const TRIES: usize = 4;
/// Longest title made from the first words (section 8).
const TITLE_MAX: usize = 60;
/// Longest snippet of a search hit, in characters.
const SNIPPET_MAX: usize = 120;

/// A readable chat in memory: its head, and what its entries give a `ChatHead`.
#[derive(Clone, Debug)]
pub struct Chat {
    file: ChatFile,
    /// Newest entry number, 0 for none.
    last: u32,
    /// Newest of the creation, the archiving and every entry or change.
    changed: Millis,
    /// The newest turn; `None` while the chat has no turn.
    newest: Option<Newest>,
    /// Newest entry number of an answered or unanswered turn, 0 for none.
    answered: u32,
    /// Time of the newest change of agent: a help terminal opened before it has the old agent.
    agent_at: Option<Millis>,
    /// Of the newest turn while it runs, memory only: it waits for a free terminal; its terminal.
    queued: bool,
    terminal: Option<Handle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Newest {
    n: u32,
    state: TurnState,
    wait: Option<WaitKind>,
    asked: Millis,
}

/// A chat that can't be read. `archived` is known only when its head can be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub id: ChatId,
    pub archived: bool,
}

/// What an `Idempotency-Key` made: the chat (`n` None) or its entry `n`, and the fingerprint of
/// the request that made it (R14.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyRec {
    pub id: ChatId,
    pub n: Option<u32>,
    pub fp: Box<str>,
}

/// Every chat in memory: readable ones by id, unreadable ones named and left alone.
#[derive(Debug, Default)]
pub struct Chats {
    chats: BTreeMap<ChatId, Chat>,
    unreadable: Vec<Unreadable>,
    /// Every key stored in a readable chat, as the store of `messages.rs` keeps its keys.
    keys: HashMap<Box<str>, KeyRec>,
    /// Turns whose last state is not on disk, over ones too. Every reader takes them in place of
    /// the file; `store_held` writes them.
    pending: BTreeMap<(ChatId, u32), TurnFile>,
    /// First questions whose title run waits, oldest first. Memory only: a title that did not
    /// run keeps the first words.
    titles: VecDeque<TitleJob>,
}

/// A first question whose title is to be made (section 8): the chat, the first words it has
/// as title now, and the question text that goes to the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleJob {
    pub chat: ChatId,
    pub first: Box<str>,
    pub question: Box<str>,
}

/// What `GET /api/chats` answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatList {
    pub chats: Vec<ChatHead>,
    pub unreadable: Vec<Unreadable>,
}

/// What a search reads under the lock: the heads it searches and the paths of their folders.
#[derive(Clone, Debug)]
pub struct SearchPlan {
    root: PathBuf,
    heads: Vec<ChatHead>,
    unreadable: Vec<Unreadable>,
    held: BTreeMap<(ChatId, u32), TurnFile>,
}

/// What a search answers: its hits and the unreadable chats it could not search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hits {
    pub hits: Vec<Hit>,
    pub unreadable: Vec<Unreadable>,
}

pub(crate) fn running(s: TurnState) -> bool {
    matches!(
        s,
        TurnState::WaitingToStart | TurnState::Working | TurnState::WaitingAtComputer
    )
}

fn answered(s: TurnState) -> bool {
    matches!(s, TurnState::Answered | TurnState::NoAnswer)
}

impl Chat {
    /// The head as `GET /api/chats` shows it. `terminal` only while the turn waits at the computer.
    pub(crate) fn head(&self) -> ChatHead {
        ChatHead {
            id: self.file.id,
            title: self.file.title.clone(),
            archived_at: self.file.archived_at,
            opened_by: self.file.opened_by,
            agent: self.file.agent,
            created_at: self.file.created_at,
            changed_at: self.changed,
            last_entry: self.last,
            state: self.newest.map(|t| t.state),
            wait: self.newest.and_then(|t| t.wait),
            terminal: self.waiting_terminal(),
            new_answer: self.answered > self.file.seen,
        }
    }

    /// The newest turn runs: a send, ask again or agent change is refused (R9.10).
    pub(crate) fn running(&self) -> bool {
        self.newest.is_some_and(|t| running(t.state))
    }

    pub(crate) fn file(&self) -> &ChatFile {
        &self.file
    }

    pub(crate) fn last(&self) -> u32 {
        self.last
    }

    pub(crate) fn newest(&self) -> Option<(u32, TurnState)> {
        self.newest.map(|t| (t.n, t.state))
    }

    fn waiting_terminal(&self) -> Option<Handle> {
        self.terminal.filter(|_| {
            self.newest
                .is_some_and(|t| t.state == TurnState::WaitingAtComputer)
        })
    }

    pub(crate) fn agent_at(&self) -> Option<Millis> {
        self.agent_at
    }

    /// When the newest question was asked, while its turn runs.
    pub(crate) fn asked(&self) -> Option<Millis> {
        self.newest.filter(|t| running(t.state)).map(|t| t.asked)
    }

    /// Adds to the newest turn what only memory knows.
    pub(crate) fn live(&self, mut t: Turn) -> Turn {
        if self.newest.is_some_and(|x| x.n == t.n) && running(t.state) {
            t.queued = self.queued && t.state == TurnState::WaitingToStart;
            t.terminal = self.waiting_terminal();
        }
        t
    }

    /// Notes entry `n` of the chat; the newest turn is the one with the highest number.
    fn note(&mut self, n: u32, e: &EntryFile) {
        self.last = self.last.max(n);
        if let EntryFile::Turn(t) = e {
            if self.newest.is_none_or(|x| x.n <= n) {
                self.newest = Some(Newest {
                    n,
                    state: t.state,
                    wait: t.wait,
                    asked: t.question.at,
                });
            }
            if answered(t.state) {
                self.answered = self.answered.max(n);
            }
            if !running(t.state) {
                (self.queued, self.terminal) = (false, None);
            }
        }
        if let EntryFile::Agent(a) = e {
            self.agent_at = self.agent_at.max(Some(a.at));
        }
    }

    /// Takes a write that succeeded into memory: the head when it changed, then entry `n`.
    fn apply(&mut self, n: u32, e: &EntryFile, head: Option<&ChatFile>, now: Millis) {
        if let Some(h) = head {
            self.file = h.clone();
        }
        self.changed = self.changed.max(now);
        self.note(n, e);
    }
}

/// Memory of a chat read from its folder: the head, the entries, and what they give the summary.
/// Entries win over the head (section 4): the agent is the `to` of the last change of agent, and a
/// turn that began after the archiving makes the chat active again. An empty title is the first words
/// of the first question, without a title run. Nothing is written for this.
fn summarize(mut file: ChatFile, entries: &[EntryFile]) -> Chat {
    let last_agent = entries.iter().rev().find_map(|e| match e {
        EntryFile::Agent(a) => Some(a),
        EntryFile::Turn(_) => None,
    });
    if let Some(a) = last_agent {
        file.agent = a.to;
    }
    let newest_turn = entries.iter().rev().find_map(|e| match e {
        EntryFile::Turn(t) => Some(t),
        EntryFile::Agent(_) => None,
    });
    if let Some(t) = newest_turn
        && file.archived_at.is_some_and(|at| t.question.at > at)
    {
        file.archived_at = None;
    }
    let first_turn = entries.iter().find_map(|e| match e {
        EntryFile::Turn(t) => Some(t),
        EntryFile::Agent(_) => None,
    });
    if let Some(t) = first_turn
        && file.title.is_empty()
    {
        file.title = first_words(&t.question.text);
        file.title_by = "first-words".into();
    }
    let changed = file
        .created_at
        .max(file.archived_at.unwrap_or(file.created_at))
        .max(file.changed_at.unwrap_or(file.created_at));
    let mut chat = Chat {
        last: 0,
        changed,
        newest: None,
        answered: 0,
        agent_at: None,
        queued: false,
        terminal: None,
        file,
    };
    for (i, e) in entries.iter().enumerate() {
        chat.changed = chat.changed.max(entry_at(e));
        chat.note(u32::try_from(i + 1).unwrap_or(u32::MAX), e);
    }
    chat
}

/// The latest time an entry holds: its question, notes, answer or last change, or its change of
/// agent.
fn entry_at(e: &EntryFile) -> Millis {
    match e {
        EntryFile::Agent(a) => a.at,
        EntryFile::Turn(t) => t
            .notes
            .iter()
            .map(|n| n.at)
            .chain(std::iter::once(t.question.at))
            .chain(t.answer.iter().map(|a| a.at))
            .chain(t.changed_at)
            .max()
            .unwrap_or(t.question.at),
    }
}

/// Keys of a chat with what each made, as `Chats::keys` holds them.
type Keys = Vec<(Box<str>, KeyRec)>;

/// Keys of a chat, the head first: a key of the first entry of a new chat is the key of the chat.
fn keys_of(file: &ChatFile, entries: &[EntryFile]) -> Keys {
    let rec = |n: Option<u32>, fp: &str| KeyRec {
        id: file.id,
        n,
        fp: fp.into(),
    };
    let mut out = vec![(file.key.clone(), rec(None, &file.fp))];
    for (i, e) in entries.iter().enumerate() {
        let n = Some(u32::try_from(i + 1).unwrap_or(u32::MAX));
        match e {
            EntryFile::Turn(t) => {
                out.push((t.key.clone(), rec(n, &t.fp)));
                out.extend(t.replies.iter().map(|r| (r.key.clone(), rec(n, &r.fp))));
            }
            EntryFile::Agent(a) => out.push((a.key.clone(), rec(n, &a.fp))),
        }
    }
    out
}

/// The request's fingerprint: its kind and an FNV-1a hash of its JSON, so a stored file holds no
/// text of the request. A retry with the same key must match it (R14.3).
pub(crate) fn fingerprint(kind: &str, json: &str) -> Box<str> {
    let mut h = Fnv::new();
    h.bytes(kind.as_bytes()).tag(0xff).bytes(json.as_bytes());
    format!("{kind} {:016x}", h.finish()).into()
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, msg.into())
}

/// Folder of a chat under the data dir.
fn chat_dir(data: &DataDir, id: ChatId) -> PathBuf {
    data.0.join(DIR).join(id.to_string())
}

/// A file name relative to the data dir, inside the chat folder `folder`.
fn rel(folder: &str, file: &str) -> String {
    format!("{DIR}/{folder}/{file}")
}

fn entry_name(n: u32) -> String {
    format!("{n:06}.json")
}

/// Entry number of a file name `000001.json`; other names are not entries.
fn entry_number(name: &OsStr) -> Option<u32> {
    let s = name.to_str()?.strip_suffix(".json")?;
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// Folder create, for the chat folder and the chats folder; `0700` on Unix (section 4).
fn make_dir(path: &Path) -> io::Result<()> {
    fs::create_dir(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Entry `n` of a chat folder. A damaged file, another number or another version fails it.
fn read_entry(dir: &Path, n: u32) -> io::Result<EntryFile> {
    let entry: EntryFile = serde_json::from_slice(&fs::read(dir.join(entry_name(n)))?)
        .map_err(|e| invalid(e.to_string()))?;
    let (num, v) = match &entry {
        EntryFile::Turn(t) => (t.n, t.v),
        EntryFile::Agent(a) => (a.n, a.v),
    };
    if num != n || v != V {
        return Err(invalid(format!("entry {n} has another number or version")));
    }
    Ok(entry)
}

/// Every entry of a chat folder, oldest first. A gap in the numbers or a damaged file fails it.
fn read_entries(dir: &Path) -> io::Result<Vec<EntryFile>> {
    let mut found = Vec::new();
    for e in fs::read_dir(dir)? {
        if let Some(n) = entry_number(&e?.file_name()) {
            found.push(n);
        }
    }
    found.sort_unstable();
    found
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            if usize::try_from(n).ok() != Some(i + 1) {
                return Err(invalid(format!("entry {} is missing", i + 1)));
            }
            read_entry(dir, n)
        })
        .collect()
}

/// The entries of chat `id`, with the turns of `held` in place of their files.
fn entries_now(
    dir: &Path,
    id: ChatId,
    held: &BTreeMap<(ChatId, u32), TurnFile>,
) -> io::Result<Vec<EntryFile>> {
    let mut entries = read_entries(dir)?;
    for ((_, n), t) in held.range((id, 0)..=(id, u32::MAX)) {
        if let Some(e) = entries.get_mut(*n as usize - 1) {
            *e = EntryFile::Turn(Box::new(t.clone()));
        }
    }
    Ok(entries)
}

fn read_head(dir: &Path, id: ChatId) -> io::Result<ChatFile> {
    let file: ChatFile =
        serde_json::from_slice(&fs::read(dir.join(HEAD))?).map_err(|e| invalid(e.to_string()))?;
    if file.v != V || file.id != id {
        return Err(invalid("head of another chat or version"));
    }
    Ok(file)
}

fn read_chat(dir: &Path, id: ChatId) -> io::Result<(Chat, Keys, Vec<TurnFile>)> {
    let file = read_head(dir, id)?;
    let entries = read_entries(dir)?;
    Ok((
        summarize(file.clone(), &entries),
        keys_of(&file, &entries),
        left_open(&entries),
    ))
}

/// Turns still open on disk although a newer one exists: their end was never written. The newer
/// question proves they were over, and no answer is stored, so they end as `no-text`. Their times
/// stay.
fn left_open(entries: &[EntryFile]) -> Vec<TurnFile> {
    let turns = entries.iter().filter_map(|e| match e {
        EntryFile::Turn(t) => Some(t),
        EntryFile::Agent(_) => None,
    });
    let mut open: Vec<TurnFile> = Vec::new();
    for t in turns.rev().skip(1).filter(|t| running(t.state)) {
        let mut t = TurnFile::clone(t);
        (t.state, t.wait) = (TurnState::NoAnswer, None);
        t.reason = Some(NoAnswerReason::NoText);
        t.detail = Some("Help ended its work without an answer.".into());
        open.push(t);
    }
    open
}

fn store_head(data: &DataDir, folder: &str, file: &ChatFile) -> io::Result<()> {
    write_atomic(
        data,
        &rel(folder, HEAD),
        &serde_json::to_string(file).map_err(io::Error::other)?,
    )
}

fn store_entry(data: &DataDir, folder: &str, n: u32, e: &EntryFile) -> io::Result<()> {
    write_atomic(
        data,
        &rel(folder, &entry_name(n)),
        &serde_json::to_string(e).map_err(io::Error::other)?,
    )
}

/// Turns of `<data>/chats` into memory: readable chats, and unreadable ones named. Folders with a
/// `tmp-` prefix are left over from a write and removed. Files of an unreadable chat are kept.
pub(crate) fn load(data: &DataDir) -> Chats {
    let mut all = Chats::default();
    let Ok(dirs) = fs::read_dir(data.0.join(DIR)) else {
        return all;
    };
    for d in dirs.flatten() {
        let name = d.file_name().to_string_lossy().into_owned();
        let path = d.path();
        if name.starts_with(TMP) {
            let _ = fs::remove_dir_all(&path);
            continue;
        }
        let Ok(id) = ChatId::parse(&name) else {
            continue;
        };
        match read_chat(&path, id) {
            Ok((chat, keys, open)) => {
                for (key, rec) in keys {
                    all.keys.entry(key).or_insert(rec);
                }
                all.chats.insert(id, chat);
                all.pending.extend(open.into_iter().map(|t| ((id, t.n), t)));
            }
            Err(e) => {
                eprintln!("pernixd: chat {name}: {e}");
                let archived = read_head(&path, id).is_ok_and(|h| h.archived_at.is_some());
                all.unreadable.push(Unreadable { id, archived });
            }
        }
    }
    all
}

/// The first words of the first line, for the title until a model makes one (section 8): at
/// most 60 characters, cut at a word.
pub(crate) fn first_words(text: &str) -> Box<str> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.chars().count() <= TITLE_MAX {
        return line.into();
    }
    let cut: String = line.chars().take(TITLE_MAX).collect();
    match cut.rfind(' ') {
        Some(i) if i > 0 => cut[..i].trim_end().into(),
        _ => cut.into(),
    }
}

/// A question entry `n`: state `waiting-to-start`, no answer (section 5). `fp` is the fingerprint
/// of the request that made it; empty when a new chat's first question has the chat's fingerprint.
pub(crate) fn question(
    n: u32,
    key: &str,
    fp: &str,
    now: Millis,
    text: &str,
    again: Option<u32>,
) -> TurnFile {
    TurnFile {
        v: V,
        n,
        key: key.into(),
        fp: fp.into(),
        question: ChatQuestion {
            by: Author::Human,
            at: now,
            text: text.into(),
            again,
        },
        state: TurnState::WaitingToStart,
        sent: None,
        tries: 0,
        notes: Vec::new(),
        answer: None,
        reason: None,
        detail: None,
        wait: None,
        changed_at: Some(now),
        replies: Vec::new(),
    }
}

/// The wire turn of a stored turn.
pub(crate) fn turn_of(t: &TurnFile) -> Turn {
    Turn {
        n: t.n,
        question: t.question.clone(),
        state: t.state,
        queued: false,
        notes: t.notes.clone(),
        answer: t.answer.clone(),
        reason: t.reason,
        detail: t.detail.clone(),
        wait: t.wait,
        terminal: None,
    }
}

/// A stored turn of chat `id`, entry `n`. Reads that one file only.
pub(crate) fn read_turn(data: &DataDir, id: ChatId, n: u32) -> io::Result<TurnFile> {
    match read_entry(&chat_dir(data, id), n)? {
        EntryFile::Turn(t) => Ok(*t),
        EntryFile::Agent(_) => Err(invalid("no such turn")),
    }
}

/// The wire form of a stored entry.
fn entry_view(e: &EntryFile) -> ChatEntry {
    match e {
        EntryFile::Turn(t) => ChatEntry::Turn(turn_of(t)),
        EntryFile::Agent(AgentFile {
            n, at, from, to, ..
        }) => ChatEntry::Agent {
            n: *n,
            at: *at,
            from: *from,
            to: *to,
        },
    }
}

/// `GET /api/chats/{id}`: up to `limit` entries with numbers below `before` (all when `None`),
/// oldest first. `earlier` says older entries exist. Reads only the files of the page: entry
/// numbers run from 1 to `chat.last`.
pub(crate) fn view(
    data: &DataDir,
    chats: &Chats,
    chat: &Chat,
    before: Option<u32>,
    limit: usize,
) -> io::Result<ChatView> {
    let dir = chat_dir(data, chat.file.id);
    let end = before.map_or(chat.last, |b| b.saturating_sub(1).min(chat.last));
    let start = end.saturating_sub(u32::try_from(limit).unwrap_or(u32::MAX));
    let entries = (start + 1..=end)
        .map(|n| {
            let e = match chats.pending.get(&(chat.file.id, n)) {
                Some(t) => ChatEntry::Turn(turn_of(t)),
                None => entry_view(&read_entry(&dir, n)?),
            };
            Ok(match e {
                ChatEntry::Turn(t) => ChatEntry::Turn(chat.live(t)),
                e => e,
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(ChatView {
        chat: chat.head(),
        earlier: start > 0,
        entries,
    })
}

/// Lower case of `s`, per character, so that `snippet` finds the same positions in the text.
fn lower(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

/// Searches `plan` for `text`, case-blind, part of a word (R8.1). Reads the chat files, so it runs
/// off the core lock. A chat that can't be read now is named as unreadable.
pub fn search(plan: &SearchPlan, text: &str) -> Hits {
    let mut out = Hits {
        hits: Vec::new(),
        unreadable: plan.unreadable.clone(),
    };
    let needle = lower(text.trim());
    if needle.is_empty() {
        return out;
    }
    for head in &plan.heads {
        if lower(&head.title).contains(needle.as_str()) {
            out.hits
                .push(hit(head, HitWhere::Title, None, &head.title, &needle));
        }
        let Ok(entries) = entries_now(&plan.root.join(head.id.to_string()), head.id, &plan.held)
        else {
            out.unreadable.push(Unreadable {
                id: head.id,
                archived: head.archived_at.is_some(),
            });
            continue;
        };
        for (i, e) in entries.iter().enumerate() {
            let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
            let parts = match e {
                EntryFile::Turn(t) => {
                    let mut p = vec![(HitWhere::Question, &*t.question.text)];
                    p.extend(t.notes.iter().map(|x| (HitWhere::Note, &*x.text)));
                    p.extend(t.answer.iter().map(|a| (HitWhere::Answer, &*a.text)));
                    p
                }
                EntryFile::Agent(_) => Vec::new(),
            };
            for (place, part) in parts {
                if lower(part).contains(needle.as_str()) {
                    out.hits.push(hit(head, place, Some(n), part, &needle));
                }
            }
        }
    }
    out
}

/// At most `SNIPPET_MAX` characters of `text` around its first match of `needle` (lower case, as
/// `lower` makes it). The match stays inside unless it is longer than the snippet.
fn snippet(text: &str, needle: &str) -> Box<str> {
    let chars: Vec<char> = text.chars().collect();
    let mut low = String::new();
    // Per byte of `low`: the character of `text` it came from.
    let mut owner = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        for l in c.to_lowercase() {
            low.push(l);
            owner.extend(std::iter::repeat_n(i, l.len_utf8()));
        }
    }
    let Some(pos) = low.find(needle) else {
        return chars.iter().take(SNIPPET_MAX).collect::<String>().into();
    };
    let (first, last) = (owner[pos], owner[pos + needle.len() - 1]);
    let width = last - first + 1;
    let start = first
        .saturating_sub(SNIPPET_MAX.saturating_sub(width) / 2)
        .min(chars.len().saturating_sub(SNIPPET_MAX));
    let end = (start + SNIPPET_MAX).min(chars.len());
    chars[start..end].iter().collect::<String>().into()
}

fn hit(head: &ChatHead, place: HitWhere, entry: Option<u32>, text: &str, needle: &str) -> Hit {
    Hit {
        chat: head.id,
        title: head.title.clone(),
        archived: head.archived_at.is_some(),
        changed_at: head.changed_at,
        archived_at: head.archived_at,
        place,
        entry,
        snippet: snippet(text, needle),
    }
}

impl Chats {
    pub(crate) fn get(&self, id: ChatId) -> Option<&Chat> {
        self.chats.get(&id)
    }

    /// The turn `n` as it is now: from memory when its last state is not on disk.
    pub(crate) fn turn(&self, data: &DataDir, id: ChatId, n: u32) -> io::Result<TurnFile> {
        match self.pending.get(&(id, n)) {
            Some(t) => Ok(t.clone()),
            None => read_turn(data, id, n),
        }
    }

    /// The entries of a chat as they are now, oldest first.
    pub(crate) fn entries(&self, data: &DataDir, id: ChatId) -> io::Result<Vec<EntryFile>> {
        entries_now(&chat_dir(data, id), id, &self.pending)
    }

    /// Ids of the chats whose newest turn runs, oldest question first.
    pub(crate) fn waiting(&self) -> Vec<ChatId> {
        let mut v: Vec<_> = self
            .chats
            .iter()
            .filter_map(|(id, c)| Some((c.asked()?, *id)))
            .collect();
        v.sort_unstable();
        v.into_iter().map(|(_, id)| id).collect()
    }

    /// Notes whether the newest turn waits for a place, and its terminal. `true` when it changed.
    pub(crate) fn set_live(&mut self, id: ChatId, queued: bool, terminal: Option<Handle>) -> bool {
        let Some(c) = self.chats.get_mut(&id) else {
            return false;
        };
        let new = (queued, terminal) != (c.queued, c.terminal);
        (c.queued, c.terminal) = (queued, terminal);
        new
    }

    /// Writes the held turns of chat `id`, oldest first, up to the first that fails. No change of
    /// the chat: its times and its place in the list stay.
    fn store_held(&mut self, data: &DataDir, id: ChatId) -> io::Result<()> {
        while let Some((&at, t)) = self.pending.range((id, 0)..=(id, u32::MAX)).next() {
            store_entry(
                data,
                &id.to_string(),
                at.1,
                &EntryFile::Turn(Box::new(t.clone())),
            )?;
            self.pending.remove(&at);
        }
        Ok(())
    }

    /// Tries the held turns of every chat once. Silent: the change that failed was logged.
    pub(crate) fn store_all_held(&mut self, data: &DataDir) {
        let mut ids: Vec<ChatId> = self.pending.keys().map(|(id, _)| *id).collect();
        ids.dedup();
        for id in ids {
            let _ = self.store_held(data, id);
        }
    }

    /// Whether a turn is not on disk as it is now.
    pub(crate) fn holds(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Takes a turn that could not be written into memory, until `store_held` writes it.
    pub(crate) fn hold(&mut self, id: ChatId, t: TurnFile, now: Millis) {
        let e = EntryFile::Turn(Box::new(t.clone()));
        if let Some(c) = self.chats.get_mut(&id) {
            c.apply(t.n, &e, None, now);
        }
        self.pending.insert((id, t.n), t);
    }

    /// Whether the chat `id` is in the folders but can't be read.
    pub(crate) fn is_unreadable(&self, id: ChatId) -> bool {
        self.unreadable.iter().any(|u| u.id == id)
    }

    /// The record of a stored key, if any.
    pub(crate) fn keyed(&self, key: &str) -> Option<&KeyRec> {
        self.keys.get(key)
    }

    /// Takes a stored key into memory, after its write succeeded.
    pub(crate) fn keep(&mut self, key: &str, rec: KeyRec) {
        self.keys.insert(key.into(), rec);
    }

    /// Queues the title run of a first question, behind the others.
    pub(crate) fn queue_title(&mut self, job: TitleJob) {
        self.titles.push_back(job);
    }

    /// The oldest queued title run, taken out of the queue.
    pub fn next_title(&mut self) -> Option<TitleJob> {
        self.titles.pop_front()
    }

    /// Whether a chat, a damaged one or a folder already has `id`.
    fn taken(&self, data: &DataDir, id: ChatId) -> bool {
        self.chats.contains_key(&id)
            || self.unreadable.iter().any(|u| u.id == id)
            || chat_dir(data, id).exists()
    }

    /// A new chat id from entropy, not taken (section 4).
    pub(crate) fn draw(&self, data: &DataDir, entropy: &dyn Entropy) -> Result<ChatId, CoreError> {
        for _ in 0..TRIES {
            let mut raw = [0u8; 5];
            if !entropy.try_fill(&mut raw) {
                return Err(CoreError::Unavailable("entropy"));
            }
            let id = ChatId::from_raw(raw);
            if !self.taken(data, id) {
                return Ok(id);
            }
        }
        Err(CoreError::Rule(RuleError::IdCollision))
    }

    /// Heads of the active chats, or of the archived ones with `archived`, newest change first.
    pub(crate) fn listed(&self, archived: bool) -> Vec<ChatHead> {
        let mut heads: Vec<ChatHead> = self
            .chats
            .values()
            .filter(|c| c.file.archived_at.is_some() == archived)
            .map(Chat::head)
            .collect();
        heads.sort_by(|a, b| b.changed_at.cmp(&a.changed_at).then(a.id.cmp(&b.id)));
        heads
    }

    /// Whether the unreadable chat `id` is archived; `None` when no unreadable chat has `id`.
    pub(crate) fn unreadable_archived(&self, id: ChatId) -> Option<bool> {
        self.unreadable
            .iter()
            .find(|u| u.id == id)
            .map(|u| u.archived)
    }

    /// Unreadable chats of the same kind as `listed`.
    pub(crate) fn unreadable(&self, archived: bool) -> Vec<Unreadable> {
        self.unreadable
            .iter()
            .filter(|u| u.archived == archived)
            .cloned()
            .collect()
    }

    /// The search plan: active chats, and archived ones with `with_archived`.
    pub(crate) fn plan(&self, data: &DataDir, with_archived: bool) -> SearchPlan {
        let mut heads = self.listed(false);
        if with_archived {
            heads.extend(self.listed(true));
        }
        SearchPlan {
            root: data.0.join(DIR),
            heads,
            unreadable: self
                .unreadable
                .iter()
                .filter(|u| with_archived || !u.archived)
                .cloned()
                .collect(),
            held: self.pending.clone(),
        }
    }

    /// Stores a new chat: folder `tmp-<id>` with its head and first entry, renamed when complete.
    pub(crate) fn create(
        &mut self,
        data: &DataDir,
        file: ChatFile,
        first: Option<&EntryFile>,
    ) -> io::Result<()> {
        let root = data.0.join(DIR);
        if !root.is_dir() {
            make_dir(&root)?;
        }
        stage(data, &file, first)?;
        let entries: Vec<EntryFile> = first.cloned().into_iter().collect();
        self.chats.insert(file.id, summarize(file, &entries));
        Ok(())
    }

    /// Writes entry `n`, then the head when it changes, and takes both into memory. Held turns go
    /// first, so no entry is on disk before an older one; if one can't be written, this fails. If the head
    /// write fails, the new entry file is removed and nothing changes.
    pub(crate) fn write_entry(
        &mut self,
        data: &DataDir,
        id: ChatId,
        n: u32,
        e: &EntryFile,
        head: Option<&ChatFile>,
        now: Millis,
    ) -> io::Result<()> {
        let folder = id.to_string();
        if self.pending.range((id, 0)..(id, n)).next().is_some() {
            self.store_held(data, id)?;
        }
        store_entry(data, &folder, n, e)?;
        self.pending.remove(&(id, n));
        if let Some(h) = head
            && let Err(err) = store_head(data, &folder, h)
        {
            // shortcut: a failed remove leaves the refused entry, which loads as a turn after a restart.
            let _ = fs::remove_file(data.0.join(rel(&folder, &entry_name(n))));
            return Err(err);
        }
        if let Some(c) = self.chats.get_mut(&id) {
            c.apply(n, e, head, now);
        }
        Ok(())
    }

    /// Writes the head alone, after the held turns, and takes it into memory. `now` moves `changed`; `None` (seen) does not.
    pub(crate) fn write_head(
        &mut self,
        data: &DataDir,
        file: ChatFile,
        now: Option<Millis>,
    ) -> io::Result<()> {
        self.store_held(data, file.id)?;
        store_head(data, &file.id.to_string(), &file)?;
        if let Some(c) = self.chats.get_mut(&file.id) {
            c.file = file;
            if let Some(now) = now {
                c.changed = c.changed.max(now);
            }
        }
        Ok(())
    }

    /// Removes a chat's folder: renamed to `tmp-<id>` first, so a crash leaves no half chat.
    pub(crate) fn remove(&mut self, data: &DataDir, id: ChatId) -> io::Result<()> {
        let root = data.0.join(DIR);
        let tmp = root.join(format!("{TMP}{id}"));
        fs::rename(root.join(id.to_string()), &tmp)?;
        if let Err(e) = fs::remove_dir_all(&tmp) {
            eprintln!("pernixd: chat {id}: {e}");
        }
        self.chats.remove(&id);
        self.unreadable.retain(|u| u.id != id);
        self.keys.retain(|_, r| r.id != id);
        self.pending.retain(|(c, _), _| *c != id);
        self.titles.retain(|j| j.chat != id);
        Ok(())
    }
}

/// Builds the folder `tmp-<id>` of a new chat and renames it to `<id>`.
fn stage(data: &DataDir, file: &ChatFile, first: Option<&EntryFile>) -> io::Result<()> {
    let root = data.0.join(DIR);
    let (id, tmp) = (file.id.to_string(), format!("{TMP}{}", file.id));
    make_dir(&root.join(&tmp))?;
    let written = store_head(data, &tmp, file).and_then(|()| match first {
        Some(e) => store_entry(data, &tmp, 1, e),
        None => Ok(()),
    });
    let done = written.and_then(|()| fs::rename(root.join(&tmp), root.join(&id)));
    if done.is_err() {
        let _ = fs::remove_dir_all(root.join(&tmp));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_cuts_at_a_word() {
        assert_eq!(
            &*first_words("  Where is the limit?\nmore"),
            "Where is the limit?"
        );
        let long = format!("{} tail", "word ".repeat(20));
        let t = first_words(&long);
        assert!(t.chars().count() <= TITLE_MAX && !t.ends_with(' '));
        assert_eq!(&*first_words("\n  \n"), "");
    }

    #[test]
    fn entry_names_are_strict() {
        assert_eq!(entry_number(OsStr::new("000012.json")), Some(12));
        assert_eq!(entry_number(OsStr::new("12.json")), None);
        assert_eq!(entry_number(OsStr::new("000012.json.tmp")), None);
        assert_eq!(entry_number(OsStr::new("00001x.json")), None);
    }

    #[test]
    fn snippet_keeps_the_match_inside() {
        let text = format!("{}Limit{}", "a".repeat(200), "b".repeat(200));
        let s = snippet(&text, &lower("limit"));
        assert_eq!(s.chars().count(), SNIPPET_MAX);
        assert!(s.contains("Limit"));
        assert_eq!(&*snippet("Short LIMIT", &lower("limit")), "Short LIMIT");
        // Lower case that grows a character does not move the match.
        let grow = format!("{}Ab", "İ".repeat(150));
        assert!(snippet(&grow, "ab").contains("Ab"));
    }
}
