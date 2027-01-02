//! `pernix chat` (Help chats, design sections 3 and 6): one request per command to the service,
//! which decides the rights. The CLI reads the arguments, sends one request, and prints the answer.

use std::io::{BufRead, Write};
use std::time::Duration;

use pernix_model::chat::{
    ChatEntry, ChatHead, ChatReply as ReplyBody, ChatSource, ChatView, HelpAgent, HelpView, Hit,
    ReplySource, Turn,
};
use pernix_model::role_agent::RoleAgent;
use pernix_model::text::{check_body, check_quote};
use pernix_model::{AgentName, Effort, ItemId, ModelName};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::Env;
use crate::build::{self, pct};
use crate::cli::{
    Chat, ChatAgent, ChatDelete, ChatList, ChatRead, ChatRef, ChatReply as ReplyArgs, ChatSearch,
    ChatSetup, Global, de,
};
use crate::exit::Local;
use crate::expert::line;
use crate::http::{Head, Method};
use crate::out;
use crate::project::{Daemon, idem_key};

/// How `reply` waits for a service that is down: `tries` attempts, `pause` apart (R14.3). The
/// whole wait is about two minutes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Retry {
    pub tries: u32,
    pub pause: Duration,
}

const REPLY_RETRY: Retry = Retry {
    tries: 120,
    pause: Duration::from_secs(1),
};

/// The streams of one call: stdin (text and the delete prompt), stdout and stderr.
pub struct Io<'a> {
    pub input: &'a mut dyn BufRead,
    /// Stdin is a terminal: `delete` asks before it deletes.
    pub tty: bool,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

/// Runs one `pernix chat` command; the exit code.
pub fn run(a: &Chat, global: &Global, env: &Env, io: &mut Io<'_>) -> u8 {
    run_with(a, global, env, io, REPLY_RETRY)
}

/// [`run`] with the reply wait injected (tests).
pub(crate) fn run_with(a: &Chat, global: &Global, env: &Env, io: &mut Io<'_>, retry: Retry) -> u8 {
    match flow(a, global, env, io, retry) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn flow(a: &Chat, global: &Global, env: &Env, io: &mut Io<'_>, retry: Retry) -> Result<(), u8> {
    // Local inputs first: a delete that is not confirmed sends nothing.
    if let Chat::Delete(del) = a
        && !del.yes
        && !confirmed(del, io)?
    {
        return line(io.out, "Not deleted.");
    }
    let d = Daemon::open(global, env, io.err).ok_or(Local::Unreachable.code())?;
    let json = global.json;
    match a {
        Chat::Setup(s) => setup(&d, s, global, io),
        Chat::New(n) => {
            let text = n.text.as_deref().map(|t| read_text(t, io)).transpose()?;
            let body = NewChat {
                agent: n
                    .agent
                    .agent
                    .map(|a| role(a, n.agent.model, n.agent.effort)),
                text,
            };
            let key = key(global, io.err)?;
            let raw = call(
                &d,
                Method::Post,
                "/api/chats",
                &to_json(&body),
                Some(&key),
                io.err,
            )?;
            if json {
                return raw_out(io.out, &raw);
            }
            let view: ChatView = decode(&raw, io.err)?;
            line(io.out, &view.chat.id.to_string())
        }
        Chat::Send(s) => {
            let body = Text {
                text: read_text(&s.text, io)?,
            };
            let key = key(global, io.err)?;
            let path = format!("{}/messages", chat_path(&s.chat));
            let raw = call(&d, Method::Post, &path, &to_json(&body), Some(&key), io.err)?;
            if json {
                return raw_out(io.out, &raw);
            }
            let turn: Turn = decode(&raw, io.err)?;
            line(
                io.out,
                &format!("Question {} is {}.", turn.n, word(&turn.state)),
            )
        }
        Chat::List(l) => list(&d, l, global, io),
        Chat::Read(r) => read(&d, r, global, env, io),
        Chat::Search(s) => search(&d, s, global, io),
        Chat::Archive(c) => head_write(&d, c, "archive", global, io, "Archived"),
        Chat::Activate(c) => head_write(&d, c, "activate", global, io, "Active"),
        Chat::Stop(c) => {
            let question = newest_turn(&d, &c.chat, io.err)?;
            turn_write(&d, c, "stop", &QuestionNo { question }, global, io)
        }
        Chat::Again(c) => {
            let question = newest_turn(&d, &c.chat, io.err)?;
            turn_write(&d, c, "again", &QuestionNo { question }, global, io)
        }
        Chat::Delete(del) => {
            let key = key(global, io.err)?;
            call(
                &d,
                Method::Delete,
                &chat_path(&del.chat),
                &[],
                Some(&key),
                io.err,
            )?;
            line(io.out, &format!("Deleted {}.", del.chat))
        }
        Chat::Agent(a) => agent(&d, a, global, io),
        Chat::Reply(r) => reply(&d, r, global, io, retry),
    }
}

// ---- setup and status ----

fn setup(d: &Daemon, s: &ChatSetup, global: &Global, io: &mut Io<'_>) -> Result<(), u8> {
    if s.status {
        return status(d, global, io);
    }
    let quote = match &s.quote {
        Some(q) => Some(check(check_quote(q), io)?),
        None => None,
    };
    let body = SetupBody {
        agent: s.agent.map(|a| role(a, s.model, s.effort)),
        quote,
    };
    let key = key(global, io.err)?;
    let raw = call(
        d,
        Method::Post,
        "/api/help/setup",
        &to_json(&body),
        Some(&key),
        io.err,
    )?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    let view: HelpView = decode(&raw, io.err)?;
    line(io.out, &format!("Help is {}.", word(&view.state)))
}

/// `chat setup --status`: the state, then each agent with its reason.
fn status(d: &Daemon, global: &Global, io: &mut Io<'_>) -> Result<(), u8> {
    let raw = call(d, Method::Get, "/api/help", &[], None, io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    let view: HelpView = decode(&raw, io.err)?;
    let raw = call(d, Method::Get, "/api/help/agents", &[], None, io.err)?;
    let agents: Vec<HelpAgent> = decode(&raw, io.err)?;
    line(io.out, &format!("state: {}", word(&view.state)))?;
    if let Some(agent) = &view.agent {
        line(io.out, &format!("agent: {}", agent.as_str()))?;
    }
    if let Some(reason) = &view.reason {
        line(io.out, &format!("reason: {reason}"))?;
    }
    for a in agents {
        let what = match (a.usable, &a.reason) {
            (true, _) => "usable".to_owned(),
            (false, Some(r)) => r.to_string(),
            (false, None) => "not usable".to_owned(),
        };
        line(io.out, &format!("{}: {what}", a.agent.as_str()))?;
    }
    Ok(())
}

// ---- reads ----

fn list(d: &Daemon, l: &ChatList, global: &Global, io: &mut Io<'_>) -> Result<(), u8> {
    let path = if l.archived {
        "/api/chats?archived=true"
    } else {
        "/api/chats"
    };
    let raw = call(d, Method::Get, path, &[], None, io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    let v: ListOut = decode(&raw, io.err)?;
    for h in &v.chats {
        let state = h
            .state
            .as_ref()
            .map_or_else(|| "no question".to_owned(), word);
        line(
            io.out,
            &format!("{}  {}  {state}  {}", h.id, h.agent.agent.as_str(), h.title),
        )?;
    }
    unreadable(&v.unreadable, io.out)
}

/// `chat read`: the entries, then `seen` for the human only, after the print (R13.5, R13.8).
fn read(d: &Daemon, r: &ChatRead, global: &Global, env: &Env, io: &mut Io<'_>) -> Result<(), u8> {
    let path = match r.before {
        Some(before) => format!("{}?before={before}", chat_path(&r.chat)),
        None => chat_path(&r.chat),
    };
    let raw = call(d, Method::Get, &path, &[], None, io.err)?;
    let view: ChatView = decode(&raw, io.err)?;
    if global.json {
        raw_out(io.out, &raw)?;
    } else {
        print_entries(&view, io.out)?;
    }
    let newest = view.chat.last_entry;
    if r.before.is_none() && newest > 0 && build::agent(env).is_none() {
        let key = key(global, io.err)?;
        let body = to_json(&Seen { entry: newest });
        let path = format!("{}/seen", chat_path(&r.chat));
        call(d, Method::Post, &path, &body, Some(&key), io.err)?;
    }
    Ok(())
}

fn print_entries(view: &ChatView, out: &mut dyn Write) -> Result<(), u8> {
    if let (true, Some(first)) = (view.earlier, view.entries.first()) {
        let n = entry_n(first);
        let id = view.chat.id;
        line(
            out,
            &format!("Older entries: pernix chat read {id} --before {n}"),
        )?;
    }
    for e in &view.entries {
        match e {
            ChatEntry::Turn(t) => print_turn(t, &view.chat, out)?,
            ChatEntry::Agent { n, to, .. } => {
                line(
                    out,
                    &format!("{n}. The agent is now {}.", to.agent.as_str()),
                )?;
            }
        }
    }
    Ok(())
}

fn print_turn(t: &Turn, chat: &ChatHead, out: &mut dyn Write) -> Result<(), u8> {
    line(out, &format!("{}. {}", t.n, t.question.text))?;
    for note in &t.notes {
        line(out, &format!("   note: {}", note.text))?;
    }
    match &t.answer {
        Some(a) => {
            line(
                out,
                &format!("   {}: {}", chat.agent.agent.as_str(), a.text),
            )?;
            for s in &a.sources {
                line(out, &format!("   source: {}", source_label(s)))?;
            }
            Ok(())
        }
        None => {
            let detail = t.detail.as_deref().unwrap_or("");
            line(out, &format!("   [{}] {detail}", word(&t.state)))
        }
    }
}

fn search(d: &Daemon, s: &ChatSearch, global: &Global, io: &mut Io<'_>) -> Result<(), u8> {
    let archived = if s.archived { "&archived=true" } else { "" };
    let path = format!("/api/chats/search?text={}{archived}", pct(&s.words));
    let raw = call(d, Method::Get, &path, &[], None, io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    let v: SearchOut = decode(&raw, io.err)?;
    for h in &v.hits {
        let state = if h.archived { "archived" } else { "active" };
        line(
            io.out,
            &format!(
                "{}  {}  {state}  {}  {}",
                h.chat,
                h.title,
                word(&h.place),
                h.snippet
            ),
        )?;
    }
    unreadable(&v.unreadable, io.out)
}

fn unreadable(list: &[Gone], out: &mut dyn Write) -> Result<(), u8> {
    for g in list {
        let state = if g.archived { "archived" } else { "active" };
        line(out, &format!("{}  unreadable, {state}", g.id))?;
    }
    Ok(())
}

// ---- writes ----

/// `archive` and `activate`: the chat head comes back.
fn head_write(
    d: &Daemon,
    c: &ChatRef,
    verb: &str,
    global: &Global,
    io: &mut Io<'_>,
    said: &str,
) -> Result<(), u8> {
    let key = key(global, io.err)?;
    let path = format!("{}/{verb}", chat_path(&c.chat));
    let raw = call(d, Method::Post, &path, &[], Some(&key), io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    line(io.out, &format!("{said}: {}.", c.chat))
}

/// `stop` and `again`: the answer turn comes back.
fn turn_write(
    d: &Daemon,
    c: &ChatRef,
    verb: &str,
    body: &QuestionNo,
    global: &Global,
    io: &mut Io<'_>,
) -> Result<(), u8> {
    let key = key(global, io.err)?;
    let path = format!("{}/{verb}", chat_path(&c.chat));
    let raw = call(d, Method::Post, &path, &to_json(body), Some(&key), io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    let turn: Turn = decode(&raw, io.err)?;
    line(
        io.out,
        &format!("Question {} is {}.", turn.n, word(&turn.state)),
    )
}

fn agent(d: &Daemon, a: &ChatAgent, global: &Global, io: &mut Io<'_>) -> Result<(), u8> {
    let body = role(a.agent.agent, a.agent.model, a.agent.effort);
    let key = key(global, io.err)?;
    let path = format!("{}/agent", chat_path(&a.chat));
    let raw = call(d, Method::Put, &path, &to_json(&body), Some(&key), io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    line(
        io.out,
        &format!("Agent of {}: {}.", a.chat, body.agent.as_str()),
    )
}

/// `delete` without `--yes` asks on a terminal. Elsewhere it refuses and sends nothing (exit 2).
fn confirmed(del: &ChatDelete, io: &mut Io<'_>) -> Result<bool, u8> {
    if !io.tty {
        let _ = writeln!(
            io.err,
            "Deleting {} needs --yes: it can't come back, and the agent program keeps its own copy. Nothing was deleted.",
            del.chat
        );
        return Err(Local::Usage.code());
    }
    let _ = writeln!(
        io.err,
        "Delete {}? It can't come back, and the agent program keeps its own copy. Type yes to delete:",
        del.chat
    );
    let mut answer = String::new();
    let _ = io.input.read_line(&mut answer);
    Ok(answer.trim() == "yes")
}

/// `reply`: the answer or a note of the help agent of the chat. Text from stdin only. The same
/// key, repeated while the service is down, stores one answer (R14.3).
fn reply(
    d: &Daemon,
    r: &ReplyArgs,
    global: &Global,
    io: &mut Io<'_>,
    retry: Retry,
) -> Result<(), u8> {
    let text = read_text("-", io)?;
    let sources = r
        .sources
        .iter()
        .map(|s| source(s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|m| usage(io.err, &m))?;
    let body = ReplyBody {
        question: r.question,
        note: r.note,
        text: text.into(),
        sources,
        items: r.items.clone(),
    };
    let key = key(global, io.err)?;
    let path = format!("{}/reply", chat_path(&r.chat));
    let raw = send_with_retry(d, &path, &to_json(&body), &key, retry, io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    let turn: Turn = decode(&raw, io.err)?;
    let what = if r.note { "Note" } else { "Answer" };
    line(
        io.out,
        &format!("{what} for question {}: {}.", turn.n, word(&turn.state)),
    )
}

/// One write, sent again with the same key while the service does not answer (R14.3). The
/// attempts' own messages are kept back: only the last outcome is printed.
fn send_with_retry(
    d: &Daemon,
    path: &str,
    json: &[u8],
    key: &str,
    retry: Retry,
    err: &mut dyn Write,
) -> Result<Vec<u8>, u8> {
    let tries = retry.tries.max(1);
    for attempt in 1..=tries {
        let mut quiet = Vec::new();
        match d.reply(Method::Post, path, json, Some(key), &mut quiet) {
            Err(code) if code == Local::Unreachable.code() => {
                if attempt < tries {
                    std::thread::sleep(retry.pause);
                }
            }
            Err(code) => {
                let _ = err.write_all(&quiet);
                return Err(code);
            }
            Ok((head, body)) => return success(&head, body, err),
        }
    }
    let _ = writeln!(err, "Pernix is not running. Run the same command again.");
    Err(Local::Unreachable.code())
}

// ---- requests and answers ----

/// One request; the 2xx body, or the error printed with its code.
fn call(
    d: &Daemon,
    m: Method,
    path: &str,
    body: &[u8],
    key: Option<&str>,
    err: &mut dyn Write,
) -> Result<Vec<u8>, u8> {
    let (head, raw) = d.reply(m, path, body, key, err)?;
    success(&head, raw, err)
}

fn success(head: &Head, body: Vec<u8>, err: &mut dyn Write) -> Result<Vec<u8>, u8> {
    if (200..300).contains(&head.status) {
        return Ok(body);
    }
    if !head.json {
        let _ = writeln!(err, "internal: HTTP {} from pernixd", head.status);
        return Err(Local::Internal.code());
    }
    match out::error(err, &body) {
        Ok(code) => Err(code),
        Err(l) => {
            let _ = writeln!(err, "internal: undecodable error body from pernixd");
            Err(l.code())
        }
    }
}

/// The number of the newest turn, 0 when the chat has none; the service refuses from there.
fn newest_turn(d: &Daemon, chat: &str, err: &mut dyn Write) -> Result<u32, u8> {
    let raw = call(d, Method::Get, &chat_path(chat), &[], None, err)?;
    let view: ChatView = decode(&raw, err)?;
    let newest = view.entries.iter().rev().find_map(|e| match e {
        ChatEntry::Turn(t) => Some(t.n),
        ChatEntry::Agent { .. } => None,
    });
    Ok(newest.unwrap_or(0))
}

fn chat_path(chat: &str) -> String {
    format!("/api/chats/{}", pct(chat))
}

fn key(global: &Global, err: &mut dyn Write) -> Result<Box<str>, u8> {
    idem_key(global).ok_or_else(|| {
        let _ = writeln!(err, "no entropy for an idempotency key; pass --key");
        Local::Local.code()
    })
}

/// Text of a question or a reply: `-` reads stdin. Blank or too long is refused (exit 2).
fn read_text(arg: &str, io: &mut Io<'_>) -> Result<String, u8> {
    let text = if arg == "-" {
        let mut s = String::new();
        io.input
            .read_to_string(&mut s)
            .map_err(|_| Local::Local.code())?;
        s.trim_end_matches(['\r', '\n']).to_owned()
    } else {
        arg.to_owned()
    };
    if text.trim().is_empty() {
        return Err(usage(io.err, "The text is empty."));
    }
    check(check_body(&text).map(|_| ()), io)?;
    Ok(text)
}

/// A `TextError` of the CLI's own check, printed as a usage error.
fn check<T>(r: Result<T, pernix_model::text::TextError>, io: &mut Io<'_>) -> Result<T, u8> {
    r.map_err(|e| usage(io.err, &format!("invalid text: {e:?}")))
}

fn usage(err: &mut dyn Write, message: &str) -> u8 {
    let _ = writeln!(err, "{message}");
    Local::Usage.code()
}

/// `--source page:<path>`, `item:<id>` or `file:<path>[:<line>]`.
fn source(s: &str) -> Result<ReplySource, String> {
    let (kind, value) = s
        .split_once(':')
        .ok_or_else(|| format!("--source needs kind:value, got {s:?}"))?;
    match kind {
        "page" => Ok(ReplySource::Page { path: value.into() }),
        "item" => Ok(ReplySource::Item {
            id: de::<ItemId>(value)?,
        }),
        "file" => {
            let (path, line) = match value.rsplit_once(':') {
                Some((p, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
                    let line = n.parse::<u32>().map_err(|e| e.to_string())?;
                    (p, Some(line))
                }
                _ => (value, None),
            };
            Ok(ReplySource::File {
                path: path.into(),
                line,
            })
        }
        _ => Err(format!("--source kind is page, item or file, got {kind:?}")),
    }
}

fn source_label(s: &ChatSource) -> String {
    match s {
        ChatSource::Page { path } => format!("page {path}"),
        ChatSource::Item { id } => format!("item {id}"),
        ChatSource::File { label, line, .. } => match line {
            Some(n) => format!("{label}:{n}"),
            None => label.to_string(),
        },
    }
}

fn entry_n(e: &ChatEntry) -> u32 {
    match e {
        ChatEntry::Turn(t) => t.n,
        ChatEntry::Agent { n, .. } => *n,
    }
}

/// A serde value as its bare string (`ready`, `waiting-at-computer`).
fn word<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::from("?"),
    }
}

fn role(agent: AgentName, model: Option<ModelName>, effort: Option<Effort>) -> RoleAgent {
    RoleAgent {
        agent,
        model,
        effort,
    }
}

fn to_json<T: Serialize>(v: &T) -> Vec<u8> {
    // shortcut: the bodies here are plain structs of strings and numbers, no fallible serialize.
    serde_json::to_vec(v).unwrap_or_default()
}

fn decode<T: DeserializeOwned>(raw: &[u8], err: &mut dyn Write) -> Result<T, u8> {
    serde_json::from_slice(raw).map_err(|_| {
        let _ = writeln!(err, "internal: undecodable answer from pernixd");
        Local::Internal.code()
    })
}

fn raw_out(out: &mut dyn Write, raw: &[u8]) -> Result<(), u8> {
    line(out, &String::from_utf8_lossy(raw))
}

// ---- bodies and answers of the CLI's own reads ----

#[derive(Serialize)]
struct SetupBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<RoleAgent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quote: Option<&'a str>,
}

#[derive(Serialize)]
struct NewChat {
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<RoleAgent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

#[derive(Serialize)]
struct Text {
    text: String,
}

#[derive(Serialize)]
struct QuestionNo {
    question: u32,
}

#[derive(Serialize)]
struct Seen {
    entry: u32,
}

#[derive(Deserialize)]
struct ListOut {
    chats: Vec<ChatHead>,
    unreadable: Vec<Gone>,
}

#[derive(Deserialize)]
struct SearchOut {
    hits: Vec<Hit>,
    unreadable: Vec<Gone>,
}

#[derive(Deserialize)]
struct Gone {
    id: String,
    archived: bool,
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::cli::ChatReply as ReplyArgs;
    use crate::testutil::Scratch;

    #[test]
    fn sources_name_kind_and_value() {
        assert!(matches!(
            source("page:/settings"),
            Ok(ReplySource::Page { .. })
        ));
        let file = source("file:src/a.rs:12").expect("file with line");
        assert!(matches!(&file, ReplySource::File { line: Some(12), .. }));
        let win = source("file:C:\\repo\\a.rs").expect("file with a drive");
        assert!(
            matches!(&win, ReplySource::File { line: None, path, .. } if &**path == "C:\\repo\\a.rs")
        );
        assert!(source("url:x").is_err());
        assert!(source("page").is_err());
    }

    /// No service answers (the listener is missing): the reply is tried again with the same key,
    /// then ends with 3 and the text of R14.3. No wait: the pause is zero.
    #[test]
    fn a_reply_to_a_service_that_is_down_ends_with_3() {
        let d = Scratch::new("chat-down");
        std::fs::write(d.join("cli.token"), "0".repeat(64)).expect("token");
        let global = Global {
            json: false,
            data_dir: Some(d.to_path_buf()),
            timeout: 2,
            key: Some("reply-1".into()),
        };
        let env = Env::default();
        let reply = ReplyArgs {
            chat: "ch_0123456789".into(),
            question: 1,
            note: false,
            sources: Vec::new(),
            items: Vec::new(),
        };
        let mut input = Cursor::new(b"An answer.\n".to_vec());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut io = Io {
            input: &mut input,
            tty: false,
            out: &mut out,
            err: &mut err,
        };
        let code = run_with(
            &Chat::Reply(reply),
            &global,
            &env,
            &mut io,
            Retry {
                tries: 2,
                pause: Duration::ZERO,
            },
        );
        assert_eq!(code, 3);
        assert_eq!(
            String::from_utf8_lossy(&err).trim_end(),
            "Pernix is not running. Run the same command again."
        );
        assert!(out.is_empty());
    }
}
