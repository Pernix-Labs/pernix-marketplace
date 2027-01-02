//! `--json` passthrough and human text (design "Human output"). Human mode decodes through
//! `serde_json::Value`, then `T::deserialize(&value)` (DC5), so borrowed `&str` fields work for
//! escaped strings too. No colour, no control codes.

use std::fmt::Write as _;
use std::io::{self, Write};

use pernix_model::error::{PreFailure, PreconditionReport, RowId};
use pernix_model::text::{TextError, TextField};
use pernix_model::wire::{
    ActorView, AgentMatrixView, AgentWait, AiHelpView, Applied, AssigneeView, AutoApproveDefault,
    AutoMergeDefault, Board, CardsPerColumn, CiWait, Error, ErrorDetail, EventDetail, Health,
    InProgressView, ItemPath, ItemView, ListenState, ListenView, LivenessState, LoginBound,
    MatrixSource, MessageView, Messages, MoveVerdictView, Notes, OwnLogins, PushPolicy, ReadMark,
    Rendered, RepoState, RepoSynced, Restored, Revoked, SealChanges, SealPathView, SearchHits,
    SessionToken, Staged, Standing, SystemStatus, ThreadStateView, VerifyReason, WaitRole,
};
use pernix_model::{
    AgentName, Channel, DocKind, Effort, Flag, FlagKind, FlagReason, FlagSet, ItemId, Millis,
    MissingExperts, Op, Outcome, RoleAgentChange, RuleError, Status, own_model,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::exit::Local;
use crate::line::CUT;

/// Response type to format in human mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Board,
    Item,
    /// `settings models`: the saved names of each own-model agent; the agent of `add` and `rm`.
    OwnModels(Option<AgentName>),
    Applied,
    /// `doc submit`: the applied events, then one line per required expert without an answer.
    Submit,
    Notes,
    Staged,
    System,
    Health,
    /// `html` field bytes (`render`).
    Html,
    /// `item seal`: per-path diffs.
    Seal,
    /// `item restore`; its human-only refusal gets restore text (Q-D1).
    Restore,
    /// `thread read`; its agent refusal gets mark-read text (DS4).
    ReadMark,
    /// `agents`: one line per matrix agent.
    Agents,
    /// `item start` record-only forms: applied, or the limit line at the in-progress limit (D17).
    Start(ItemId),
    /// `limit`, `limit set`: `in-progress: <count>/<limit>`.
    Limit,
    /// `settings auto-merge`: `Auto Merge default: <on|off> (changed <time> ...)`.
    AutoMergeDefault,
    /// `settings auto-approve`: `Auto Approve default: <on|off> (changed <time> ...)`.
    AutoApproveDefault,
    /// `settings cards-per-column`: `Cards per column: <n>`.
    CardsPerColumn,
    /// `settings listen`: loopback, each added address with its state, then candidates.
    Listen,
    /// `settings role-agents`, `settings role-agent`: one line per role set globally.
    RoleAgents,
    /// `settings form-help`: the entry, its source and, on a read, why it can't run.
    FormHelp,
    /// `settings help-chats`: the entry and its source.
    HelpChats,
    /// `pr merge`: one fixed line; the board flags show what blocks the merge.
    MergeRequested,
    /// `item move`: applied; a T7 `dag-incomplete` refusal names the open coords (RG2).
    Move(ItemId),
    /// `message list`: one line per message.
    MessageList,
    /// `message show`: head lines, text, images with paths, history.
    MessageShow,
    /// `message ask`: `<id> question sent`.
    MessageAsk,
    /// `message finish`: `<id> done`.
    MessageFinish,
    Other,
}

/// Board body with only the entries named in `hits` (`wire::SearchHits`); `None` if either
/// is not the expected shape.
pub fn keep(board: &[u8], hits: &Value) -> Option<Vec<u8>> {
    let hits = SearchHits::deserialize(hits).ok()?;
    let v: Value = serde_json::from_slice(board).ok()?;
    let mut b = Board::deserialize(&v).ok()?;
    b.entries.retain(|e| hits.ids.contains(&e.id));
    serde_json::to_vec(&b).ok()
}

/// `--json`: body unchanged + LF.
pub fn json(out: &mut dyn Write, body: &[u8]) -> io::Result<()> {
    out.write_all(body)?;
    out.write_all(b"\n")
}

/// What a human formatter needs besides the body.
#[derive(Clone, Copy, Debug, Default)]
pub struct Opts {
    /// Print the daemon's HTML instead of markdown source (`--html`).
    pub html: bool,
    /// `item create`: the new id goes first.
    pub created: bool,
    /// Local wall clock, ms since the epoch (ages of since/flag fields).
    pub now: i64,
}

fn decode<'a, T: Deserialize<'a>>(v: &'a Value) -> Result<T, Local> {
    T::deserialize(v).map_err(|_| Local::Internal)
}

/// A closed stdout pipe (`| head`) is not a failure: the command already ran (R2-1).
pub(crate) fn w(r: io::Result<()>) -> Result<(), Local> {
    match r {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(Local::Local),
        _ => Ok(()),
    }
}

pub fn human(out: &mut dyn Write, shape: Shape, body: &[u8], o: Opts) -> Result<(), Local> {
    if shape == Shape::Other && body.is_empty() {
        return w(writeln!(out, "queued")); // 202 routes (R11.3)
    }
    let v: Value = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
    match shape {
        Shape::Board => board(out, &decode(&v)?),
        Shape::Item => item(out, &decode(&v)?, o),
        Shape::Applied | Shape::Start(_) | Shape::Move(_) => applied(out, &decode(&v)?, o),
        Shape::Submit => {
            let a: Applied<'_> = decode(&v)?;
            applied(out, &a, o)?;
            let docs = a
                .item_view
                .as_ref()
                .and_then(|x| x.missing_experts.as_deref());
            w(write!(
                out,
                "{}",
                missing_text(a.item, docs.unwrap_or_default())
            ))
        }
        Shape::Notes => notes(out, &decode(&v)?, o),
        Shape::MergeRequested => {
            let a: Applied<'_> = decode(&v)?;
            let replay = if a.replayed { " (replay)" } else { "" };
            w(writeln!(
                out,
                "merge requested; the daemon merges when ready{replay}"
            ))
        }
        Shape::Staged => {
            let s: Staged = decode(&v)?;
            let lines = s.lines.map(|n| format!("  {n} lines")).unwrap_or_default();
            w(writeln!(
                out,
                "{}  {}{lines}  {}",
                name(&s.hash),
                s.size,
                name(&s.media)
            ))
        }
        Shape::System => system(out, &decode(&v)?, o.now),
        Shape::Health => {
            let h: Health<'_> = decode(&v)?;
            w(writeln!(
                out,
                "{} {} protocol {} pid {} boot {:x} ui {}",
                h.app,
                h.version,
                h.protocol,
                h.pid,
                h.boot,
                name(&h.ui)
            ))
        }
        Shape::Html => {
            let r: Rendered<'_> = decode(&v)?;
            w(out.write_all(r.html.as_bytes()))
        }
        Shape::Seal => seal(out, &decode(&v)?),
        Shape::Restore => {
            let r: Restored = decode(&v)?;
            w(writeln!(
                out,
                "restored {}: {}",
                r.item,
                seal_paths(&r.paths)
            ))
        }
        Shape::ReadMark => {
            let r: ReadMark = decode(&v)?;
            w(writeln!(out, "{} read up to {}", r.thread, r.up_to))
        }
        Shape::Agents => agents(out, &decode(&v)?, o.now),
        Shape::OwnModels(_) => own_models(out, &decode(&v)?),
        Shape::Limit => {
            let l: InProgressView = decode(&v)?;
            w(writeln!(out, "in-progress: {}/{}", l.count, l.limit))
        }
        Shape::AutoMergeDefault => {
            let d: AutoMergeDefault = decode(&v)?;
            default_line(out, "Auto Merge", d.on, d.changed_at, d.changed_by)
        }
        Shape::AutoApproveDefault => {
            let d: AutoApproveDefault = decode(&v)?;
            default_line(out, "Auto Approve", d.on, d.changed_at, d.changed_by)
        }
        Shape::CardsPerColumn => {
            let c: CardsPerColumn = decode(&v)?;
            w(writeln!(out, "Cards per column: {}", c.cards_per_column))?;
            if !c.history.is_empty() {
                w(writeln!(out, "changed on the human's word:"))?;
            }
            for h in &c.history {
                w(writeln!(
                    out,
                    "{}  set {} by {}  quote \"{}\"",
                    h.cards_per_column,
                    utc(h.at),
                    by_actor(&h.by),
                    h.quote
                ))?;
            }
            Ok(())
        }
        Shape::Listen => listen(out, &decode(&v)?),
        Shape::MessageList => message_list(out, &decode(&v)?),
        Shape::MessageShow => message_show(out, &decode(&v)?),
        Shape::MessageAsk => {
            let m: MessageView = decode(&v)?;
            w(writeln!(out, "{} question sent", m.id))
        }
        Shape::MessageFinish => {
            let m: MessageView = decode(&v)?;
            w(writeln!(out, "{} done", m.id))
        }
        Shape::FormHelp => form_help(out, &v),
        Shape::HelpChats => agent_setting(out, &v, "Help chats").map(drop),
        Shape::RoleAgents => {
            let r: pernix_model::wire::RoleAgents = decode(&v)?;
            let mut s = String::new();
            if r.role_agents.is_empty() {
                s.push_str("no global role agents: each role uses claude opus medium\n");
            }
            let current = r.role_agents.len();
            for (i, e) in r.role_agents.iter().chain(&r.history).enumerate() {
                if i == current {
                    s.push_str("history:\n");
                }
                let _ = writeln!(
                    s,
                    "{}  {}  set {} by {}{}",
                    e.role.as_str(),
                    e.entry.map_or_else(|| "unset".into(), |e| role_entry(&e)),
                    utc(e.at),
                    by_actor(&e.by),
                    e.quote
                        .as_deref()
                        .map_or_else(String::new, |q| format!("  quote \"{q}\"")),
                );
            }
            w(write!(out, "{s}"))
        }
        Shape::Other => other(out, &v, o.now),
    }
}

/// `<id> <state> <kind> <time> [<project>] <text start>`, or `no unfinished messages`.
fn message_list(out: &mut dyn Write, l: &Messages) -> Result<(), Local> {
    if l.messages.is_empty() {
        return w(writeln!(out, "no unfinished messages"));
    }
    for m in &l.messages {
        let project = m
            .project
            .as_ref()
            .map_or_else(String::new, |p| format!(" {p}"));
        let start: String = m
            .text
            .chars()
            .take(CUT)
            .map(|c| {
                if matches!(c, '\r' | '\n' | '\t') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let row = format!(
            "{} {} {} {}{project} {start}",
            m.id,
            name(&m.state),
            name(&m.kind),
            utc(m.at)
        );
        w(writeln!(out, "{row}"))?;
    }
    Ok(())
}

/// Head lines, the text unchanged, then each image path, question, answer and result.
fn message_show(out: &mut dyn Write, m: &MessageView) -> Result<(), Local> {
    w(writeln!(out, "kind: {}", name(&m.kind)))?;
    w(writeln!(out, "state: {}", name(&m.state)))?;
    w(writeln!(out, "time: {}", utc(m.at)))?;
    if let Some(p) = &m.project {
        w(writeln!(out, "project: {p}"))?;
    }
    w(writeln!(out, "{}", m.text))?;
    for i in &m.images {
        w(writeln!(out, "image: {}", i.path.as_deref().unwrap_or("")))?;
    }
    for (n, a) in m.asks.iter().enumerate() {
        w(writeln!(out, "question {}: {}", n + 1, a.text))?;
        if let Some(x) = &a.answer {
            w(writeln!(out, "answer {}: {}", n + 1, x.text))?;
        }
    }
    Ok(())
}

/// One row per address (`<addr>:<port>  <iface>  <state>  [unencrypted allowed]`), loopback
/// first, then `candidates:` (listen-addresses C11).
fn listen(out: &mut dyn Write, l: &ListenView) -> Result<(), Local> {
    let mut rows = vec![[
        l.loopback.to_string(),
        "loopback".into(),
        "always on".into(),
    ]];
    for e in &l.addrs {
        let host = if e.addr.contains(':') {
            format!("[{}]:{}", e.addr, l.port)
        } else {
            format!("{}:{}", e.addr, l.port)
        };
        let state = match e.state {
            ListenState::Serving => "serving",
            ListenState::Absent => "absent",
            ListenState::AddrInUse => "addr-in-use",
            ListenState::PermissionDenied => "permission-denied",
            ListenState::BindFailed => "bind-failed",
            ListenState::NotTailscale => "not-tailscale",
        };
        rows.push([host, e.iface.as_deref().unwrap_or("").into(), state.into()]);
    }
    let w0 = rows.iter().map(|r| r[0].len()).max().unwrap_or(0) + 2;
    let w1 = rows.iter().map(|r| r[1].len()).max().unwrap_or(0) + 2;
    // The state column pads to entry states only; the loopback row ends there.
    let w2 = rows[1..].iter().map(|r| r[2].len()).max().unwrap_or(0) + 2;
    let mut s = String::new();
    for (i, r) in rows.iter().enumerate() {
        let extra = i > 0 && l.addrs[i - 1].allow_unencrypted;
        let mut line = format!("{:w0$}{:w1$}", r[0], r[1]);
        if extra {
            let _ = write!(line, "{:w2$}unencrypted allowed", r[2]);
        } else {
            line.push_str(&r[2]);
        }
        let _ = writeln!(s, "{}", line.trim_end());
    }
    if !l.candidates.is_empty() {
        s.push_str("candidates:\n");
        let wc = l
            .candidates
            .iter()
            .map(|c| c.iface.len())
            .max()
            .unwrap_or(0)
            + 2;
        for c in &l.candidates {
            let _ = writeln!(s, "  {:wc$}{}", c.iface, c.addr);
        }
    }
    w(out.write_all(s.as_bytes()))
}

/// `settings form-help` (assist-agent design, CLI). A read's `state` adds the second line for a
/// state that can't run; `unknown` and a set's body add none.
fn form_help(out: &mut dyn Write, v: &Value) -> Result<(), Local> {
    let agent = agent_setting(out, v, "Form help")?;
    match v["state"].as_str() {
        Some("signed-out") => w(writeln!(
            out,
            "Can't run: {agent} is signed out on this computer"
        )),
        Some("not-installed") => w(writeln!(out, "Can't run: Pernix can't find {agent}")),
        Some("not-offered") => w(writeln!(
            out,
            "Can't run: Form help no longer works with {agent}"
        )),
        _ => Ok(()),
    }
}

/// One line, `label: agent, model, effort (source)`, of the entry or the built-in default. Returns
/// the agent's name.
fn agent_setting(out: &mut dyn Write, v: &Value, label: &str) -> Result<String, Local> {
    let view: AiHelpView = decode(v)?;
    let (entry, source) = match &view.entry {
        Some(e) => (e, "set for all of Pernix"),
        None => (&view.built_in, "built-in default"),
    };
    let mut parts = vec![entry.agent.as_str().to_owned()];
    if let Some(m) = &entry.model {
        parts.push(m.as_str().to_owned());
    }
    if let Some(e) = &entry.effort {
        parts.push(format!("effort {}", e.as_str()));
    }
    w(writeln!(out, "{label}: {} ({source})", parts.join(", ")))?;
    Ok(entry.agent.as_str().to_owned())
}

/// `agent model effort`, `-` for an unset model or effort.
fn role_entry(e: &pernix_model::RoleAgent) -> String {
    format!(
        "{} {} {}",
        e.agent.as_str(),
        e.model.as_ref().map_or("-", |m| m.as_str()),
        e.effort.as_ref().map_or("-", |f| f.as_str())
    )
}

/// The web's name of a role (`ROLE_NAMES` of `web/src/text/roles.ts`, `WAIT_ROLE_NAMES`).
const fn role_label(r: WaitRole) -> &'static str {
    match r {
        WaitRole::Coordinator => "Coordinator",
        WaitRole::Product => "Product",
        WaitRole::Architect => "Architect",
        WaitRole::Teamlead => "Team lead",
        WaitRole::Qa => "QA",
        WaitRole::Expert => "Expert",
        WaitRole::Worker => "Worker",
    }
}

/// The web's words for a role-agent history op (`web/src/text/roles.ts`), on one line.
fn role_agent_text(c: &RoleAgentChange) -> String {
    let scope = if c.once { "This start's" } else { "Item" };
    let role = role_label(c.role.into());
    let value = match &c.to {
        Some(e) => {
            let model = e.model.as_ref().map(|m| m.as_str());
            let effort = e.effort.as_ref().map(|f| f.as_str());
            let parts: Vec<&str> = [Some(e.agent.as_str()), model, effort]
                .into_iter()
                .flatten()
                .collect();
            format!(": {}", parts.join(" · "))
        }
        None => " cleared".into(),
    };
    let quote = match c.quote.as_deref().filter(|q| !q.is_empty()) {
        Some(q) => {
            // A quote with line breaks would split the history line: same as the watch lines.
            let mut b = Vec::new();
            crate::line::clean(&mut b, q, usize::MAX);
            format!(": “{}”", String::from_utf8_lossy(&b))
        }
        None => String::new(),
    };
    format!("{scope} {role} agent{value}{quote}")
}

fn by_actor(a: &pernix_model::Actor) -> String {
    match a {
        pernix_model::Actor::Human => "human".into(),
        pernix_model::Actor::System => "system".into(),
        pernix_model::Actor::Agent(x) => x.handle.as_str().into(),
    }
}

/// `<name> default: <on|off> (changed <time> in the web app|from the CLI)`.
fn default_line(
    out: &mut dyn Write,
    name: &str,
    on: bool,
    at: Option<Millis>,
    by: Option<Channel>,
) -> Result<(), Local> {
    let mut s = format!("{name} default: {}", if on { "on" } else { "off" });
    if let Some(at) = at {
        let via = match by {
            Some(Channel::Ui) => " in the web app",
            Some(Channel::CliHuman) => " from the CLI",
            _ => "",
        };
        let _ = write!(s, " (changed {}{via})", utc(at));
    }
    w(writeln!(out, "{s}"))
}

/// One line per own-model agent: its saved names, or none yet (custom-models D20).
fn own_models(out: &mut dyn Write, r: &pernix_model::wire::OwnModelsView) -> Result<(), Local> {
    let mut s = String::new();
    for a in &r.agents {
        if a.names.is_empty() {
            let _ = writeln!(s, "{}  none yet", a.agent);
        } else {
            let _ = writeln!(s, "{}  {}", a.agent, a.names.join("  "));
        }
    }
    w(out.write_all(s.as_bytes()))
}

/// Source header when not `orca`, then one line per agent (C11, R12.6, D22).
fn agents(out: &mut dyn Write, m: &AgentMatrixView<'_>, now: i64) -> Result<(), Local> {
    let mut s = String::new();
    if m.source != MatrixSource::Orca {
        let _ = write!(
            s,
            "source: {} ({})",
            name(&m.source),
            read_age(m.read_at, now)
        );
        if let Some(r) = &m.reason {
            let _ = write!(s, ": {r}");
        }
        s.push('\n');
    }
    for a in &m.agents {
        if a.models.is_empty() {
            let _ = writeln!(s, "{}  agent only, no model/effort choice", a.name);
            continue;
        }
        // Saved names come after Orca's (custom-models D21); the sort is stable.
        let mut listed: Vec<_> = a.models.iter().collect();
        listed.sort_by_key(|x| x.saved);
        // An own-model agent with no efforts takes none, Orca's listed models included (K1).
        let no_effort = a.own.as_ref().is_some_and(|o| o.efforts.is_empty());
        let models: Vec<String> = listed
            .iter()
            .map(|x| {
                let e: Vec<&str> = if no_effort {
                    Vec::new()
                } else {
                    x.efforts.iter().map(Effort::as_str).collect()
                };
                let saved = if x.saved { " (saved)" } else { "" };
                if e.is_empty() {
                    format!("{} (no effort){saved}", x.id)
                } else {
                    format!("{} ({}){saved}", x.id, e.join(" "))
                }
            })
            .collect();
        let _ = write!(s, "{}  models: {}", a.name, models.join(" "));
        let rec: Vec<&str> = a
            .models
            .iter()
            .filter(|x| x.recommended)
            .map(|x| x.id)
            .collect();
        if !rec.is_empty() {
            let _ = write!(s, "  recommended for orchestration: {}", rec.join(" "));
        }
        s.push('\n');
    }
    w(out.write_all(s.as_bytes()))
}

fn read_age(at: Option<Millis>, now: i64) -> String {
    at.map_or_else(
        || "never read".into(),
        |t| format!("read {} ago", since(now, t)),
    )
}

/// `changed a.md, added b.md`, or `-`.
fn seal_paths(p: &[SealPathView<'_>]) -> String {
    if p.is_empty() {
        return "-".into();
    }
    p.iter()
        .map(|p| format!("{} {}", name(&p.change), p.path))
        .collect::<Vec<_>>()
        .join(", ")
}

fn seal(out: &mut dyn Write, c: &SealChanges) -> Result<(), Local> {
    let mut s = format!("{}  sealed at {}\n", c.item, c.sealed_commit);
    for p in &c.paths {
        let _ = writeln!(s, "\n{}  {}", name(&p.change), p.path);
        match &p.text {
            Some(t) => {
                s.push_str(t);
                if !s.ends_with('\n') {
                    s.push('\n');
                }
            }
            None => {
                let side = |b: &Option<pernix_model::wire::BlobInfo>| {
                    b.as_ref()
                        .map_or_else(|| "-".into(), |b| format!("{} bytes {}", b.size, b.oid))
                };
                let why = if p.truncated {
                    "output cap reached"
                } else {
                    "binary or over 64 KiB"
                };
                let _ = writeln!(
                    s,
                    "  {why}: sealed {}, current {}",
                    side(&p.sealed),
                    side(&p.current)
                );
            }
        }
    }
    w(out.write_all(s.as_bytes()))
}

/// One line from the fields of the small responses.
fn other(out: &mut dyn Write, v: &Value, now: i64) -> Result<(), Local> {
    let line = if v.get("path").is_some() {
        decode::<ItemPath<'_>>(v)?.path.to_owned()
    } else if v.get("url").is_some() {
        decode::<SessionToken<'_>>(v)?.url.to_owned()
    } else if v.get("revoked").is_some() {
        format!("revoked {}", decode::<Revoked>(v)?.revoked)
    } else if v.get("push").is_some() {
        let p: PushPolicy<'_> = decode(v)?;
        format!("{}: push {}", p.repo, if p.push { "on" } else { "off" })
    } else if v.get("login").is_some() {
        let b: LoginBound<'_> = decode(v)?;
        let mut l = format!(
            "{}: bound to {} (own logins: {})",
            b.repo,
            b.login,
            b.own_logins.join(", ")
        );
        // R5.6: the name item files will carry, and how to change it before the first write.
        if let Some(m) = b.machine {
            let _ = write!(
                l,
                "\nmachine {m} (change: pernix repo login {} --login {} --machine <name>)",
                b.repo, b.login
            );
        }
        l
    } else if v.get("synced").is_some() {
        let r: RepoSynced<'_> = decode(v)?;
        let ci = match (r.ci_reads, r.ci_wait) {
            (0, _) => "no open PR to read".to_owned(),
            (n, None) => format!("PR/CI read queued for {n} item(s)"),
            (n, Some(CiWait { rate_limited, next })) => next.map_or_else(
                || "PR/CI not read: the daemon's CI reader has stopped".to_owned(),
                |t| {
                    let why = if rate_limited {
                        "GitHub rate limit"
                    } else {
                        "the last forced read was under 30s ago"
                    };
                    let wait = age(t.0 - now);
                    format!("PR/CI not read yet for {n} item(s), next read in {wait}: {why}")
                },
            ),
        };
        format!("{}: fetch queued; {ci}", r.synced)
    } else if v.get("ownLogins").is_some() {
        let l: OwnLogins<'_> = decode(v)?;
        format!("own logins: {}", l.own_logins.join(", "))
    } else {
        return Err(Local::Internal);
    };
    w(writeln!(out, "{line}"))
}

// ---- names, times ----

/// Kebab serde name of a value: `"x"` -> `x`, `{"a": b}` -> `a:b`, else compact JSON.
pub fn name<T: Serialize + ?Sized>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(Value::String(s)) => s,
        Ok(Value::Object(m)) if m.len() == 1 => {
            let (k, v) = m.into_iter().next().unwrap_or_default();
            match v {
                Value::String(s) => format!("{k}:{s}"),
                Value::Null => k,
                v => format!("{k}:{v}"),
            }
        }
        Ok(v) => v.to_string(),
        Err(_) => "?".into(),
    }
}

/// `45s`, `12m`, `6h`, `3d`.
pub fn age(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        3600..86_400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86_400),
    }
}

fn since(now: i64, t: Millis) -> String {
    age(now - t.0)
}

/// UTC ISO 8601 to the second.
pub fn utc(t: Millis) -> String {
    let secs = t.0.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil from days (H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn actor(a: &ActorView<'_>) -> String {
    match a {
        ActorView::Human => "human".into(),
        ActorView::System => "system".into(),
        ActorView::Agent {
            handle,
            agent,
            model,
            ..
        } => match model {
            Some(m) => format!("{handle} ({agent} {m})"),
            None => format!("{handle} ({agent})"),
        },
    }
}

fn assignee(a: &AssigneeView<'_>) -> String {
    match a {
        AssigneeView::None => "-".into(),
        AssigneeView::Human => "human".into(),
        AssigneeView::Agent { handle, .. } => (*handle).into(),
    }
}

/// Quiet time shows its label from this long (quiet-items R10.2).
const INACTIVE_MS: i64 = 5 * 60_000;

/// The board's age (`age` of `web/src/time.ts`): `now` below one minute.
fn board_age(ms: i64) -> String {
    if ms < 60_000 { "now".into() } else { age(ms) }
}

/// The board's words for a flag (`flagLabel` and `quietLabel` of `web/src/text/labels.ts`).
const fn flag_label(f: &Flag, assigned: bool) -> &'static str {
    match (f.kind, f.reason) {
        (FlagKind::Attention, FlagReason::PrConflict) if assigned => "Merge conflict",
        (FlagKind::Attention, FlagReason::CiStalled) => "CI not read",
        (FlagKind::Attention, FlagReason::MergeRefused) => "Merge refused",
        (FlagKind::Attention, _) => "Needs attention",
        (FlagKind::Tampered, _) => "Tampered",
        (FlagKind::WaitingHuman, _) => "Waiting on you",
        (FlagKind::WaitingForeman, _) => "Waiting on foreman",
        (FlagKind::Blocked, _) => "Blocked",
        (FlagKind::Paused, _) => "Paused",
    }
}

/// The web's name of a doc (`docLabel` of `web/src/text/labels.ts`).
const fn doc_label(d: DocKind) -> &'static str {
    match d {
        DocKind::Requirements => "Requirements",
        DocKind::Design => "Design",
        DocKind::TestCases => "Test cases",
        DocKind::Tasks => "Tasks",
    }
}

/// The item's agent as the board sees it.
#[derive(Clone, Copy, Default)]
struct Holder<'a> {
    agent: Option<&'a str>,
    /// An agent holds the item and its terminal is not gone.
    assigned: bool,
}

/// Who has to act, in the board's words (quiet-items R10.1, R10.9): one label per state, the
/// tooltip text after a colon, and no label for the rest. `decide`: the item whose open
/// decisions also name their command.
fn states(
    s: Option<&Standing>,
    flags: &FlagSet,
    now: i64,
    by: Holder<'_>,
    decide: Option<ItemId>,
) -> Vec<String> {
    let since = |t: Millis| board_age(now - t.0);
    let mut out = Vec::new();
    if let Some(s) = s {
        match &s.red {
            Some(Flag {
                reason: FlagReason::AgentStopped { woken },
                raised_at,
                ..
            }) => {
                let how = match woken {
                    Some(t) => format!("woken at {}, without a result", clock(*t)),
                    None => format!(
                        "never woken: Pernix can't wake {}",
                        by.agent.map_or("this agent", |a| {
                            crate::role::expert_agent(a).map_or(a, |x| x.label)
                        })
                    ),
                };
                out.push(format!("Agent stopped {}: {how}", since(*raised_at)));
            }
            Some(Flag {
                reason: FlagReason::NoAgent,
                raised_at,
                ..
            }) => out.push(format!("No agent {}", since(*raised_at))),
            _ => {}
        }
        if let Some(q) = s.quiet_since.filter(|_| s.red.is_none())
            && now - q.0 >= INACTIVE_MS
        {
            out.push(format!("Inactive for {}", age(now - q.0)));
        }
        match &s.wait {
            // A wait for the foreman is a foreman step (flag below); here only the sentence (R10.10).
            Some(w) if &*w.what == "foreman" => out.push(format!(
                "The coordinator asked the foreman and waits until {}",
                clock(w.until)
            )),
            Some(w) => out.push(format!("Waits until {}: {}", clock(w.until), w.what)),
            None => {}
        }
        for d in s.decisions.iter().flatten() {
            let mut l = format!("{} may be outdated", doc_label(*d));
            if let Some(id) = decide {
                let _ = write!(
                    l,
                    ": decide with `pernix doc decide {id} {} --fits|--matters --reason <text>`",
                    name(d)
                );
            }
            out.push(l);
        }
    }
    for f in flags.iter() {
        // Shown above as the red label.
        if !matches!(
            f.reason,
            FlagReason::AgentStopped { .. } | FlagReason::NoAgent
        ) {
            let label = match &f.reason {
                FlagReason::Dependency { target, .. } => format!("Blocked by {target}"),
                _ => flag_label(&f, by.assigned).to_owned(),
            };
            out.push(format!("{label} {}", since(f.raised_at)));
        }
    }
    out
}

/// `states` on one line, each label after two spaces, as the board's card prints it.
fn states_text(s: Option<&Standing>, flags: &FlagSet, now: i64, by: Holder<'_>) -> String {
    let mut out = String::new();
    for l in states(s, flags, now, by, None) {
        let _ = write!(out, "  {l}");
    }
    out
}

/// `HH:MM` of `secs` on this computer's clock (quiet-items R10.7).
#[cfg(unix)]
#[allow(unsafe_code)]
fn local_hm(secs: i64) -> Option<(i64, i64)> {
    let t = libc::time_t::try_from(secs).ok()?;
    // SAFETY: `localtime_r` writes only into `tm`, which this function owns.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let p = unsafe { libc::localtime_r(&raw const t, &raw mut tm) };
    (!p.is_null()).then(|| (i64::from(tm.tm_hour), i64::from(tm.tm_min)))
}

/// `HH:MM` of `secs` on this computer's clock (quiet-items R10.7).
// shortcut: today's daylight saving offset, wrong only for a time on the other side of a change
#[cfg(windows)]
#[allow(unsafe_code)]
fn local_hm(secs: i64) -> Option<(i64, i64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    // `FILETIME` counts 100 ns from 1601-01-01.
    let ticks = secs.checked_add(11_644_473_600)?.checked_mul(10_000_000)?;
    let utc = FILETIME {
        dwLowDateTime: u32::try_from(ticks & 0xFFFF_FFFF).ok()?,
        dwHighDateTime: u32::try_from(ticks >> 32).ok()?,
    };
    let mut local = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: reads `utc` and writes only into `local`, both owned by this function.
    let ok = unsafe { FileTimeToLocalFileTime(&raw const utc, &raw mut local) } != 0;
    let min =
        ((i64::from(local.dwHighDateTime) << 32) | i64::from(local.dwLowDateTime)) / 600_000_000;
    ok.then_some((min / 60 % 24, min % 60))
}

/// `HH:MM` of `t`, on the local clock when it can be read.
fn clock(t: Millis) -> String {
    hm(t, local_hm(t.0.div_euclid(1000)))
}

/// `local` as `HH:MM`; without it the time in UTC, which then says so.
fn hm(t: Millis, local: Option<(i64, i64)>) -> String {
    if let Some((h, m)) = local {
        return format!("{h:02}:{m:02}");
    }
    let min = t.0.div_euclid(60_000).rem_euclid(24 * 60);
    format!("{:02}:{:02} UTC", min / 60, min % 60)
}

/// CI and why it has no checks: "no checks" apart from "checks passed" (it_80e0f27af1).
fn ci_text(pr: &pernix_model::PrState) -> String {
    use pernix_model::Ci;
    let ci = name(&pr.ci);
    match (pr.ci, pr.checks.is_some()) {
        (Ci::Green, true) => format!("{ci}: checks passed"),
        (Ci::Green, false) => format!("{ci}: no checks"),
        (Ci::Pending, false) if pr.conflict => {
            format!("{ci}: checks do not run while the PR conflicts")
        }
        (Ci::Pending, false) => format!("{ci}: no check has started"),
        _ => ci,
    }
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or_else(|| "-".into(), |v| v.to_string())
}

// ---- formatters ----

fn status_text(status: Status, outcome: Option<Outcome>) -> String {
    match outcome {
        Some(Outcome::Superseded(id)) if status == Status::Abandoned => format!("replaced by {id}"),
        _ => name(&status),
    }
}

/// Kebab name of an optional value, `-` when unset.
fn named<T: Serialize>(v: Option<&T>) -> String {
    v.map_or_else(|| "-".into(), |x| name(x))
}

fn board(out: &mut dyn Write, b: &Board<'_>) -> Result<(), Local> {
    for e in &b.entries {
        let model = e.model.unwrap_or("-");
        let ro = if e.writable { "" } else { "  [ro]" };
        let err = e.error.map(|x| format!("  ! {x}")).unwrap_or_default();
        let by = Holder {
            agent: e
                .start_agent
                .as_ref()
                .and_then(|a| a.agent.as_ref().map(|a| a.as_str()))
                .or(e.agent),
            assigned: e.liveness.is_some_and(|l| l != LivenessState::Gone),
        };
        let st = states_text(e.standing.as_ref(), &e.flags, b.at.0, by);
        let pss = format!(
            "{}/{}/{}",
            named(e.priority.as_ref()),
            named(e.size.as_ref()),
            named(e.category.as_ref())
        );
        w(writeln!(
            out,
            "{}  {}  {}  {}  {pss}  {}  [{} · {model}]{st}{ro}{err}",
            e.id,
            name(&e.ty),
            status_text(e.status, e.outcome),
            since(b.at.0, e.status_since),
            e.title,
            assignee(&e.assignee),
        ))?;
    }
    Ok(())
}

/// One line per required expert a doc waits for without an answer, as `doc submit` and
/// `item show` print them (required-consult "Texts").
fn missing_text(item: ItemId, docs: &[MissingExperts]) -> String {
    let mut s = String::new();
    for d in docs {
        let doc = match d.doc {
            DocKind::Requirements => "requirements",
            DocKind::Design => "design",
            DocKind::TestCases => "test cases",
            DocKind::Tasks => "tasks",
        };
        for e in &d.experts {
            let _ = writeln!(
                s,
                "No answer from \"{0}\" yet. It is required for the {doc}. Run: pernix expert ask \"{0}\" --item {item} \"<question>\"",
                e.name
            );
        }
    }
    s
}

fn item(out: &mut dyn Write, v: &ItemView<'_>, o: Opts) -> Result<(), Local> {
    let n = o.now;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{}  {}  {} {}\n{}",
        v.id,
        name(&v.ty),
        status_text(v.status, v.outcome),
        since(n, v.status_since),
        v.title
    );
    let _ = writeln!(
        s,
        "project {}  repo {}  login {}",
        v.project, v.repo, v.login
    );
    let _ = writeln!(
        s,
        "agent {}  model {}  effort {}  assignee {}",
        opt(v.agent),
        opt(v.model),
        v.effort.map_or_else(|| "-".into(), |e| name(&e)),
        assignee(&v.assignee)
    );
    let _ = writeln!(
        s,
        "priority {}  size {}  category {}",
        named(v.priority.as_ref()),
        named(v.size.as_ref()),
        named(v.category.as_ref())
    );
    for r in v.role_agents.iter().flatten() {
        let _ = writeln!(
            s,
            "role {}  {}  ({})",
            r.role.as_str(),
            role_entry(&r.entry),
            name(&r.level)
        );
    }
    if let Some(r) = &v.start_request {
        let _ = writeln!(
            s,
            "start requested  by {}  {}",
            actor(&r.by),
            since(n, r.at)
        );
    }
    s.push_str("\nDescription\n");
    s.push_str(if o.html {
        v.description_html
    } else {
        v.description
    });
    if !s.ends_with('\n') {
        s.push('\n');
    }
    if !v.deps.is_empty() {
        s.push_str("\nDependencies\n");
        for d in v.deps.iter() {
            let _ = writeln!(s, "{}  until {}", d.target, name(&d.until));
        }
    }
    if !v.attachments.is_empty() {
        s.push_str("\nAttachments\n");
        for a in &v.attachments {
            let _ = writeln!(
                s,
                "{}  {}  {}  {}  {}",
                a.id,
                a.name,
                a.size,
                name(&a.kind),
                name(&a.origin)
            );
        }
    }
    if let Some(docs) = &v.docs {
        s.push_str("\nDocs\n");
        for (kind, d) in DocKind::ALL.iter().zip(docs.iter()) {
            let _ = writeln!(s, "{}  {}  {}", name(kind), name(&d.gate), opt(d.current));
        }
    }
    if let Some(docs) = &v.missing_experts {
        s.push_str(&missing_text(v.id, docs));
    }
    let _ = writeln!(
        s,
        "\nReview  rounds {}  rejections {}  overrides {}  cap {}",
        v.review.rounds.len(),
        v.review.rejections,
        v.review.overrides,
        opt(v.review.cap)
    );
    let _ = writeln!(
        s,
        "QA  {}  runs {}  rejections {}  overrides {}  cap {}",
        name(&v.qa.phase),
        v.qa.runs.len(),
        v.qa.rejections,
        v.qa.overrides,
        opt(v.qa.cap)
    );
    if let Some(pr) = &v.pr {
        let _ = writeln!(
            s,
            "PR  #{}  head {}  ci {}  conflict {}  verdict {}",
            pr.number,
            pr.head,
            ci_text(pr),
            pr.conflict,
            name(&pr.verdict)
        );
    }
    if !v.assignments.is_empty() {
        s.push_str("\nAssignments\n");
        for a in &v.assignments {
            let end = a
                .end
                .as_ref()
                .map(|e| format!("  ended {}", name(&e.reason)))
                .unwrap_or_default();
            let pause = if a.pause.is_some() { "  paused" } else { "" };
            let _ = writeln!(
                s,
                "{}  {}  {}  {}{end}{pause}",
                a.dispatch,
                a.task,
                actor(&a.actor),
                utc(a.started)
            );
        }
    }
    if !v.threads.is_empty() {
        s.push_str("\nThreads\n");
        for t in &v.threads {
            let state = match t.state {
                ThreadStateView::Open => "open",
                ThreadStateView::Resolved { .. } => "resolved",
            };
            let _ = write!(s, "{}  {state}", t.id);
            if t.unread == Some(true) {
                s.push_str("  unread");
            }
            if let Some(title) = t.title {
                let _ = write!(s, "  {title}");
            }
            s.push('\n');
            for p in &t.posts {
                let _ = writeln!(s, "  {}  {}", actor(&p.author), utc(p.at));
                let body = if o.html { p.body_html } else { p.body };
                for l in body.lines() {
                    let _ = writeln!(s, "    {l}");
                }
            }
        }
    }
    s.push_str("\nHistory\n");
    for h in &v.history {
        let _ = write!(
            s,
            "{}  {}  {}  {}",
            utc(h.at),
            actor(&h.actor),
            name(&h.channel),
            variant(&*h.op)
        );
        if let Op::RoleAgent(c) = &*h.op {
            let _ = write!(s, "  {}", role_agent_text(c));
        }
        if let Op::StartBlocked(b) = &*h.op {
            let _ = write!(
                s,
                "  {} start failed while waiting for {}: {} ({})",
                role_label(b.role),
                b.kind.text(),
                b.reason,
                name(&b.terminal)
            );
        }
        // migrate R9.6: clients cannot reach channel `system`, so a native event never matches.
        if h.channel == Channel::System && h.id.key.starts_with("mig-") {
            s.push_str("  migrated");
        }
        s.push('\n');
    }
    let st = states(v.standing.as_ref(), &v.flags, n, item_holder(v), Some(v.id));
    if !st.is_empty() {
        s.push_str("\nFlags\n");
        for l in st {
            let _ = writeln!(s, "{l}");
        }
    }
    waiting(&mut s, v.waits.as_deref().unwrap_or_default());
    if let Some(t) = v.tampered.as_deref().filter(|t| !t.is_empty()) {
        let _ = writeln!(s, "\nTampered  {}", seal_paths(t));
    }
    s.push_str("\nMoves\n");
    for m in &v.moves {
        let verdict = match &m.verdict {
            MoveVerdictView::Unreachable => continue,
            MoveVerdictView::Allowed { needs } => format!("allowed{}", needs_text(*needs)),
            MoveVerdictView::Rejected { error, .. } => format!("rejected: {error}"),
        };
        let _ = writeln!(s, "{}: {verdict}", name(&m.to));
    }
    w(out.write_all(s.as_bytes()))
}

/// `openAssignment` and `itemAssigned` of `web/src/assign/model.ts`.
fn item_holder<'a>(v: &ItemView<'a>) -> Holder<'a> {
    let open = v.assignments.iter().find(|a| a.end.is_none());
    let gone = open
        .and_then(|a| a.liveness)
        .is_some_and(|l| l.state == LivenessState::Gone)
        || v.flags
            .get(FlagKind::Attention)
            .is_some_and(|f| f.reason == FlagReason::TerminalGone);
    Holder {
        agent: match open.map(|a| a.actor) {
            Some(ActorView::Agent { agent, .. }) => Some(agent),
            _ => v.agent,
        },
        assigned: open.is_some() && !gone,
    }
}

/// The `Waiting` block: one line per agent that waits for the person, oldest first (D12).
fn waiting(s: &mut String, waits: &[AgentWait]) {
    if waits.is_empty() {
        return;
    }
    s.push_str("\nWaiting\n");
    for w in waits {
        let who = w
            .name
            .as_deref()
            .map_or_else(|| name(&w.role), str::to_owned);
        let _ = write!(s, "{who} · {} · ", name(&w.agent));
        if let Some(m) = &w.model {
            let _ = write!(s, "{} · ", name(m));
        }
        let _ = writeln!(
            s,
            "{} · since {} · {}",
            name(&w.kind),
            utc(w.since),
            name(&w.terminal)
        );
    }
}

fn needs_text(n: pernix_model::wire::Needs) -> String {
    let all = [
        (n.reason, "reason"),
        (n.quote, "quote"),
        (n.override_, "override"),
        (n.confirm_drop, "confirm-drop"),
        (n.superseded_by, "superseded-by"),
        (n.pr_ref, "pr"),
        (n.assignee == Some(true), "assignee"),
    ];
    let names: Vec<&str> = all.iter().filter(|(b, _)| *b).map(|(_, s)| *s).collect();
    if names.is_empty() {
        String::new()
    } else {
        format!(", needs {}", names.join(", "))
    }
}

fn applied(out: &mut dyn Write, a: &Applied<'_>, o: Opts) -> Result<(), Local> {
    if o.created {
        w(writeln!(out, "{}", a.item))?;
    }
    let replay = if a.replayed { " (replay)" } else { "" };
    if a.events.is_empty() {
        return w(writeln!(out, "{}: no change{replay}", a.item));
    }
    for e in a.events.iter() {
        // R6-1: the create line already says it all; the declarations recorded with it stay quiet.
        let declared = matches!(&e.detail, EventDetail::Op(op) if matches!(**op,
            Op::QaDeclared { from: None, .. } | Op::AutoMerge { from: None, .. } | Op::AutoApprove { from: None, .. }));
        if o.created && declared {
            continue;
        }
        let extra = match &e.detail {
            EventDetail::Op(op) => match &**op {
                Op::AttachmentAdded(at) | Op::DocUploaded { attachment: at, .. } => {
                    format!("  {at}")
                }
                _ => String::new(),
            },
            _ => String::new(),
        };
        w(writeln!(out, "{}{extra}{replay}", e.summary))?;
        if let EventDetail::ChangesRequested {
            op,
            attachment,
            submission,
            notes,
            read,
            ..
        } = &e.detail
        {
            w(writeln!(out, "submission {submission}  notes {notes}"))?;
            if let Op::ChangesRequested { doc: Some(d), .. } = &**op
                && let Some(attachment) = attachment
                && let Some(docs) = a.item_view.as_ref().and_then(|v| v.docs.as_ref())
                && let Some(st) = docs.get(*d as usize)
            {
                w(writeln!(
                    out,
                    "gate {}: {}  ({attachment})",
                    name(d),
                    name(&st.gate)
                ))?;
            }
            w(writeln!(out, "read: {read}"))?;
        }
    }
    Ok(())
}

fn notes(out: &mut dyn Write, n: &Notes<'_>, o: Opts) -> Result<(), Local> {
    let mut list: Vec<_> = n.notes.iter().collect();
    list.sort_by_key(|x| x.number);
    for x in list {
        let lines = if x.lines.start == x.lines.end {
            x.lines.start.to_string()
        } else {
            format!("{}-{}", x.lines.start, x.lines.end)
        };
        w(writeln!(
            out,
            "{}:{lines}  #{}  {}  {}  {}",
            x.file,
            x.number,
            actor(&x.author),
            utc(x.at),
            name(&x.state)
        ))?;
        for l in x.quote.unwrap_or(x.excerpt).lines() {
            w(writeln!(out, "> {l}"))?;
        }
        let body = if o.html { x.body_html } else { x.body };
        w(out.write_all(body.as_bytes()))?;
        if !body.ends_with('\n') {
            w(writeln!(out))?;
        }
    }
    Ok(())
}

fn system(out: &mut dyn Write, s: &SystemStatus<'_>, now: i64) -> Result<(), Local> {
    use pernix_model::wire::OrcaStateView as O;
    let d = &s.daemon;
    let mut t = String::new();
    // A release build label is the tag (`v` + version): show the version once.
    let version = if d.build == d.version || d.build.strip_prefix('v') == Some(d.version) {
        d.version.to_owned()
    } else {
        format!("{} ({})", d.version, d.build)
    };
    let _ = writeln!(
        t,
        "daemon  {}  up {}  ui {} {}{}  cli {}  Starts at login: {}  orca install {}",
        version,
        age(i64::try_from(d.uptime_ms).unwrap_or(i64::MAX)),
        d.ui_addr,
        name(&d.ui),
        d.web
            .map_or_else(String::new, |w| format!("  web {}", name(&w))),
        d.cli_socket,
        d.starts_at_login
            .map_or_else(|| "No".into(), |s| format!("Yes · {}", name(&s.manager))),
        opt(d.orca_install_dir)
    );
    let ms = |x: u64| age(i64::try_from(x).unwrap_or(i64::MAX));
    // Orca read times are epoch ms (`status::build`); section ages are already ages.
    let ago = |x: u64| since(now, Millis(i64::try_from(x).unwrap_or(i64::MAX)));
    let mut state = match &s.orca.state {
        O::Connected {
            app_version,
            runtime_id,
            protocol,
            last_read,
            ..
        } => format!(
            "connected  app {app_version}  runtime {runtime_id}  protocol {}  last read {} ago",
            opt(*protocol),
            ago(*last_read)
        ),
        O::Degraded {
            app_version,
            protocol,
            cli,
            off,
            partial,
            last_read,
            ..
        } => {
            let mut x = format!(
                "degraded  app {app_version}  protocol {}  last read {} ago",
                opt(*protocol),
                ago(*last_read)
            );
            for c in cli {
                let _ = write!(
                    x,
                    "\n  cli-routed {} ({}, floor {}s)",
                    c.method, c.reason, c.floor_s
                );
            }
            for m in off {
                let _ = write!(x, "\n  off {} ({})", m.method, m.reason);
            }
            for m in partial {
                let _ = write!(
                    x,
                    "\n  partial {} ({} of {})",
                    m.method,
                    m.shown,
                    opt(m.total)
                );
            }
            x
        }
        O::Unsupported {
            app_version,
            reasons,
        } => {
            let mut x = format!("unsupported  app {}", opt(*app_version));
            for m in reasons {
                let _ = write!(x, "\n  {} ({})", m.method, m.reason);
            }
            x
        }
        O::Unavailable { reason, since } => {
            format!("unavailable  {reason}  for {}", ago(*since))
        }
    };
    // Ruling 2026-12-04 O2: a Connected state still says which terminals it could not read.
    if let O::Connected {
        unread_hosts: Some(n),
        ..
    }
    | O::Degraded {
        unread_hosts: Some(n),
        ..
    } = &s.orca.state
    {
        let _ = write!(
            state,
            "\n  Terminals on {n} other host{} were not read",
            if *n == 1 { "" } else { "s" }
        );
    }
    let o = &s.orca;
    let _ = writeln!(
        t,
        "orca  {state}\n  last good read {}  terminals {}  projects {}",
        o.last_good_read.map_or_else(|| "-".into(), ago),
        o.terminals,
        o.projects
    );
    for p in s.projects.iter().flatten() {
        let _ = writeln!(t, "  project {}  {}", p.key, p.name);
    }
    for sec in &o.sections {
        let _ = writeln!(
            t,
            "  section {}  {}  {}",
            sec.section,
            name(&sec.path),
            sec.age_ms.map_or_else(|| "-".into(), ms)
        );
    }
    if let Some(a) = &s.agents {
        let _ = write!(
            t,
            "agents  {}  {}",
            name(&a.source),
            read_age(a.read_at, now)
        );
        if let Some(r) = &a.reason {
            let _ = write!(t, "  {r}");
        }
        t.push('\n');
    }
    let y = &s.sync;
    let when = |m: Option<Millis>| m.map_or_else(|| "-".into(), |m| since(now, m));
    let _ = writeln!(
        t,
        "sync  {}  repos {}  last push {}  last fetch {}  commits waiting {}  own logins {}",
        sync_word(s),
        y.repos_scanned,
        when(y.last_push),
        when(y.last_fetch),
        y.commits_waiting,
        y.own_logins.join(", ")
    );
    for r in &s.repos {
        let _ = write!(
            t,
            "repo {}  {}  {}  project {}  login {}  machine {}  push {}  fetch {}  items {}  {}",
            r.repo,
            r.name,
            r.path,
            opt(r.project),
            opt(r.login),
            opt(r.machine),
            when(r.last_push),
            when(r.last_fetch),
            r.items,
            repo_state(&r.state)
        );
        if let Some(c) = &r.ci {
            let _ = write!(
                t,
                "  ci {} items {} last {} next {}",
                name(&c.state),
                c.items,
                c.last_ok.map_or_else(|| "never".into(), |m| since(now, m)),
                c.next.map_or_else(|| "-".into(), |m| age(m.0 - now))
            );
            if c.head_mismatch > 0 {
                let _ = write!(t, " mismatch {}", c.head_mismatch);
            }
            if let Some(u) = c.until {
                let _ = write!(t, " until {}", age(u.0 - now));
            }
        }
        t.push('\n');
        if let Some(command) = r.ci.and_then(|c| c.command) {
            let _ = writeln!(t, "  run: {command}");
        }
        if let RepoState::PushNeedsCredentials { command }
        | RepoState::FetchNeedsCredentials { command } = r.state
        {
            let _ = writeln!(t, "  run: {command}");
        }
    }
    w(out.write_all(t.as_bytes()))
}

/// Sync headline in plain words, as the web System page says it; never success when not everything was synced.
fn sync_word(s: &SystemStatus<'_>) -> String {
    let failing = s
        .repos
        .iter()
        .filter(|r| {
            matches!(
                r.state,
                RepoState::PushFailing { .. }
                    | RepoState::PushNeedsCredentials { .. }
                    | RepoState::FetchFailing { .. }
                    | RepoState::FetchNeedsCredentials { .. }
                    | RepoState::Unreadable { .. }
            )
        })
        .count();
    let login = s
        .repos
        .iter()
        .filter(|r| r.state == RepoState::NeedsLogin)
        .count();
    let scanned = s.sync.repos_scanned;
    if failing > 0 {
        format!(
            "{failing} repo{} failing",
            if failing == 1 { "" } else { "s" }
        )
    } else if scanned > 0 && login > 0 {
        format!(
            "{scanned} repo{} up to date, {login} need{} a GitHub login",
            if scanned == 1 { "" } else { "s" },
            if login == 1 { "s" } else { "" }
        )
    } else if scanned > 0 {
        "up to date".into()
    } else if login > 0 {
        "needs a GitHub login".into()
    } else {
        "nothing to sync".into()
    }
}

/// Variant name, with the reason of the failing states.
fn repo_state(s: &RepoState<'_>) -> String {
    let v = variant(s);
    match s {
        RepoState::PushFailing { reason }
        | RepoState::FetchFailing { reason }
        | RepoState::Unreadable { reason } => format!("{v} ({reason})"),
        _ => v,
    }
}

/// Kebab variant name of an externally tagged enum value.
fn variant<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(Value::String(s)) => s,
        Ok(Value::Object(m)) => m.keys().next().cloned().unwrap_or_default(),
        _ => "?".into(),
    }
}

/// [`error`], except `item restore`'s human-only refusal prints restore text (Q-D1).
pub fn refusal(err: &mut dyn Write, body: &[u8], shape: Shape) -> Result<u8, Local> {
    // `settings models add|rm` (custom-models D2, D20): the CLI text, not the web text.
    if let Shape::OwnModels(Some(agent)) = shape {
        let v: Value = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
        let e: Error<'_> = decode(&v)?;
        if let ErrorDetail::Rule(r) = &e.detail {
            let text = match &**r {
                RuleError::HumanOnly { .. } => Some(
                    "only the human, or the foreman with --quote, may change saved models"
                        .to_owned(),
                ),
                RuleError::Text(TextError::Shape {
                    field: TextField::ModelName,
                }) => Some(match own_model::of(agent.as_str()) {
                    Some(row) => format!("{} takes `{}`", row.agent, row.pattern),
                    None => format!("{} takes no saved model names", agent.as_str()),
                }),
                _ => None,
            };
            if let Some(text) = text {
                w(writeln!(err, "{text}"))?;
                return Ok(crate::exit::of_error(&e));
            }
        }
    }
    if let Shape::Start(id) = shape {
        let v: Value = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
        if let Some((count, limit)) = limit_full(&decode(&v)?) {
            w(writeln!(
                err,
                "In-progress item limit reached ({count}/{limit}): {id} not started. \
                 Use --force only on clear human instruction, an urgent request or a blocker."
            ))?;
            return Ok(crate::exit::Start::LimitReached.code());
        }
    }
    if shape == Shape::Restore {
        let v: Value = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
        let e: Error<'_> = decode(&v)?;
        if let ErrorDetail::Rule(r) = &e.detail
            && let RuleError::HumanOnly { .. } = &**r
        {
            w(writeln!(
                err,
                "{}: only the human may restore a sealed item",
                name(&e.kind)
            ))?;
            return Ok(crate::exit::of_error(&e));
        }
    }
    if shape == Shape::ReadMark {
        let v: Value = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
        let e: Error<'_> = decode(&v)?;
        if let ErrorDetail::BadRequest {
            field: "viewer", ..
        } = &e.detail
        {
            w(writeln!(
                err,
                "{}: read marks are kept for the human only",
                name(&e.kind)
            ))?;
            return Ok(crate::exit::of_error(&e));
        }
    }
    error(err, body)
}

/// Whether `body` is a refusal that linking a session to the item may fix: no open assignment,
/// or a start (`Shape::Start`) its status refuses. [`link_step`] decides with the item.
pub fn unlinked(body: &[u8], shape: Shape) -> bool {
    use pernix_model::Action as A;
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    let Ok(e) = Error::deserialize(&v) else {
        return false;
    };
    let ErrorDetail::Rule(r) = &e.detail else {
        return false;
    };
    match &**r {
        RuleError::NoOpenAssignment { action } => {
            matches!(
                action,
                A::RecordBranch | A::RecordPush | A::Resume | A::Start
            )
        }
        RuleError::WrongStage { .. }
        | RuleError::InvalidTransition { .. }
        | RuleError::Preconditions(_) => matches!(shape, Shape::Start(_)),
        _ => false,
    }
}

/// The next step after an [`unlinked`] refusal on `item`: an agent's item past In Progress, or
/// in Specifying or In Progress with no open assignment, is linked with `item dispatched`.
pub fn link_step(err: &mut dyn Write, item: &Value) {
    let open = || {
        item["assignments"]
            .as_array()
            .is_some_and(|a| a.iter().any(|r| r["end"].is_null()))
    };
    let links = match item["status"].as_str() {
        Some("code-review" | "qa" | "pr") => true,
        Some("specifying" | "in-progress") => !open(),
        _ => false,
    };
    if links
        && item["assignee"] != "human"
        && let Some(id) = item["id"].as_str()
    {
        let _ = writeln!(
            err,
            "next step: link the resumed or new session with pernix item dispatched {id}"
        );
    }
}

/// `(open, total)` of a refusal whose primary failure is T7 `DagIncomplete` (RG2).
fn dag_open(e: &Error<'_>) -> Option<(u16, u16)> {
    match &e.detail {
        ErrorDetail::Rule(r) => match &**r {
            RuleError::Preconditions(p) => match p.primary {
                PreFailure::DagIncomplete { open, total } => Some((open, total)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// Whether `body` is a T7 refusal for an incomplete DAG.
pub fn dag_incomplete(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| Error::deserialize(&v).ok().and_then(|e| dag_open(&e)))
        .is_some()
}

/// The RG2 text of a T7 `dag-incomplete` refusal of `id`, coords from its item read, then the
/// usual `failed:` lines; exit 10. `None` when `body` is no such refusal.
pub fn t7_refusal(
    err: &mut dyn Write,
    id: ItemId,
    item: &Value,
    body: &[u8],
) -> Result<Option<u8>, Local> {
    let v: Value = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
    let e: Error<'_> = decode(&v)?;
    let Some((open, total)) = dag_open(&e) else {
        return Ok(None);
    };
    let head = format!("{}: {id} cannot move to Code Review", name(&e.kind));
    let coords = item["dag"]["coords"]
        .as_array()
        .filter(|_| item["dag"]["from"].is_string());
    match coords {
        None => w(writeln!(
            err,
            "{head}: no DAG yet; run pernix spec materialize {id}"
        ))?,
        Some(cs) => {
            let list: Vec<&str> = cs
                .iter()
                .filter(|c| c["removed"] != true && c["state"] != "approved")
                .filter_map(|c| c["coord"].as_str())
                .collect();
            w(writeln!(
                err,
                "{head}: DAG tasks not approved: {} ({open} of {total}); see pernix spec status {id}",
                list.join(", ")
            ))?;
        }
    }
    if let ErrorDetail::Rule(r) = &e.detail
        && let RuleError::Preconditions(p) = &**r
    {
        for f in p.failed.iter() {
            w(writeln!(err, "  failed: {}", name(&f)))?;
        }
    }
    Ok(Some(crate::exit::of_error(&e)))
}

/// `(count, limit)` of a refusal whose primary failure is `CapacityFull`. Only `Start` checks
/// capacity, so this is always a start refused at the in-progress limit (D17).
fn limit_full(e: &Error<'_>) -> Option<(u16, u16)> {
    match &e.detail {
        ErrorDetail::Rule(r) => match &**r {
            RuleError::Preconditions(p) => match p.primary {
                PreFailure::CapacityFull { running, cap } => Some((running, cap)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// Whether `body` refuses a move to Done for the actor, or because the PR is not merged or still
/// linked: [`done_step`] names who may or the open PR from the item.
pub fn done_refused(body: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    let Ok(e) = Error::deserialize(&v) else {
        return false;
    };
    let ErrorDetail::Rule(r) = &e.detail else {
        return false;
    };
    match &**r {
        RuleError::ActorNotAllowed {
            action: pernix_model::Action::Move(Status::Done),
            ..
        } => true,
        RuleError::Preconditions(p) => {
            matches!(p.primary, PreFailure::NotMerged | PreFailure::PrLinked)
        }
        _ => false,
    }
}

/// The next step after a [`done_refused`] refusal on `item`. A Spike prints none: its Done (T15)
/// also allows its assignee.
pub fn done_step(err: &mut dyn Write, body: &[u8], item: &Value) {
    let pr = &item["pr"];
    let open = pr["merged"].is_null() && pr["closedAt"].is_null();
    let number = pr["number"].as_u64().filter(|_| open);
    let actor = serde_json::from_slice::<Value>(body)
        .is_ok_and(|v| v["detail"]["rule"].get("actor-not-allowed").is_some());
    // A merged PR counts as linked: the normal Done text applies until the PR closes unmerged.
    let linked = !pr.is_null() && pr["closedAt"].is_null();
    let step = match (actor, number) {
        (true, _) if item["type"] == "spike" => return,
        (true, _) if linked => "Only the foreman or the human can move an item to Done.".to_owned(),
        (true, _) => "Only the human, or the foreman on the human's word, can close an item without a pull request.".to_owned(),
        (false, Some(n)) => format!("Pull request #{n} is still open. The item closes after its merge."),
        (false, None) => return,
    };
    let _ = writeln!(err, "  next step: {step}");
}

/// What to do about a refused Done without a pull request (T19); T14 and T15 print none.
fn t19_step(p: &PreconditionReport) -> Option<&'static str> {
    if p.row != RowId::T19 {
        return None;
    }
    match p.primary {
        PreFailure::AssignmentNotEnded => Some(
            "an agent still works on this item. Move it back to Planned to end that work, or wait.",
        ),
        PreFailure::CleanupPending => Some(
            "the work folder of an agent is not cleaned up yet. The foreman removes it, or records it as kept, first.",
        ),
        _ => None,
    }
}

/// `wire::Error` body -> `<kind>: <message>` plus detail lines; returns the exit code.
pub fn error(err: &mut dyn Write, body: &[u8]) -> Result<u8, Local> {
    let v: Value = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
    let e: Error<'_> = decode(&v)?;
    // An own-model refusal prints the CLI text (custom-models D2, K4), not the web text.
    if let ErrorDetail::Rule(r) = &e.detail
        && let RuleError::OwnModel(o) = &**r
    {
        w(writeln!(err, "{}", o.cli()))?;
        return Ok(crate::exit::of_error(&e));
    }
    w(writeln!(err, "{}: {}", name(&e.kind), e.message))?;
    match &e.detail {
        ErrorDetail::Rule(r) => {
            if let RuleError::Preconditions(p) = &**r {
                for f in p.failed.iter() {
                    w(writeln!(err, "  failed: {}", name(&f)))?;
                }
                if let Some(step) = t19_step(p) {
                    w(writeln!(err, "  next step: {step}"))?;
                }
            }
        }
        ErrorDetail::NotVerified {
            reason,
            data_age_ms,
        } => {
            w(writeln!(err, "  reason: {}", variant(reason)))?;
            if let VerifyReason::InOrcaTerminalWithoutClaim { handle: Some(h) } = reason {
                w(writeln!(err, "  handle: {h}"))?;
            }
            if let Some(ms) = data_age_ms {
                w(writeln!(err, "  data age {}s", ms / 1000))?;
            }
            if matches!(
                reason,
                VerifyReason::AgentStateUnknown
                    | VerifyReason::InOrcaTerminalWithoutClaim { .. }
                    | VerifyReason::NoRow
                    | VerifyReason::PeerUnknown
            ) {
                w(writeln!(
                    err,
                    "  human: use a plain Orca terminal once Orca answers, a terminal outside Orca, or the web UI"
                ))?;
            }
        }
        _ => {}
    }
    if limit_full(&e).is_some() {
        return Ok(crate::exit::Start::LimitReached.code());
    }
    Ok(crate::exit::of_error(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::Until;
    use pernix_model::wire::StandingWait;

    fn flag(kind: FlagKind, reason: FlagReason, at: i64) -> Flag {
        Flag {
            kind,
            reason,
            raised_at: Millis(at),
        }
    }

    /// The words of quiet-items R10.1, with the tooltip text after a colon (R10.9).
    #[test]
    fn states_say_the_board_words() {
        let now = 3_600_000 * 20;
        let at = |min: i64| now - min * 60_000;
        let mut flags = FlagSet::EMPTY;
        flags.insert(flag(FlagKind::Blocked, FlagReason::Capacity, at(180)));
        let stopped = Standing {
            red: Some(flag(
                FlagKind::Attention,
                FlagReason::AgentStopped {
                    woken: Some(Millis(at(35 - 15))),
                },
                at(35),
            )),
            ..Standing::default()
        };
        let got = states(Some(&stopped), &flags, now, Holder::default(), None);
        assert_eq!(
            got,
            [
                format!(
                    "Agent stopped 35m: woken at {}, without a result",
                    clock(Millis(at(20)))
                ),
                "Blocked 3h".to_owned(),
            ]
        );
        let mut waiting = FlagSet::EMPTY;
        waiting.insert(flag(
            FlagKind::Blocked,
            FlagReason::Dependency {
                target: ItemId::parse("it_4c1a90be27").unwrap(),
                until: Until::Start,
                abandoned: false,
            },
            at(120),
        ));
        assert_eq!(
            states(None, &waiting, now, Holder::default(), None),
            ["Blocked by it_4c1a90be27 2h".to_owned()]
        );
        // A running wait holds the quiet timer, so the two never come together.
        let waits = Standing {
            wait: Some(StandingWait {
                until: Millis(at(-300)),
                what: "load test".into(),
            }),
            ..Standing::default()
        };
        assert_eq!(
            states(Some(&waits), &FlagSet::EMPTY, now, Holder::default(), None),
            [format!(
                "Waits until {}: load test",
                clock(Millis(at(-300)))
            )]
        );
        let idle = Standing {
            quiet_since: Some(Millis(at(20))),
            ..Standing::default()
        };
        assert_eq!(
            states(Some(&idle), &FlagSet::EMPTY, now, Holder::default(), None),
            ["Inactive for 20m"]
        );
        let short = Standing {
            quiet_since: Some(Millis(at(4))),
            ..Standing::default()
        };
        assert!(states(Some(&short), &FlagSet::EMPTY, now, Holder::default(), None).is_empty());
        let no_agent = Standing {
            red: Some(flag(FlagKind::Attention, FlagReason::NoAgent, at(480))),
            ..Standing::default()
        };
        assert_eq!(
            states(
                Some(&no_agent),
                &FlagSet::EMPTY,
                now,
                Holder::default(),
                None
            ),
            ["No agent 8h"]
        );
        let mut foreman = FlagSet::EMPTY;
        foreman.insert(flag(FlagKind::WaitingForeman, FlagReason::Asked, at(42)));
        assert_eq!(
            states(None, &foreman, now, Holder::default(), None),
            ["Waiting on foreman 42m"]
        );
    }

    /// An agent Pernix can not wake is named as on the card (`stoppedInfo` of `Card.tsx`).
    #[test]
    fn a_never_woken_agent_is_named() {
        let red = Standing {
            red: Some(flag(
                FlagKind::Attention,
                FlagReason::AgentStopped { woken: None },
                0,
            )),
            ..Standing::default()
        };
        let line = |agent| {
            let by = Holder {
                agent,
                assigned: true,
            };
            states(Some(&red), &FlagSet::EMPTY, 35 * 60_000, by, None)
        };
        assert_eq!(
            line(Some("codex")),
            ["Agent stopped 35m: never woken: Pernix can't wake Codex"]
        );
        assert_eq!(
            line(None),
            ["Agent stopped 35m: never woken: Pernix can't wake this agent"]
        );
    }

    /// R10.10: a wait for the foreman is told in a sentence, without "Waits until".
    #[test]
    fn a_wait_for_the_foreman_is_a_sentence() {
        let until = Millis(3_600_000);
        let s = Standing {
            wait: Some(StandingWait {
                until,
                what: "foreman".into(),
            }),
            ..Standing::default()
        };
        assert_eq!(
            states(Some(&s), &FlagSet::EMPTY, 0, Holder::default(), None),
            [format!(
                "The coordinator asked the foreman and waits until {}",
                clock(until)
            )]
        );
    }

    /// R10.6: `item list` names each doc, `item show` the command too.
    #[test]
    fn open_decisions_have_a_label_each() {
        let s = Standing {
            decisions: Some(vec![DocKind::Design, DocKind::TestCases]),
            ..Standing::default()
        };
        let by = Holder::default();
        assert_eq!(
            states(Some(&s), &FlagSet::EMPTY, 0, by, None),
            ["Design may be outdated", "Test cases may be outdated"]
        );
        let id: ItemId = serde_json::from_str("\"it_0123456789\"").expect("id");
        assert_eq!(
            states(Some(&s), &FlagSet::EMPTY, 0, by, Some(id))[1],
            "Test cases may be outdated: decide with `pernix doc decide it_0123456789 \
             test-cases --fits|--matters --reason <text>`"
        );
    }

    /// R10.2: every flag in the board's words, `now` below one minute.
    #[test]
    fn flags_say_the_board_words() {
        use FlagKind as K;
        use FlagReason as R;
        let now = 50 * 60_000;
        let line = |kind, reason, at, assigned| {
            let mut flags = FlagSet::EMPTY;
            flags.insert(flag(kind, reason, at));
            let by = Holder {
                agent: None,
                assigned,
            };
            states(None, &flags, now, by, None).join("|")
        };
        for (kind, reason, assigned, want) in [
            (K::Tampered, R::SealMismatch, true, "Tampered 50m"),
            (K::Attention, R::DispatchLost, true, "Needs attention 50m"),
            (K::Attention, R::PrConflict, true, "Merge conflict 50m"),
            (K::Attention, R::PrConflict, false, "Needs attention 50m"),
            (K::Attention, R::CiStalled, true, "CI not read 50m"),
            (K::Attention, R::MergeRefused, true, "Merge refused 50m"),
            (
                K::WaitingHuman,
                R::MergePermission,
                true,
                "Waiting on you 50m",
            ),
            (K::Paused, R::Paused, true, "Paused 50m"),
        ] {
            assert_eq!(line(kind, reason, 0, assigned), want);
        }
        let at = now - 45_000;
        assert_eq!(line(K::Blocked, R::Capacity, at, true), "Blocked now");
    }

    #[test]
    fn a_clock_without_local_time_says_utc() {
        let t = Millis(15 * 3_600_000);
        assert_eq!(hm(t, None), "15:00 UTC");
        assert_eq!(hm(t, Some((17, 5))), "17:05");
    }

    #[test]
    fn clock_is_hours_and_minutes() {
        let c = clock(Millis(1_798_000_000_000));
        assert_eq!(c.len(), 5);
        assert_eq!(c.as_bytes()[2], b':');
    }

    /// stdout whose reader is gone (`pernix item create … | head -c0`).
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// `settings listen` text is the design C11 sample.
    #[test]
    fn listen_text() {
        let body = serde_json::json!({
            "port": 4417,
            "loopback": "127.0.0.1:4417",
            "addrs": [
                {"addr": "100.101.102.103", "url": "http://100.101.102.103:4417",
                 "iface": "utun4 Tailscale", "tailscale": true, "allowUnencrypted": false,
                 "state": "serving"},
                {"addr": "192.168.1.20", "url": "http://192.168.1.20:4417", "iface": "en0",
                 "tailscale": false, "allowUnencrypted": true, "state": "absent"},
            ],
            "candidates": [{"addr": "192.168.1.31", "iface": "en1", "tailscale": false}],
            "desk": true,
        });
        let mut o = Vec::new();
        let body = serde_json::to_vec(&body).expect("json");
        human(&mut o, Shape::Listen, &body, Opts::default()).expect("prints");
        assert_eq!(
            String::from_utf8(o).expect("utf-8"),
            "127.0.0.1:4417        loopback         always on\n\
             100.101.102.103:4417  utun4 Tailscale  serving\n\
             192.168.1.20:4417     en0              absent   unencrypted allowed\n\
             candidates:\n  en1  192.168.1.31\n"
        );
    }

    /// R2-1: a broken stdout pipe after a successful command is a quiet success, any other
    /// write error stays exit 5.
    #[test]
    fn broken_pipe_is_quiet() {
        let body = br#"{"id":"it_0123456789"}"#;
        assert_eq!(w(json(&mut Closed, body)), Ok(()));
        assert_eq!(
            human(&mut Closed, Shape::Other, b"", Opts::default()),
            Ok(())
        );
        let other: io::Result<()> = Err(io::ErrorKind::PermissionDenied.into());
        assert_eq!(w(other), Err(Local::Local));
    }

    /// R6-1: `item create --qa` prints the id and the created line, not the declarations
    /// create records with it.
    #[test]
    fn create_prints_no_declaration_lines() {
        use pernix_model::wire::{ActorView, Applied, EventDetail, EventId, EventKind, EventView};
        use pernix_model::{Channel, ItemId, Millis, Op, Status};
        let item = ItemId::parse("it_3f9a01c2d4").unwrap();
        let ev = |kind, summary: &str, op: Op| EventView {
            id: EventId {
                item,
                key: "k_7a2f",
                group: 0,
            },
            pos: 0,
            boot: 7,
            at: Millis(1),
            actor: ActorView::Human,
            channel: Channel::CliTerminal,
            kind,
            summary: summary.to_owned().into(),
            detail: EventDetail::Op(std::borrow::Cow::Owned(op)),
            thread: None,
        };
        let created = Op::Created {
            status: Status::Planned,
            quote: None,
        };
        let a = Applied {
            item,
            replayed: false,
            events: vec![
                ev(EventKind::Created, "T: created in Planned", created),
                ev(
                    EventKind::Field,
                    "T: qa yes",
                    Op::QaDeclared {
                        from: None,
                        to: true,
                    },
                ),
                ev(
                    EventKind::Field,
                    "T: auto merge yes",
                    Op::AutoMerge {
                        from: None,
                        to: Some(true),
                    },
                ),
            ]
            .into(),
            item_view: None,
        };
        let body = serde_json::to_vec(&a).unwrap();
        let mut out = Vec::new();
        let o = Opts {
            created: true,
            ..Opts::default()
        };
        human(&mut out, Shape::Applied, &body, o).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text, "it_3f9a01c2d4\nT: created in Planned\n");
        let mut out = Vec::new();
        human(&mut out, Shape::Applied, &body, Opts::default()).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("T: qa yes\n"));
    }

    #[test]
    fn start_moves_show_needs_assignee() {
        let n = pernix_model::wire::Needs {
            assignee: Some(true),
            ..Default::default()
        };
        assert_eq!(needs_text(n), ", needs assignee");
        assert_eq!(needs_text(pernix_model::wire::Needs::default()), "");
    }

    #[test]
    fn seal_restore_and_path_text() {
        let sha = "ab".repeat(20);
        let body = format!(
            r#"{{"item":"it_0000000000","sealedCommit":"{sha}","paths":[
            {{"path":"a.md","change":"changed","text":"@@ -1 +1 @@\n-x\n+y\n","truncated":false,"sealed":null,"current":null}},
            {{"path":"b.bin","change":"added","text":null,"truncated":false,"sealed":null,"current":{{"size":3,"oid":"{sha}"}}}}]}}"#
        );
        let mut o = Vec::new();
        human(&mut o, Shape::Seal, body.as_bytes(), Opts::default()).unwrap();
        assert_eq!(
            String::from_utf8(o).unwrap(),
            format!(
                "it_0000000000  sealed at {sha}\n\nchanged  a.md\n@@ -1 +1 @@\n-x\n+y\n\nadded  b.bin\n  binary or over 64 KiB: sealed -, current 3 bytes {sha}\n"
            )
        );
        let body = br#"{"item":"it_0000000000","paths":[{"path":"a.md","change":"changed"}]}"#;
        let mut o = Vec::new();
        human(&mut o, Shape::Restore, body, Opts::default()).unwrap();
        assert_eq!(
            String::from_utf8(o).unwrap(),
            "restored it_0000000000: changed a.md\n"
        );
        let mut o = Vec::new();
        human(
            &mut o,
            Shape::Other,
            br#"{"path":"/x/items/it_1"}"#,
            Opts::default(),
        )
        .unwrap();
        assert_eq!(String::from_utf8(o).unwrap(), "/x/items/it_1\n");
    }

    /// DS4: `thread read` agent refusal text; other `bad-request` fields keep the generic text.
    #[test]
    fn read_mark_refusal_text() {
        let body = br#"{"kind":"bad-request","detail":{"bad-request":{"field":"viewer"}},"message":"bad viewer"}"#;
        let mut e = Vec::new();
        let code = refusal(&mut e, body, Shape::ReadMark).unwrap();
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "bad-request: read marks are kept for the human only\n"
        );
        let mut e = Vec::new();
        assert_eq!(refusal(&mut e, body, Shape::Other), Ok(code));
        assert!(!String::from_utf8(e).unwrap().contains("human only"));
    }

    #[test]
    fn read_mark_text() {
        let body = br#"{"item":"it_3f9a01c201","thread":"th_3f9a01c201","upTo":"po_3f9a01c203"}"#;
        let mut o = Vec::new();
        human(&mut o, Shape::ReadMark, body, Opts::default()).unwrap();
        assert_eq!(
            String::from_utf8(o).unwrap(),
            "th_3f9a01c201 read up to po_3f9a01c203\n"
        );
    }

    /// Q-D1: restore's human-only refusal prints restore text; other shapes keep the rule text.
    #[test]
    fn restore_refusal_text() {
        let body = br#"{"kind":"rule","detail":{"rule":{"human-only":{"action":"override"}}},"message":"only the human may override"}"#;
        let mut e = Vec::new();
        assert_eq!(refusal(&mut e, body, Shape::Restore), Ok(10));
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "rule: only the human may restore a sealed item\n"
        );
        let mut e = Vec::new();
        assert_eq!(refusal(&mut e, body, Shape::Applied), Ok(10));
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "rule: only the human may override\n"
        );
    }

    /// A sync says when its PR/CI reads do not start now, and why.
    #[test]
    fn sync_says_when_ci_is_not_read_now() {
        let line = |reads: u32, wait: Value| {
            let mut v = serde_json::json!({"synced": "r1", "ciReads": reads});
            if !wait.is_null() {
                v["ciWait"] = wait;
            }
            let mut out = Vec::new();
            other(&mut out, &v, 1_000).unwrap();
            String::from_utf8(out).unwrap()
        };
        let wait = |limited: bool, next: Option<i64>| serde_json::json!({"rateLimited": limited, "next": next});
        assert_eq!(
            line(2, Value::Null),
            "r1: fetch queued; PR/CI read queued for 2 item(s)\n"
        );
        assert_eq!(
            line(2, wait(false, Some(26_000))),
            "r1: fetch queued; PR/CI not read yet for 2 item(s), next read in 25s: the last forced read was under 30s ago\n"
        );
        assert_eq!(
            line(2, wait(true, Some(1_201_000))),
            "r1: fetch queued; PR/CI not read yet for 2 item(s), next read in 20m: GitHub rate limit\n"
        );
        assert_eq!(
            line(2, wait(false, None)),
            "r1: fetch queued; PR/CI not read: the daemon's CI reader has stopped\n"
        );
    }

    #[test]
    fn ages_and_utc() {
        assert_eq!(age(45_000), "45s");
        assert_eq!(age(12 * 60_000), "12m");
        assert_eq!(age(6 * 3_600_000), "6h");
        assert_eq!(age(3 * 86_400_000), "3d");
        assert_eq!(age(-5), "0s");
        assert_eq!(utc(Millis(1_767_225_600_000)), "2026-01-01T00:00:00Z");
        assert_eq!(
            utc(Millis(951_782_400_000 + 3_661_000)),
            "2000-02-29T01:01:01Z"
        );
        assert_eq!(utc(Millis(0)), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn error_lines() {
        let body = br#"{"kind":"not-verified","detail":{"not-verified":{"reason":"stale","dataAgeMs":42000}},"message":"terminal claim not verified"}"#;
        let mut e = Vec::new();
        assert_eq!(error(&mut e, body), Ok(13));
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "not-verified: terminal claim not verified\n  reason: stale\n  data age 42s\n"
        );
        let mut e = Vec::new();
        assert_eq!(error(&mut e, b"nope"), Err(Local::Internal));
        // A reason with data prints its name only; the handle gets its own line.
        let body = br#"{"kind":"not-verified","detail":{"not-verified":{"reason":{"in-orca-terminal-without-claim":{"handle":"term_ab"}},"dataAgeMs":null}},"message":"m"}"#;
        let mut e = Vec::new();
        assert_eq!(error(&mut e, body), Ok(13));
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "not-verified: m\n  reason: in-orca-terminal-without-claim\n  handle: term_ab\n  human: use a plain Orca terminal once Orca answers, a terminal outside Orca, or the web UI\n"
        );
        let body = br#"{"kind":"not-verified","detail":{"not-verified":{"reason":"agent-state-unknown","dataAgeMs":3000}},"message":"m"}"#;
        let mut e = Vec::new();
        assert_eq!(error(&mut e, body), Ok(13));
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "not-verified: m\n  reason: agent-state-unknown\n  data age 3s\n  human: use a plain Orca terminal once Orca answers, a terminal outside Orca, or the web UI\n"
        );
        let body = br#"{"kind":"not-verified","detail":{"not-verified":{"reason":"peer-unknown","dataAgeMs":null}},"message":"m"}"#;
        let mut e = Vec::new();
        assert_eq!(error(&mut e, body), Ok(13));
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "not-verified: m\n  reason: peer-unknown\n  human: use a plain Orca terminal once Orca answers, a terminal outside Orca, or the web UI\n"
        );
        // A changed handle without a row prints the hint too: a human's plain terminal can get it.
        let body = br#"{"kind":"not-verified","detail":{"not-verified":{"reason":"no-row","dataAgeMs":0}},"message":"m"}"#;
        let mut e = Vec::new();
        assert_eq!(error(&mut e, body), Ok(13));
        assert_eq!(
            String::from_utf8(e).unwrap(),
            "not-verified: m\n  reason: no-row\n  data age 0s\n  human: use a plain Orca terminal once Orca answers, a terminal outside Orca, or the web UI\n"
        );
        // A refused Done without a pull request (T19) says what to do.
        let t19 = |pre: &str, primary: &str| {
            let body = format!(
                r#"{{"kind":"rule","detail":{{"rule":{{"preconditions":{{"row":"T19","checked":["{pre}"],"failed":["{pre}"],"primary":"{primary}"}}}}}},"message":"m"}}"#
            );
            let mut e = Vec::new();
            assert_eq!(error(&mut e, body.as_bytes()), Ok(10));
            String::from_utf8(e).unwrap()
        };
        assert_eq!(
            t19("assignment-ended", "assignment-not-ended"),
            "rule: m\n  failed: assignment-ended\n  next step: an agent still works on this item. Move it back to Planned to end that work, or wait.\n"
        );
        assert_eq!(
            t19("cleanup-done", "cleanup-pending"),
            "rule: m\n  failed: cleanup-done\n  next step: the work folder of an agent is not cleaned up yet. The foreman removes it, or records it as kept, first.\n"
        );
        // A refused Done says who may (TC2), or names the open PR from the item (TC5).
        let step = |body: &str, item: Value| {
            assert!(done_refused(body.as_bytes()));
            let mut e = Vec::new();
            done_step(&mut e, body.as_bytes(), &item);
            String::from_utf8(e).unwrap()
        };
        let actor = r#"{"kind":"rule","detail":{"rule":{"actor-not-allowed":{"role":"AS","action":{"move":"done"}}}},"message":"m"}"#;
        let merge = r#"{"kind":"rule","detail":{"rule":{"preconditions":{"row":"T14","checked":["merged-recorded"],"failed":["merged-recorded"],"primary":"not-merged"}}},"message":"m"}"#;
        let open = serde_json::json!({"type": "task", "pr": {"number": 7, "merged": null}});
        let none = serde_json::json!({"type": "task", "pr": null});
        assert_eq!(
            step(actor, none.clone()),
            "  next step: Only the human, or the foreman on the human's word, can close an item without a pull request.\n"
        );
        assert_eq!(
            step(actor, open.clone()),
            "  next step: Only the foreman or the human can move an item to Done.\n"
        );
        assert_eq!(
            step(
                actor,
                serde_json::json!({"type": "task", "pr": {"number": 7, "merged": "abc"}})
            ),
            "  next step: Only the foreman or the human can move an item to Done.\n"
        );
        assert_eq!(
            step(actor, serde_json::json!({"type": "spike", "pr": null})),
            ""
        );
        assert_eq!(
            step(merge, open),
            "  next step: Pull request #7 is still open. The item closes after its merge.\n"
        );
        assert_eq!(step(merge, none), "");
    }

    #[test]
    fn system_prints_the_needs_credentials_command() {
        use pernix_model::wire::{
            DaemonInfo, OrcaStateView, OrcaView, ReadPath, RepoRow, SectionAge, SyncView, UiState,
        };
        use std::borrow::Cow;
        let sec = SectionAge {
            section: "terminals",
            path: ReadPath::Cli,
            age_ms: Some(3000),
        };
        let row = |repo, state| RepoRow {
            repo,
            name: repo,
            path: "/scratch/main",
            project: Some("proj"),
            login: None,
            last_push: None,
            last_fetch: None,
            items: 2,
            state,
            machine: None,
            ci: None,
        };
        let s = SystemStatus {
            daemon: DaemonInfo {
                version: "0.0.1",
                build: "b",
                uptime_ms: 61_000,
                ui_addr: "127.0.0.1:1",
                ui: UiState::Ok,
                cli_socket: "/scratch/sock",
                starts_at_login: None,
                orca_install_dir: None,
                watch_journal: None,
                read_marks: None,
                web: None,
                host: None,
                listen: Vec::new(),
            },
            orca: OrcaView {
                state: OrcaStateView::Unavailable {
                    reason: "no-socket",
                    since: 5000,
                },
                last_good_read: None,
                terminals: 0,
                projects: 0,
                sections: [sec; 9],
                socket: None,
                terminals_with_items: None,
            },
            sync: SyncView {
                repos_scanned: 1,
                last_push: None,
                last_fetch: None,
                commits_waiting: 0,
                own_logins: Cow::Borrowed(&[]),
            },
            repos: vec![
                row(
                    "r1",
                    RepoState::PushNeedsCredentials {
                        command: "git -C /scratch/main push",
                    },
                ),
                row(
                    "r2",
                    RepoState::FetchNeedsCredentials {
                        command: "git -C /x fetch",
                    },
                ),
            ],
            projects: None,
            agents: None,
            in_progress: None,
            footprint: None,
        };
        let body = serde_json::to_vec(&s).unwrap();
        let mut o = Vec::new();
        human(&mut o, Shape::System, &body, Opts::default()).unwrap();
        let t = String::from_utf8(o).unwrap();
        assert!(t.contains("\n  section terminals  cli  3s\n"), "{t}");
        assert!(
            t.contains("repo r1  r1  /scratch/main  project proj  login -"),
            "{t}"
        );
        assert!(
            t.contains("push-needs-credentials\n  run: git -C /scratch/main push\n"),
            "{t}"
        );
        assert!(t.contains("  run: git -C /x fetch\n"), "{t}");
        assert!(t.contains("orca  unavailable  no-socket"), "{t}");
        assert!(t.contains("  Starts at login: No  "), "{t}");
        assert!(t.contains("daemon  0.0.1 (b)  up "), "{t}");
        let mut s = s;
        s.daemon.starts_at_login = Some(pernix_model::wire::StartsAtLogin {
            manager: pernix_model::wire::ServiceManager::Launchd,
            crash_restart: true,
        });
        let mut o = Vec::new();
        let body = serde_json::to_vec(&s).unwrap();
        human(&mut o, Shape::System, &body, Opts::default()).unwrap();
        let t = String::from_utf8(o).unwrap();
        assert!(t.contains("  Starts at login: Yes · launchd  "), "{t}");
    }

    #[test]
    fn system_prints_web_state() {
        use pernix_model::wire::{
            DaemonInfo, OrcaStateView, OrcaView, ReadPath, SectionAge, SyncView, UiState, WebState,
        };
        use std::borrow::Cow;
        let sec = SectionAge {
            section: "terminals",
            path: ReadPath::Cli,
            age_ms: None,
        };
        let mut s = SystemStatus {
            daemon: DaemonInfo {
                version: "0.0.1",
                build: "v0.0.1",
                uptime_ms: 1,
                ui_addr: "127.0.0.1:1",
                ui: UiState::Ok,
                cli_socket: "/scratch/sock",
                starts_at_login: None,
                orca_install_dir: None,
                watch_journal: None,
                read_marks: None,
                web: Some(WebState::Embedded),
                host: None,
                listen: Vec::new(),
            },
            orca: OrcaView {
                state: OrcaStateView::Unavailable {
                    reason: "no-socket",
                    since: 1,
                },
                last_good_read: None,
                terminals: 0,
                projects: 0,
                sections: [sec; 9],
                socket: None,
                terminals_with_items: None,
            },
            sync: SyncView {
                repos_scanned: 0,
                last_push: None,
                last_fetch: None,
                commits_waiting: 0,
                own_logins: Cow::Borrowed(&[]),
            },
            repos: vec![],
            projects: None,
            agents: None,
            in_progress: None,
            footprint: None,
        };
        let run_at = |s: &SystemStatus<'_>, now| {
            let mut o = Vec::new();
            human(
                &mut o,
                Shape::System,
                &serde_json::to_vec(s).unwrap(),
                Opts {
                    now,
                    ..Opts::default()
                },
            )
            .unwrap();
            String::from_utf8(o).unwrap()
        };
        let run = |s: &SystemStatus<'_>| run_at(s, 0);
        let t = run(&s);
        assert!(t.contains("daemon  0.0.1  up "), "{t}");
        assert!(t.contains("ui 127.0.0.1:1 ok  web embedded  cli "), "{t}");
        s.daemon.web = None;
        let t = run(&s);
        assert!(t.contains("ui 127.0.0.1:1 ok  cli "), "{t}");
        assert!(!t.contains(" web "), "{t}");

        // Orca times are epoch ms: printed as their age at `now`, never as the raw value.
        let now = 1_796_399_250_000_i64;
        let at = |ago: i64| u64::try_from(now - ago).unwrap();
        s.orca.last_good_read = Some(at(2_000));
        s.orca.state = OrcaStateView::Connected {
            app_version: "1.4.285",
            runtime_id: "rt",
            protocol: Some(3),
            unread_hosts: None,
            last_read: at(2_000),
        };
        let t = run_at(&s, now);
        assert!(t.contains("  last read 2s ago\n"), "{t}");
        assert!(!t.contains("were not read"), "{t}");
        // Ruling 2026-12-04 O2: hosts whose terminals Orca did not read get one plain line.
        if let OrcaStateView::Connected { unread_hosts, .. } = &mut s.orca.state {
            *unread_hosts = Some(2);
        }
        let t = run_at(&s, now);
        assert!(
            t.contains(" ago\n  Terminals on 2 other hosts were not read\n"),
            "{t}"
        );
        assert!(t.contains("  last good read 2s  "), "{t}");
        s.orca.state = OrcaStateView::Degraded {
            app_version: "1.4.285",
            protocol: Some(3),
            cli: vec![],
            off: vec![],
            partial: vec![pernix_model::wire::PartialList {
                method: "terminal-list",
                reason: "partial",
                shown: 5,
                total: Some(40),
            }],
            unread_hosts: Some(1),
            last_read: at(3 * 60_000),
        };
        let t = run_at(&s, now);
        assert!(t.contains("  last read 3m ago\n"), "{t}");
        assert!(t.contains("\n  partial terminal-list (5 of 40)\n"), "{t}");
        assert!(
            t.contains("\n  Terminals on 1 other host were not read\n"),
            "{t}"
        );
        s.orca.state = OrcaStateView::Unavailable {
            reason: "no-socket",
            since: at(2 * 3_600_000),
        };
        assert!(run_at(&s, now).contains("unavailable  no-socket  for 2h\n"));

        // Sync headline: plain words, never success when nothing was synced.
        assert!(run(&s).contains("\nsync  nothing to sync  repos 0  "));
        let row = |state| pernix_model::wire::RepoRow {
            repo: "r",
            name: "r",
            path: "/scratch/r",
            project: None,
            login: None,
            last_push: None,
            last_fetch: None,
            items: 0,
            state,
            machine: None,
            ci: None,
        };
        s.repos = vec![row(RepoState::NeedsLogin), row(RepoState::SkippedNotGit)];
        assert!(run(&s).contains("\nsync  needs a GitHub login  repos 0  "));
        s.sync.repos_scanned = 1;
        s.repos = vec![row(RepoState::InSync), row(RepoState::NeedsLogin)];
        // Some synced, others need a login: the headline names the gap.
        assert!(run(&s).contains("\nsync  1 repo up to date, 1 needs a GitHub login  repos 1  "));
        s.repos.pop();
        assert!(run(&s).contains("\nsync  up to date  repos 1  "));
        s.repos.push(row(RepoState::Unreadable { reason: "x" }));
        assert!(run(&s).contains("\nsync  1 repo failing  repos 1  "));
    }

    #[test]
    fn empty_body_is_queued() {
        let mut o = Vec::new();
        human(&mut o, Shape::Other, b"", Opts::default()).unwrap();
        assert_eq!(o, b"queued\n");
    }

    #[test]
    fn merge_requested_is_one_line() {
        let body = br#"{"item":"it_0123456789","replayed":true,"events":[],"itemView":null}"#;
        let mut o = Vec::new();
        human(&mut o, Shape::MergeRequested, body, Opts::default()).unwrap();
        assert_eq!(
            o,
            b"merge requested; the daemon merges when ready (replay)\n"
        );
    }

    #[test]
    fn waiting_block_lines() {
        let waits: Vec<AgentWait> = serde_json::from_value(serde_json::json!([
            {"role": "architect", "agent": "claude", "model": "claude-opus-5-5",
             "kind": "permission", "since": 1_798_372_440_000_i64, "terminal": "term_3f1c"},
            {"role": "expert", "name": "reviewer", "agent": "opencode",
             "kind": "sign-in", "since": 1_798_372_440_000_i64, "terminal": "term_3f1c"},
        ]))
        .unwrap();
        let mut s = String::new();
        waiting(&mut s, &waits);
        assert_eq!(
            s,
            "\nWaiting\n\
             architect · claude · claude-opus-5-5 · permission · since 2026-12-27T11:54:00Z · term_3f1c\n\
             reviewer · opencode · sign-in · since 2026-12-27T11:54:00Z · term_3f1c\n"
        );
        let mut none = String::new();
        waiting(&mut none, &[]);
        assert!(none.is_empty());
    }
}
