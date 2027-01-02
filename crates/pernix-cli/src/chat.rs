//! `pernix chat` (Help chats, design sections 3 and 6): one request per command to the service,
//! which decides the rights. The CLI reads the arguments, sends one request, and prints the answer.

use std::io::{BufRead, Write};
use std::time::Duration;

use pernix_model::chat::{
    ChatEntry, ChatHead, ChatReply as ReplyBody, ChatSource, ChatView, HelpAgent, HelpView, Hit,
    ReplySource, Taken, Turn,
};
use pernix_model::role_agent::RoleAgent;
use pernix_model::text::{check_body, check_quote};
use pernix_model::{AgentName, Effort, ItemId, ModelName};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::Env;
use crate::build::pct;
use crate::cli::{
    Chat, ChatAgent, ChatDelete, ChatList, ChatRead, ChatRef, ChatReply as ReplyArgs, ChatSearch,
    ChatSetup, Global, de,
};
use crate::exit::Local;
use crate::expert::line;
use crate::http::{Head, Method};
use crate::out;
use crate::project::{Daemon, idem_key};

/// Tries of `reply` while the service does not answer or answers 503: about two minutes (R14.3).
const REPLY_TRIES: u32 = 120;

fn second() {
    std::thread::sleep(Duration::from_secs(1));
}

/// The streams of one call: stdin (text and the delete prompt), stdout and stderr.
pub struct Io<'a> {
    pub input: &'a mut dyn BufRead,
    /// Stdin is a terminal: `delete` asks before it deletes.
    pub tty: bool,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

/// One line of text from the service or of ours. Control characters but line end and tab are
/// written as escapes, so an agent's escape sequences stay text (R9.2, R14.1).
fn say(out: &mut dyn Write, s: &str) -> Result<(), u8> {
    line(out, &escape(s))
}

/// `s` with each control character but line end and tab written as an escape.
fn escape(s: &str) -> String {
    let mut t = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() && c != '\n' && c != '\t' {
            t.extend(c.escape_default());
        } else {
            t.push(c);
        }
    }
    t
}

/// Writes through [`escape`]: Orca's printer writes the service's error text to this sink.
struct Safe<'a>(&'a mut dyn Write);

impl Write for Safe<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .write_all(escape(&String::from_utf8_lossy(buf)).as_bytes())?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

/// Runs one `pernix chat` command; the exit code.
pub fn run(a: &Chat, global: &Global, env: &Env, io: &mut Io<'_>) -> u8 {
    run_with(a, global, env, io, &mut second)
}

/// [`run`] with the pause between reply tries injected (tests).
pub(crate) fn run_with(
    a: &Chat,
    global: &Global,
    env: &Env,
    io: &mut Io<'_>,
    pause: &mut dyn FnMut(),
) -> u8 {
    let mut err = Safe(io.err);
    let mut io = Io {
        input: &mut *io.input,
        tty: io.tty,
        out: &mut *io.out,
        err: &mut err,
    };
    match flow(a, global, env, &mut io, pause) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn flow(
    a: &Chat,
    global: &Global,
    env: &Env,
    io: &mut Io<'_>,
    pause: &mut dyn FnMut(),
) -> Result<(), u8> {
    // Local inputs first: a delete that is not confirmed sends nothing.
    if let Chat::Delete(del) = a
        && !del.yes
        && !confirmed(del, io)?
    {
        return say(io.out, "Not deleted.");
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
            say(io.out, &view.chat.id.to_string())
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
            say(
                io.out,
                &format!("Question {} is {}.", turn.n, word(&turn.state)),
            )
        }
        Chat::List(l) => list(&d, l, global, io),
        Chat::Read(r) => read(&d, r, global, io),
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
            say(io.out, &format!("Deleted {}.", del.chat))
        }
        Chat::Agent(a) => agent(&d, a, global, io),
        Chat::Reply(r) => reply(&d, r, global, io, pause),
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
    help_text(io.out, &view)
}

/// The sentence of Help and its reason: what the person does next at the computer (R3.3, R3.11).
fn help_text(out: &mut dyn Write, v: &HelpView) -> Result<(), u8> {
    say(out, &v.text)?;
    match &v.reason {
        Some(r) => say(out, &format!("reason: {r}")),
        None => Ok(()),
    }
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
    help_text(io.out, &view)?;
    if let Some(agent) = &view.agent {
        say(io.out, &format!("agent: {}", agent.as_str()))?;
    }
    for a in agents {
        let what = match (a.usable, &a.reason) {
            (true, _) => "usable".to_owned(),
            (false, Some(r)) => r.to_string(),
            (false, None) => "not usable".to_owned(),
        };
        say(io.out, &format!("{}: {what}", a.agent.as_str()))?;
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
        say(
            io.out,
            &format!("{}  {}  {state}  {}", h.id, h.agent.agent.as_str(), h.title),
        )?;
    }
    unreadable(&v.unreadable, io.out)
}

/// `chat read`: the entries, then `seen` once the answer is printed. The service decides who is the
/// human: its refusal of another caller is silent, any other failure is one line, and the read
/// exits 0 (R13.5, R13.8).
fn read(d: &Daemon, r: &ChatRead, global: &Global, io: &mut Io<'_>) -> Result<(), u8> {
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
    if r.before.is_none() && view.chat.new_answer {
        let key = key(global, io.err)?;
        let body = to_json(&Seen {
            entry: view.chat.last_entry,
        });
        let path = format!("{}/seen", chat_path(&r.chat));
        let mut quiet = Vec::new();
        match d.reply(Method::Post, &path, &body, Some(&key), &mut quiet) {
            Ok((head, raw)) if (200..300).contains(&head.status) || refused_for_caller(&raw) => {}
            _ => say(io.err, "Could not mark the answer as read.")?,
        }
    }
    Ok(())
}

/// The service refused the call because the caller is not the person: not the human, or Help.
fn refused_for_caller(raw: &[u8]) -> bool {
    serde_json::from_slice::<Value>(raw).is_ok_and(|v| {
        let rule = &v["detail"]["rule"];
        rule.get("actor-not-allowed").is_some() || rule["chat"]["code"] == "read-only"
    })
}

fn print_entries(view: &ChatView, out: &mut dyn Write) -> Result<(), u8> {
    if let (true, Some(first)) = (view.earlier, view.entries.first()) {
        let n = entry_n(first);
        let id = view.chat.id;
        say(
            out,
            &format!("Older entries: pernix chat read {id} --before {n}"),
        )?;
    }
    for e in &view.entries {
        match e {
            ChatEntry::Turn(t) => print_turn(t, out)?,
            ChatEntry::Agent { n, to, .. } => {
                say(
                    out,
                    &format!("{n}. The agent is now {}.", to.agent.as_str()),
                )?;
            }
        }
    }
    Ok(())
}

fn print_turn(t: &Turn, out: &mut dyn Write) -> Result<(), u8> {
    say(out, &format!("{}. {}", t.n, t.question.text))?;
    for note in &t.notes {
        say(out, &format!("   note: {}", note.text))?;
    }
    match &t.answer {
        Some(a) => {
            let taken = match a.taken {
                Some(Taken::LastMessage) => " (the agent's last message)",
                Some(Taken::LastMessageCut) => " (the agent's last message, cut by Orca)",
                None => "",
            };
            say(
                out,
                &format!("   {}{taken}: {}", a.agent.agent.as_str(), a.text),
            )?;
            for s in &a.sources {
                say(out, &format!("   source: {}", source_label(s)))?;
            }
            Ok(())
        }
        None => {
            let detail = t.detail.as_deref().unwrap_or("");
            say(out, &format!("   [{}] {detail}", word(&t.state)))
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
        say(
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
        say(out, &format!("{}  unreadable, {state}", g.id))?;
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
    say(io.out, &format!("{said}: {}.", c.chat))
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
    say(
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
    say(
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
    pause: &mut dyn FnMut(),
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
    let raw = send_with_retry(d, &path, &to_json(&body), &key, pause, io.err)?;
    if global.json {
        return raw_out(io.out, &raw);
    }
    let turn: Turn = decode(&raw, io.err)?;
    let what = if r.note { "Note" } else { "Answer" };
    say(
        io.out,
        &format!("{what} for question {}: {}.", turn.n, word(&turn.state)),
    )
}

/// One write, sent again with the same key while the service is down or answers 503 (R14.3).
/// Other answers end at once. The end prints the last message, or the text of R14.3 when the
/// service never answered.
fn send_with_retry(
    d: &Daemon,
    path: &str,
    json: &[u8],
    key: &str,
    pause: &mut dyn FnMut(),
    err: &mut dyn Write,
) -> Result<Vec<u8>, u8> {
    let mut last = Vec::new();
    let mut code = Local::Unreachable.code();
    for attempt in 0..REPLY_TRIES {
        if attempt > 0 {
            pause();
        }
        last.clear();
        match d.reply(Method::Post, path, json, Some(key), &mut last) {
            Ok((head, body)) if head.status == 503 => {
                code = success(&head, body, &mut last)
                    .err()
                    .unwrap_or(Local::Internal.code());
            }
            Ok((head, body)) => return success(&head, body, err),
            Err(c) if c == Local::Unreachable.code() => code = c,
            Err(c) => {
                let _ = err.write_all(&last);
                return Err(c);
            }
        }
    }
    if code == Local::Unreachable.code() {
        let _ = writeln!(err, "Pernix is not running. Run the same command again.");
    } else {
        let _ = err.write_all(&last);
    }
    Err(code)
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

/// Text of a question or a reply: `-` reads stdin. Blank or too long is refused (exit 10), nothing
/// is sent (design section 3, TC14).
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
        return Err(refuse(io.err, "The text is empty."));
    }
    check_body(&text).map_err(|_| refuse(io.err, "The text is over 65536 bytes."))?;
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

/// A rule refused here, before anything is sent: the daemon's exit code for a rule (exit 10).
fn refuse(err: &mut dyn Write, message: &str) -> u8 {
    let _ = writeln!(err, "{message}");
    crate::exit::code(pernix_model::wire::ErrorKind::Rule)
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

/// The service's JSON as it was sent, on one line. JSON allows DEL and the C1 controls raw, but a
/// terminal would hide them, so they are escaped as `\u007f` and so on; the JSON stays the same.
fn raw_out(out: &mut dyn Write, raw: &[u8]) -> Result<(), u8> {
    use std::fmt::Write as _;
    let mut t = String::new();
    for c in String::from_utf8_lossy(raw).chars() {
        match c {
            '\u{7f}'..='\u{9f}' => {
                let _ = write!(t, "\\u{:04x}", u32::from(c));
            }
            _ => t.push(c),
        }
    }
    line(out, &t)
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
        let mut pauses = 0;
        let code = run_with(&Chat::Reply(reply), &global, &env, &mut io, &mut || {
            pauses += 1;
        });
        assert_eq!(code, 3);
        assert_eq!(pauses, REPLY_TRIES - 1, "every try was made");
        assert_eq!(
            String::from_utf8_lossy(&err).trim_end(),
            "Pernix is not running. Run the same command again."
        );
        assert!(out.is_empty());
    }

    /// A fake service on `listener`: `/healthz` answers alike, every other request takes the next
    /// reply and sends its Idempotency-Key to `keys`.
    #[cfg(unix)]
    fn serve(
        listener: &std::os::unix::net::UnixListener,
        mut replies: std::collections::VecDeque<(u16, Vec<u8>)>,
        keys: &std::sync::mpsc::Sender<String>,
    ) {
        use std::io::{BufRead, BufReader, Read, Write as _};
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            loop {
                let mut request = String::new();
                if reader.read_line(&mut request).unwrap_or(0) == 0 {
                    break;
                }
                let path = request.split_whitespace().nth(1).unwrap_or("").to_owned();
                let (mut len, mut key) = (0usize, String::new());
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).expect("header");
                    if h == "\r\n" || h.is_empty() {
                        break;
                    }
                    let lower = h.to_ascii_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        len = v.trim().parse().expect("length");
                    }
                    if let Some(v) = h.strip_prefix("Idempotency-Key:") {
                        key = v.trim().to_owned();
                    }
                }
                let mut body = vec![0u8; len];
                reader.read_exact(&mut body).expect("body");
                let (status, out) = if path == "/healthz" {
                    (200, br#"{"app":"pernix","version":"0","protocol":19,"pid":1,"boot":"0","ui":"ok"}"#.to_vec())
                } else {
                    keys.send(key).expect("send key");
                    replies.pop_front().expect("a reply")
                };
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                    out.len()
                );
                stream.write_all(head.as_bytes()).expect("head");
                stream.write_all(&out).expect("body");
            }
        }
    }

    #[cfg(unix)]
    const RULE: &[u8] = br#"{"kind":"rule","detail":{"rule":{"actor-not-allowed":{"role":"AS","action":{"move":"done"}}}},"message":"m"}"#;

    fn turn_json() -> Vec<u8> {
        br#"{"n":1,"question":{"by":{"kind":"human"},"at":1,"text":"Q?","again":null},"state":"answered","queued":false,"notes":[],"answer":{"by":{"kind":"help"},"agent":{"agent":"codex"},"at":2,"text":"A.","html":"","taken":"last-message-cut","sources":[],"items":[]},"reason":null,"detail":null,"wait":null,"terminal":null}"#.to_vec()
    }

    #[cfg(unix)]
    fn scratch_with_token(tag: &str) -> Scratch {
        let d = Scratch::new(tag);
        std::fs::write(d.join("cli.token"), "0".repeat(64)).expect("token");
        std::fs::create_dir_all(d.join("run")).expect("run dir");
        d
    }

    #[cfg(unix)]
    fn run_reply(d: &Scratch, pause: &mut dyn FnMut()) -> (u8, String) {
        let global = Global {
            json: false,
            data_dir: Some(d.to_path_buf()),
            timeout: 5,
            key: Some("reply-1".into()),
        };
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
            &Env::default(),
            &mut io,
            pause,
        );
        (code, String::from_utf8_lossy(&err).into_owned())
    }

    /// C1c: the service is down at the first try and up at the second. The reply is sent once,
    /// with the same key, and the answer is stored (R14.3).
    #[cfg(unix)]
    #[test]
    fn a_reply_started_while_the_service_is_down_is_stored_once_it_is_up() {
        use std::os::unix::net::UnixListener;
        let d = scratch_with_token("chat-up");
        let sock = d.join("run").join("pernixd.sock");
        let (tx, rx) = std::sync::mpsc::channel();
        let mut up = || {
            let listener = UnixListener::bind(&sock).expect("bind");
            let replies = [(201, turn_json())].into();
            let tx = tx.clone();
            std::thread::spawn(move || serve(&listener, replies, &tx));
        };
        let (code, err) = run_reply(&d, &mut up);
        assert_eq!(code, 0, "{err}");
        assert_eq!(rx.recv().expect("key"), "reply-1");
        assert!(rx.try_recv().is_err(), "the reply was sent twice");
    }

    /// C2: a 503 is retried with the same key, as a service that is not reachable; the answer
    /// stored on the second try ends the reply.
    #[cfg(unix)]
    #[test]
    fn a_503_is_retried_with_the_same_key() {
        use std::os::unix::net::UnixListener;
        let d = scratch_with_token("chat-503");
        let listener = UnixListener::bind(d.join("run").join("pernixd.sock")).expect("bind");
        let (tx, rx) = std::sync::mpsc::channel();
        let replies = [(503, RULE.to_vec()), (201, turn_json())].into();
        std::thread::spawn(move || serve(&listener, replies, &tx));
        let (code, err) = run_reply(&d, &mut || {});
        assert_eq!(code, 0, "{err}");
        assert_eq!(rx.recv().expect("first"), "reply-1");
        assert_eq!(rx.recv().expect("second"), "reply-1");
        assert!(rx.try_recv().is_err());
    }

    /// C2: every answer other than 503 or no answer ends the reply at once, with its message.
    #[cfg(unix)]
    #[test]
    fn a_refusal_ends_the_reply_at_once_with_its_message_and_code() {
        use std::os::unix::net::UnixListener;
        let d = scratch_with_token("chat-409");
        let listener = UnixListener::bind(d.join("run").join("pernixd.sock")).expect("bind");
        let (tx, rx) = std::sync::mpsc::channel();
        let replies = [(409, RULE.to_vec()), (201, turn_json())].into();
        std::thread::spawn(move || serve(&listener, replies, &tx));
        let (code, err) = run_reply(&d, &mut || {});
        assert_eq!(code, 10, "{err}");
        assert!(err.contains("rule: m"), "{err}");
        assert_eq!(rx.recv().expect("only try"), "reply-1");
        assert!(rx.try_recv().is_err(), "the refusal was sent again");
    }

    /// C2: a service that answers 503 every time ends after the last try, with its last message and
    /// code.
    #[cfg(unix)]
    #[test]
    fn a_503_every_time_ends_with_the_last_message_and_its_code() {
        use std::os::unix::net::UnixListener;
        let d = scratch_with_token("chat-503-end");
        let listener = UnixListener::bind(d.join("run").join("pernixd.sock")).expect("bind");
        let (tx, rx) = std::sync::mpsc::channel();
        let replies = (0..REPLY_TRIES).map(|_| (503, RULE.to_vec())).collect();
        std::thread::spawn(move || serve(&listener, replies, &tx));
        let (code, err) = run_reply(&d, &mut || {});
        assert_eq!(code, 10, "{err}");
        assert!(err.ends_with("rule: m\n"), "{err}");
        assert_eq!(
            rx.try_iter().count(),
            REPLY_TRIES as usize,
            "every try was sent"
        );
    }

    #[cfg(unix)]
    fn chat_view_json() -> Vec<u8> {
        br#"{"chat":{"id":"ch_0123456789","title":"Q","archivedAt":null,"openedBy":{"kind":"human"},"agent":{"agent":"claude"},"createdAt":1,"changedAt":1,"lastEntry":1,"state":"answered","wait":null,"terminal":null,"newAnswer":true},"earlier":false,"entries":[]}"#.to_vec()
    }

    #[cfg(unix)]
    fn run_read(d: &Scratch) -> (u8, String) {
        let global = Global {
            json: false,
            data_dir: Some(d.to_path_buf()),
            timeout: 5,
            key: Some("read-1".into()),
        };
        let read = ChatRead {
            chat: "ch_0123456789".into(),
            before: None,
        };
        let mut input = Cursor::new(Vec::new());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut io = Io {
            input: &mut input,
            tty: false,
            out: &mut out,
            err: &mut err,
        };
        let code = run_with(
            &Chat::Read(read),
            &global,
            &Env::default(),
            &mut io,
            &mut || {},
        );
        (code, String::from_utf8_lossy(&err).into_owned())
    }

    /// C4: `seen` refused because the caller is not the person is silent, and the read exits 0.
    #[cfg(unix)]
    #[test]
    fn a_read_by_a_caller_who_is_not_the_person_is_silent_about_seen() {
        use std::os::unix::net::UnixListener;
        let d = scratch_with_token("chat-read-help");
        let listener = UnixListener::bind(d.join("run").join("pernixd.sock")).expect("bind");
        let (tx, _rx) = std::sync::mpsc::channel();
        let replies = [(200, chat_view_json()), (403, RULE.to_vec())].into();
        std::thread::spawn(move || serve(&listener, replies, &tx));
        let (code, err) = run_read(&d);
        assert_eq!(code, 0, "{err}");
        assert_eq!(err, "");
    }

    /// C4: any other failure of `seen` is one line on stderr, and the read still exits 0.
    #[cfg(unix)]
    #[test]
    fn another_failure_of_seen_is_one_line_and_the_read_exits_zero() {
        use std::os::unix::net::UnixListener;
        let d = scratch_with_token("chat-read-fail");
        let listener = UnixListener::bind(d.join("run").join("pernixd.sock")).expect("bind");
        let (tx, _rx) = std::sync::mpsc::channel();
        let replies = [(200, chat_view_json()), (500, b"oops".to_vec())].into();
        std::thread::spawn(move || serve(&listener, replies, &tx));
        let (code, err) = run_read(&d);
        assert_eq!(code, 0);
        assert_eq!(err, "Could not mark the answer as read.\n");
    }

    /// C3: the answer is printed with its own agent, and a mark says it was taken from the last
    /// message and cut by Orca.
    #[test]
    fn an_answer_shows_its_own_agent_and_how_it_was_taken() {
        let turn: Turn = serde_json::from_slice(&turn_json()).expect("turn");
        let mut out = Vec::new();
        print_turn(&turn, &mut out).expect("print");
        let text = String::from_utf8_lossy(&out);
        assert!(
            text.contains("codex (the agent's last message, cut by Orca): A."),
            "{text}"
        );
    }

    /// C6: control characters of a chat's text are written as escapes; tab stays.
    #[test]
    fn text_from_a_chat_keeps_escape_sequences_as_text() {
        let mut out = Vec::new();
        say(&mut out, "a\u{1b}[31m\tb").expect("say");
        assert_eq!(out, b"a\\u{1b}[31m\tb\n");
    }

    /// D1: the JSON comes out as the service sent it, DEL and the C1 controls escaped, and parses
    /// to the same value.
    #[test]
    fn raw_json_keeps_its_value_and_escapes_del_and_the_c1_controls() {
        let raw = "{\"title\":\"a\u{7f}b\u{80}c\u{9f}\"}";
        let mut out = Vec::new();
        raw_out(&mut out, raw.as_bytes()).expect("print");
        let text = String::from_utf8(out).expect("utf8");
        assert!(
            !text
                .chars()
                .any(|c| c == '\u{7f}' || ('\u{80}'..='\u{9f}').contains(&c))
        );
        let back: Value = serde_json::from_str(text.trim_end()).expect("parses");
        let input: Value = serde_json::from_str(raw).expect("input");
        assert_eq!(back, input);
    }
}
