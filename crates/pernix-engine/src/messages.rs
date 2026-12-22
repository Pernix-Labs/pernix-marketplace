//! Foreman messages on disk and in memory (foreman-messages C2): `<data>/messages/<id>/` with
//! `message.json` and its images. Every change is written first, then taken into memory.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use pernix_model::text::{check_file_name, check_message_note, check_message_text};
use pernix_model::wire::{
    AnswerMessage, FinishMessage, MessageAnswerView, MessageAskView, MessageEvent,
    MessageEventKind, MessageImageView, MessageResultView, MessageView, Staged, SubmitMessage,
};
use pernix_model::{
    Action, Actor, Channel, IdemKey, ImageReject, ItemId, MediaType, Message, MessageAnswer,
    MessageAsk, MessageId, MessageImage, MessageKind, MessageRefusal, MessageResult, MessageState,
    Millis, Role, RuleError, TextError,
};
use pernix_store::StoreError;

use crate::clock::Entropy;
use crate::core::{CoreError, DataDir, Render, millis_time};
use crate::kind::SUMMARY_MAX;
use crate::roots::write_atomic;
use crate::sched::STAGING_TTL_MS;
use crate::watch::NO_ITEM;

const DIR: &str = "messages";
const FILE: &str = "message.json";
/// Folder prefix of a submit being written or a message being deleted; load removes it.
const TMP: &str = "tmp-";
/// Draws for an id that is not taken.
const TRIES: usize = 4;

/// Every unfinished message, oldest first, and the key of each submit. A finished message is
/// deleted with its images: the items it led to keep their own record.
#[derive(Debug, Default)]
pub struct Messages {
    list: Vec<Message>,
    keys: HashMap<IdemKey, MessageId>,
    /// Finished this run, so a retry replays; a restart drops them.
    // shortcut: a submit retry after a finish and a pernixd restart stores the message again,
    // keep finished keys on disk for a bounded time if lost responses show up in practice.
    done: HashMap<MessageId, Message>,
}

fn rule(e: RuleError) -> CoreError {
    CoreError::Rule(e)
}

fn text_error(e: TextError) -> CoreError {
    rule(RuleError::Text(e))
}

fn refused(code: MessageRefusal) -> CoreError {
    rule(RuleError::Message { code })
}

/// A failed read or write: logged, and `unavailable` to the caller.
fn failed(e: impl std::fmt::Debug) -> CoreError {
    eprintln!("pernixd: messages: {e:?}");
    CoreError::Unavailable(DIR)
}

fn not_allowed(actor: &Actor) -> CoreError {
    rule(RuleError::ActorNotAllowed {
        role: match actor {
            Actor::Human => Role::H,
            Actor::Agent(a) if a.foreman => Role::FM,
            Actor::Agent(_) => Role::AG,
            Actor::System => Role::SYS,
        },
        action: Action::HandleMessage,
    })
}

/// Submit and answer: the human in the web app only (R3.6).
pub(crate) fn only_human(actor: &Actor, channel: Channel) -> Result<(), CoreError> {
    match (actor, channel) {
        (Actor::Human, Channel::Ui) => Ok(()),
        _ => Err(not_allowed(actor)),
    }
}

/// Ask and finish: the foreman only (R6.6).
pub(crate) fn only_foreman(actor: &Actor) -> Result<(), CoreError> {
    match actor {
        Actor::Agent(a) if a.foreman => Ok(()),
        _ => Err(not_allowed(actor)),
    }
}

fn staging(data: &DataDir) -> PathBuf {
    data.0.join(DIR).join("staged")
}

fn image_name(n: usize, media: &MediaType) -> String {
    let ext = match media {
        MediaType::Png => "png",
        MediaType::Jpeg => "jpg",
        MediaType::Gif => "gif",
        MediaType::Webp => "webp",
        MediaType::Markdown | MediaType::Other(_) => "bin",
    };
    format!("image-{n}.{ext}")
}

/// `<data>/messages/<id>/image-<n>.<ext>`, `n` from 1.
fn image_path(data: &DataDir, id: MessageId, n: usize, media: &MediaType) -> PathBuf {
    let dir = data.0.join(DIR).join(id.to_string());
    dir.join(image_name(n, media))
}

/// Makes the entries of `dir` durable.
#[cfg(unix)]
fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps, reason = "same signature as on unix")]
fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// Writes `message.json` into `messages/<folder>/`, durable on return.
fn write_record(data: &DataDir, folder: &str, m: &Message) -> io::Result<()> {
    let json = serde_json::to_string(m)?;
    write_atomic(data, &format!("{DIR}/{folder}/{FILE}"), &json)?;
    sync_dir(&data.0.join(DIR).join(folder))
}

fn read_record(dir: &Path, id: MessageId) -> io::Result<Message> {
    let m: Message = serde_json::from_slice(&fs::read(dir.join(FILE))?)?;
    if m.id != id {
        return Err(io::Error::other("record of another message"));
    }
    Ok(m)
}

/// Copies staged bytes: a crash leaves them staged for the retry.
fn copy_image(staged: &Path, dest: &Path) -> Result<(), CoreError> {
    let mut from = File::open(staged).map_err(|e| match e.kind() {
        ErrorKind::NotFound => CoreError::BadRequest("upload-expired"),
        _ => failed(e),
    })?;
    let mut to = File::create(dest).map_err(failed)?;
    io::copy(&mut from, &mut to).map_err(failed)?;
    to.sync_all().map_err(failed)
}

/// Each image is what its upload recorded.
fn check_images(data: &DataDir, req: &SubmitMessage) -> Result<(), CoreError> {
    for a in &req.images {
        check_file_name(&a.name).map_err(text_error)?;
        let seen = pernix_store::staged(&staging(data), &a.hash).map_err(|e| match e {
            StoreError::Io {
                kind: ErrorKind::NotFound,
                ..
            } => CoreError::BadRequest("upload-expired"),
            e => failed(e),
        })?;
        match seen {
            Some((m, s)) if m == a.media && s.size == a.size && s.lines == a.lines => {}
            _ => return Err(CoreError::BadRequest("attachment")),
        }
    }
    Ok(())
}

/// Deletes uploads that were never submitted, 24 h after their last upload.
pub(crate) fn sweep(data: &DataDir, now: Millis) {
    let cut = millis_time(Millis(now.0.saturating_sub(STAGING_TTL_MS)));
    if let Err(e) = pernix_store::sweep(&staging(data), cut) {
        eprintln!("pernixd: messages: {e:?}");
    }
}

/// Stages the bytes of one image.
pub(crate) fn stage(data: &DataDir, bytes: &[u8], media: &MediaType) -> Result<Staged, CoreError> {
    if !media.is_image() {
        return Err(rule(RuleError::ImageRejected {
            reason: ImageReject::MediaType,
        }));
    }
    let s = pernix_store::stage(&staging(data), bytes, media).map_err(|e| match e {
        StoreError::Io { .. } => failed(e),
        e => CoreError::Store(e),
    })?;
    Ok(Staged {
        hash: s.hash,
        size: s.size,
        lines: s.lines,
        media: media.clone(),
    })
}

/// Whether `key` is a retry of a step `m` already holds: `same` = with this content.
fn replay(m: &Message, key: &IdemKey, same: bool) -> Result<bool, CoreError> {
    let used = m.key == *key
        || m.result.as_ref().is_some_and(|r| r.key == *key)
        || m.asks
            .iter()
            .any(|a| a.key == *key || a.answer.as_ref().is_some_and(|x| x.key == *key));
    match (used, same) {
        (true, false) => Err(rule(RuleError::IdempotencyConflict)),
        (used, _) => Ok(used),
    }
}

impl Messages {
    /// Reads every record; drops submits cut short and expired uploads. An unreadable record is
    /// logged and skipped, its folder stays.
    pub(crate) fn load(data: &DataDir, now: Millis) -> Messages {
        sweep(data, now);
        let mut all = Messages::default();
        let root = data.0.join(DIR);
        let warn = |p: &Path, e: &io::Error| eprintln!("pernixd: message {}: {e}", p.display());
        let entries = match fs::read_dir(&root) {
            Ok(d) => d,
            Err(e) => {
                if e.kind() != ErrorKind::NotFound {
                    warn(&root, &e);
                }
                return all;
            }
        };
        for e in entries.flatten() {
            let (path, name) = (e.path(), e.file_name());
            let name = name.to_string_lossy();
            if name.starts_with(TMP) {
                if let Err(e) = fs::remove_dir_all(&path) {
                    warn(&path, &e);
                }
            } else if let Ok(id) = MessageId::parse(&name) {
                match read_record(&path, id) {
                    // Finished before deletion existed, or a crash between finish and delete.
                    Ok(m) if m.result.is_some() => {
                        if let Err(e) = remove(data, id) {
                            warn(&path, &e);
                        }
                    }
                    Ok(m) => all.list.push(m),
                    Err(e) => warn(&path, &e),
                }
            }
        }
        all.list.sort_by_key(|m| (m.at, m.id));
        all.keys = all.list.iter().map(|m| (m.key, m.id)).collect();
        all
    }

    pub(crate) fn get(&self, id: MessageId) -> Result<&Message, CoreError> {
        let m = self.list.iter().find(|m| m.id == id);
        m.ok_or(CoreError::NoEntry("message"))
    }

    /// An unfinished message, else one finished this run.
    pub(crate) fn get_or_finished(&self, id: MessageId) -> Result<&Message, CoreError> {
        self.get(id).or_else(|e| self.done.get(&id).ok_or(e))
    }

    pub(crate) fn unfinished(&self) -> impl Iterator<Item = &Message> {
        self.list.iter()
    }

    /// Messages whose question waits for the human.
    pub(crate) fn questions(&self) -> usize {
        self.list
            .iter()
            .filter(|m| m.state() == MessageState::Question)
            .count()
    }

    /// Question, then waiting, each newest first.
    pub(crate) fn listed(&self) -> Vec<&Message> {
        let of = |s| self.list.iter().rev().filter(move |m| m.state() == s);
        of(MessageState::Question)
            .chain(of(MessageState::Waiting))
            .collect()
    }

    /// Stores a new message; `false` = a retry of a stored one.
    pub(crate) fn submit(
        &mut self,
        data: &DataDir,
        entropy: &dyn Entropy,
        now: Millis,
        req: SubmitMessage,
        key: IdemKey,
    ) -> Result<(MessageId, bool), CoreError> {
        if let Some(&id) = self.keys.get(&key) {
            let m = self.get_or_finished(id)?;
            let images = m.images.len() == req.images.len()
                && m.images.iter().zip(&req.images).all(|(a, b)| {
                    a.name == b.name && a.media == b.media && a.size == b.size && a.hash == b.hash
                });
            let same = m.kind == req.kind && *m.text == *req.text && m.project == req.project;
            replay(m, &key, same && images)?;
            return Ok((id, false));
        }
        check_message_text(&req.text).map_err(text_error)?;
        check_images(data, &req)?;
        let id = self.draw(data, entropy)?;
        let m = Message {
            id,
            key,
            kind: req.kind,
            at: now,
            project: req.project,
            text: req.text.into(),
            images: req
                .images
                .into_iter()
                .map(|a| MessageImage {
                    name: a.name,
                    media: a.media,
                    size: a.size,
                    hash: a.hash,
                })
                .collect(),
            asks: Vec::new(),
            result: None,
        };
        store_new(data, &m)?;
        self.keys.insert(key, id);
        self.list.push(m);
        Ok((id, true))
    }

    /// An id no message and no folder has.
    fn draw(&self, data: &DataDir, entropy: &dyn Entropy) -> Result<MessageId, CoreError> {
        for _ in 0..TRIES {
            let mut raw = [0u8; 5];
            if !entropy.try_fill(&mut raw) {
                return Err(CoreError::Unavailable("entropy"));
            }
            let id = MessageId::from_raw(raw);
            if self.get(id).is_err() && !data.0.join(DIR).join(id.to_string()).exists() {
                return Ok(id);
            }
        }
        Err(rule(RuleError::IdCollision))
    }

    /// The foreman's question; `false` = a retry.
    pub(crate) fn ask(
        &mut self,
        data: &DataDir,
        now: Millis,
        id: MessageId,
        text: &str,
        key: IdemKey,
    ) -> Result<bool, CoreError> {
        let m = self.get_or_finished(id)?;
        let same = m.asks.iter().any(|a| a.key == key && *a.text == *text);
        if replay(m, &key, same)? {
            return Ok(false);
        }
        check_message_note(text).map_err(text_error)?;
        match m.state() {
            MessageState::Waiting => {}
            MessageState::Question => return Err(refused(MessageRefusal::QuestionOpen)),
            MessageState::Done => return Err(refused(MessageRefusal::Done)),
        }
        let mut next = m.clone();
        next.asks.push(MessageAsk {
            key,
            at: now,
            text: text.into(),
            answer: None,
        });
        self.replace(data, next)
    }

    /// The human's answer to question `req.ask`; `false` = a retry.
    pub(crate) fn answer(
        &mut self,
        data: &DataDir,
        now: Millis,
        id: MessageId,
        req: &AnswerMessage,
        key: IdemKey,
    ) -> Result<bool, CoreError> {
        let m = self.get_or_finished(id)?;
        let ix = usize::try_from(req.ask).ok().and_then(|n| n.checked_sub(1));
        let old = ix.and_then(|i| m.asks.get(i)?.answer.as_ref());
        let same = old.is_some_and(|a| a.key == key && *a.text == *req.text);
        if replay(m, &key, same)? {
            return Ok(false);
        }
        check_message_note(&req.text).map_err(text_error)?;
        if m.state() == MessageState::Done {
            return Err(refused(MessageRefusal::Done));
        }
        let mut next = m.clone();
        let last = next.asks.len().checked_sub(1);
        match next.asks.last_mut() {
            Some(a) if a.answer.is_none() && ix == last => {
                a.answer = Some(MessageAnswer {
                    key,
                    at: now,
                    text: req.text.as_str().into(),
                });
            }
            _ => return Err(refused(MessageRefusal::NoQuestion)),
        }
        self.replace(data, next)
    }

    /// The foreman's result, also while a question is open: returns the message, then deletes it.
    pub(crate) fn finish(
        &mut self,
        data: &DataDir,
        now: Millis,
        id: MessageId,
        req: FinishMessage,
        key: IdemKey,
        exists: impl Fn(ItemId) -> bool,
    ) -> Result<Message, CoreError> {
        let m = self.get_or_finished(id)?;
        let r = m.result.as_ref();
        let same = r.is_some_and(|r| r.key == key && *r.text == *req.text && r.items == req.items);
        if replay(m, &key, same)? {
            return Ok(m.clone());
        }
        if r.is_some() {
            return Err(refused(MessageRefusal::Done));
        }
        check_message_note(&req.text).map_err(text_error)?;
        if let Some(&it) = req.items.iter().find(|i| !exists(**i)) {
            return Err(rule(RuleError::UnknownItem(it)));
        }
        let mut next = m.clone();
        next.result = Some(MessageResult {
            key,
            at: now,
            text: req.text.into(),
            items: req.items,
        });
        // Written first: a crash before the delete leaves a done record that load deletes.
        write_record(data, &id.to_string(), &next).map_err(failed)?;
        remove(data, id).map_err(failed)?;
        self.list.retain(|m| m.id != id);
        self.done.insert(id, next.clone());
        Ok(next)
    }

    /// Writes `next`, then takes it in place of its old state. Always `true`: a change.
    fn replace(&mut self, data: &DataDir, next: Message) -> Result<bool, CoreError> {
        write_record(data, &next.id.to_string(), &next).map_err(failed)?;
        if let Some(m) = self.list.iter_mut().find(|m| m.id == next.id) {
            *m = next;
        }
        Ok(true)
    }

    /// The bytes and media type of image `n`, from 1.
    pub(crate) fn image(
        &self,
        data: &DataDir,
        id: MessageId,
        n: u32,
    ) -> Result<(File, MediaType), CoreError> {
        let m = self.get(id)?;
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        let image = n.checked_sub(1).and_then(|i| m.images.get(i));
        let media = &image.ok_or(CoreError::NoEntry("image"))?.media;
        let f = File::open(image_path(data, id, n, media)).map_err(failed)?;
        Ok((f, media.clone()))
    }
}

/// Deletes `messages/<id>/`: renamed to a submit leftover first, so a crash mid-delete leaves
/// a folder load drops. Only a failed rename is an error: after it the message is gone.
fn remove(data: &DataDir, id: MessageId) -> io::Result<()> {
    let root = data.0.join(DIR);
    let tmp = root.join(format!("{TMP}{id}"));
    fs::rename(root.join(id.to_string()), &tmp)?;
    if let Err(e) = sync_dir(&root).and_then(|()| fs::remove_dir_all(&tmp)) {
        eprintln!("pernixd: message {}: {e}", tmp.display());
    }
    Ok(())
}

/// "Submit write": the folder appears whole under its name, or not at all.
fn store_new(data: &DataDir, m: &Message) -> Result<(), CoreError> {
    let root = data.0.join(DIR);
    let folder = format!("{TMP}{}", m.id);
    let (tmp, dest) = (root.join(&folder), root.join(m.id.to_string()));
    let write = || {
        fs::create_dir_all(&tmp).map_err(failed)?;
        for (i, a) in m.images.iter().enumerate() {
            let staged = pernix_store::staged_path(&staging(data), &a.hash);
            copy_image(&staged, &tmp.join(image_name(i + 1, &a.media)))?;
        }
        write_record(data, &folder, m).map_err(failed)?;
        fs::rename(&tmp, &dest).map_err(failed)?;
        sync_dir(&root)
            .and_then(|()| sync_dir(&data.0))
            .map_err(failed)
    };
    write().inspect_err(|_| {
        // The caller is told it failed, so a restart must not bring it back beside its retry.
        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&dest);
    })
}

/// The watch events of `m`: the message, then each answer (C3).
pub(crate) fn events(m: &Message) -> impl Iterator<Item = MessageEvent> + '_ {
    let event = |n: usize, at, kind, text: &str| MessageEvent {
        id: m.id,
        n: u32::try_from(n).unwrap_or(u32::MAX),
        at,
        kind,
        summary: summary(m.kind, text),
    };
    let answers = m.asks.iter().enumerate().filter_map(move |(i, a)| {
        let a = a.answer.as_ref()?;
        Some(event(i + 1, a.at, MessageEventKind::MessageAnswer, &a.text))
    });
    std::iter::once(event(0, m.at, MessageEventKind::Message, &m.text)).chain(answers)
}

/// `<message kind>: <text start>` on one line.
fn summary(kind: MessageKind, text: &str) -> String {
    let kind = match kind {
        MessageKind::NewItem => "new-item: ",
        MessageKind::Settings => "settings: ",
    };
    kind.chars()
        .chain(text.trim_start().chars())
        .take(SUMMARY_MAX)
        .map(|c| match c {
            '\r' | '\n' | '\t' => ' ',
            c => c,
        })
        .collect()
}

/// Image paths on every channel but the web app's (C5), while the files exist: a finished
/// message is deleted.
pub(crate) fn view(
    data: &DataDir,
    m: &Message,
    channel: Channel,
    render: Render<'_>,
) -> MessageView {
    let paths = channel != Channel::Ui && m.result.is_none();
    let mut html = |s: &str| render(s, NO_ITEM).to_string();
    MessageView {
        id: m.id,
        kind: m.kind,
        state: m.state(),
        at: m.at,
        project: m.project,
        text: m.text.to_string(),
        text_html: html(&m.text),
        images: m
            .images
            .iter()
            .zip(1u32..)
            .enumerate()
            .map(|(i, (a, n))| MessageImageView {
                n,
                name: a.name.to_string(),
                media: a.media.clone(),
                size: a.size,
                path: paths.then(|| {
                    let p = image_path(data, m.id, i + 1, &a.media);
                    p.to_string_lossy().into_owned()
                }),
            })
            .collect(),
        asks: m
            .asks
            .iter()
            .map(|a| MessageAskView {
                at: a.at,
                text: a.text.to_string(),
                html: html(&a.text),
                answer: a.answer.as_ref().map(|x| MessageAnswerView {
                    at: x.at,
                    text: x.text.to_string(),
                }),
            })
            .collect(),
        result: m.result.as_ref().map(|r| MessageResultView {
            at: r.at,
            text: r.text.to_string(),
            html: html(&r.text),
            items: r.items.clone(),
        }),
    }
}
