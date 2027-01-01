//! Help chats on disk and in memory (Help chats 1, design sections 4 and 5): `<data>/chats/<id>/`
//! with `chat.json` and one `<n>.json` per entry. Every change is written first, then taken into
//! memory. Memory keeps each chat's head and what its `ChatHead` needs; entries are read on demand.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use pernix_model::chat::{
    AgentFile, Author, ChatEntry, ChatFile, ChatHead, ChatId, ChatQuestion, ChatView, EntryFile,
    Hit, HitWhere, Turn, TurnFile, TurnState,
};
use pernix_model::wire::WaitKind;
use pernix_model::{Millis, RuleError};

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Newest {
    n: u32,
    state: TurnState,
    wait: Option<WaitKind>,
}

/// A chat that can't be read. `archived` is known only when its head can be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub id: ChatId,
    pub archived: bool,
}

/// Every chat in memory: readable ones by id, unreadable ones named and left alone.
#[derive(Debug, Default)]
pub struct Chats {
    chats: BTreeMap<ChatId, Chat>,
    unreadable: Vec<Unreadable>,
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
    /// The head as `GET /api/chats` shows it. `terminal` is set by the lane (Help chats 2).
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
            terminal: None,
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

    /// Notes entry `n` of the chat; the newest turn is the one with the highest number.
    fn note(&mut self, n: u32, e: &EntryFile) {
        self.last = self.last.max(n);
        if let EntryFile::Turn(t) = e {
            if self.newest.is_none_or(|x| x.n <= n) {
                self.newest = Some(Newest {
                    n,
                    state: t.state,
                    wait: t.wait,
                });
            }
            if answered(t.state) {
                self.answered = self.answered.max(n);
            }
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
fn summarize(file: ChatFile, entries: &[EntryFile]) -> Chat {
    let mut chat = Chat {
        last: 0,
        changed: file
            .created_at
            .max(file.archived_at.unwrap_or(file.created_at)),
        newest: None,
        answered: 0,
        file,
    };
    for (i, e) in entries.iter().enumerate() {
        chat.changed = chat.changed.max(entry_at(e));
        chat.note(u32::try_from(i + 1).unwrap_or(u32::MAX), e);
    }
    chat
}

/// The latest time an entry holds: its question, notes and answer, or its change of agent.
fn entry_at(e: &EntryFile) -> Millis {
    match e {
        EntryFile::Agent(a) => a.at,
        EntryFile::Turn(t) => t
            .notes
            .iter()
            .map(|n| n.at)
            .chain(std::iter::once(t.question.at))
            .chain(t.answer.iter().map(|a| a.at))
            .max()
            .unwrap_or(t.question.at),
    }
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

/// Every entry of a chat folder, oldest first. A gap in the numbers or a damaged file fails it.
fn read_entries(dir: &Path) -> io::Result<Vec<EntryFile>> {
    let mut found = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        if let Some(n) = entry_number(&e.file_name()) {
            found.push((n, e.path()));
        }
    }
    found.sort();
    let mut out = Vec::with_capacity(found.len());
    for (i, (n, path)) in found.into_iter().enumerate() {
        if usize::try_from(n).ok() != Some(i + 1) {
            return Err(invalid(format!("entry {} is missing", i + 1)));
        }
        let entry: EntryFile =
            serde_json::from_slice(&fs::read(&path)?).map_err(|e| invalid(e.to_string()))?;
        let (num, v) = match &entry {
            EntryFile::Turn(t) => (t.n, t.v),
            EntryFile::Agent(a) => (a.n, a.v),
        };
        if num != n || v != V {
            return Err(invalid(format!("entry {n} has another number or version")));
        }
        out.push(entry);
    }
    Ok(out)
}

fn read_head(dir: &Path, id: ChatId) -> io::Result<ChatFile> {
    let file: ChatFile =
        serde_json::from_slice(&fs::read(dir.join(HEAD))?).map_err(|e| invalid(e.to_string()))?;
    if file.v != V || file.id != id {
        return Err(invalid("head of another chat or version"));
    }
    Ok(file)
}

fn read_chat(dir: &Path, id: ChatId) -> io::Result<Chat> {
    Ok(summarize(read_head(dir, id)?, &read_entries(dir)?))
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
            Ok(chat) => {
                all.chats.insert(id, chat);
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

/// The answer text as the page shows it until markdown rendering is wired: escaped, in a
/// paragraph.
pub(crate) fn answer_html(text: &str) -> Box<str> {
    let mut out = String::from("<p>");
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out.push_str("</p>");
    out.into()
}

/// A question entry `n`: state `waiting-to-start`, no answer (section 5).
pub(crate) fn question(n: u32, key: &str, now: Millis, text: &str, again: Option<u32>) -> TurnFile {
    TurnFile {
        v: V,
        n,
        key: key.into(),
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

/// A stored turn of chat `id`, entry `n`.
pub(crate) fn read_turn(data: &DataDir, id: ChatId, n: u32) -> io::Result<TurnFile> {
    let all = read_entries(&chat_dir(data, id))?;
    match n
        .checked_sub(1)
        .and_then(|i| all.into_iter().nth(i as usize))
    {
        Some(EntryFile::Turn(t)) => Ok(t),
        _ => Err(invalid("no such turn")),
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
/// oldest first. `earlier` says older entries exist.
pub(crate) fn view(
    data: &DataDir,
    chat: &Chat,
    before: Option<u32>,
    limit: usize,
) -> io::Result<ChatView> {
    let all = read_entries(&chat_dir(data, chat.file.id))?;
    let end = before.map_or(all.len(), |b| {
        usize::try_from(b.saturating_sub(1))
            .unwrap_or(usize::MAX)
            .min(all.len())
    });
    let start = end.saturating_sub(limit);
    Ok(ChatView {
        chat: chat.head(),
        earlier: start > 0,
        entries: all[start..end].iter().map(entry_view).collect(),
    })
}

/// Searches `plan` for `text`, case-blind, part of a word (R8.1). Reads the chat files, so it runs
/// off the core lock. A chat that can't be read now is named as unreadable.
pub fn search(plan: &SearchPlan, text: &str) -> Hits {
    let mut out = Hits {
        hits: Vec::new(),
        unreadable: plan.unreadable.clone(),
    };
    let needle = text.trim().to_lowercase();
    if needle.is_empty() {
        return out;
    }
    for head in &plan.heads {
        if head.title.to_lowercase().contains(&needle) {
            out.hits.push(hit(head, HitWhere::Title, None, &head.title));
        }
        let Ok(entries) = read_entries(&plan.root.join(head.id.to_string())) else {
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
                if part.to_lowercase().contains(&needle) {
                    out.hits.push(hit(head, place, Some(n), part));
                }
            }
        }
    }
    out
}

fn hit(head: &ChatHead, place: HitWhere, entry: Option<u32>, text: &str) -> Hit {
    Hit {
        chat: head.id,
        title: head.title.clone(),
        archived: head.archived_at.is_some(),
        changed_at: head.changed_at,
        archived_at: head.archived_at,
        place,
        entry,
        snippet: text.chars().take(SNIPPET_MAX).collect::<String>().into(),
    }
}

impl Chats {
    pub(crate) fn get(&self, id: ChatId) -> Option<&Chat> {
        self.chats.get(&id)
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

    /// Writes entry `n`, then the head when it changes, and takes both into memory. If the head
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
        store_entry(data, &folder, n, e)?;
        if let Some(h) = head
            && let Err(err) = store_head(data, &folder, h)
        {
            let _ = fs::remove_file(data.0.join(rel(&folder, &entry_name(n))));
            return Err(err);
        }
        if let Some(c) = self.chats.get_mut(&id) {
            c.apply(n, e, head, now);
        }
        Ok(())
    }

    /// Writes the head alone and takes it into memory. `now` moves `changed`; `None` (seen) does not.
    pub(crate) fn write_head(
        &mut self,
        data: &DataDir,
        file: ChatFile,
        now: Option<Millis>,
    ) -> io::Result<()> {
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
}
