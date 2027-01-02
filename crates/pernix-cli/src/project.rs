//! `pernix project` (project-store D9): reads of `GET /api/project` and `/api/project/history`,
//! writes through `POST /api/project/commands`, each on `?project=<stored key>`.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::text::parse_idem_key;
use pernix_model::wire::{
    CharterView, ContextKind, ContextView, Error, ErrorDetail, PauseBy, PauseRequest,
    ProjectCommand, ProjectEventView, ProjectView, ResumeRequest, RulingView, SystemStatus,
};
use pernix_model::{ProjectEventId, ProjectKey, RulingSource};
use serde::Deserialize;
use serde_json::Value;

use crate::cli::{
    CharterEdit, ContextChange, Global, Project, ProjectArgs, ProjectRuling as Ruling,
};
use crate::exit::Local;
use crate::http::{self, Body, Head, Headers, Method};
use crate::migrate::specs::parse_utc_seconds;
use crate::out::{actor, utc};
use crate::{Env, conn, out};

pub fn run(
    a: &ProjectArgs,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match flow(a, global, env, out, err) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn flow(
    a: &ProjectArgs,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    // Local inputs first: a bad flag or file sends nothing.
    let cmd = command(&a.verb, err)?;
    let d = Daemon::open(global, env, err).ok_or(Local::Unreachable.code())?;
    if let Project::Pause { .. } | Project::Resume { .. } = &a.verb {
        return pauses(&d, &a.verb, global, out, err);
    }
    let key = match &a.project {
        Some(k) => k.as_str().to_owned(),
        None => default_key(&d, err)?,
    };
    let query = format!("project={}", crate::build::pct(&key));
    let Some(cmd) = cmd else {
        if let Project::History = a.verb {
            let body = history(&d, &query, err)?;
            return print_read(&a.verb, global.json, &body, out, err);
        }
        let all = matches!(a.verb, Project::Rulings { all: true });
        let path = "/api/project";
        let retired = if all { "&retired=true" } else { "" };
        let body = d.answer(
            Method::Get,
            &format!("{path}?{query}{retired}"),
            &[],
            None,
            err,
        )?;
        return print_read(&a.verb, global.json, &body, out, err);
    };
    let k = idem_key(global).ok_or_else(|| {
        let _ = writeln!(err, "no entropy for an idempotency key; pass --key");
        Local::Local.code()
    })?;
    // shortcut: wire commands have no fallible serialize path.
    let json = serde_json::to_vec(&cmd).unwrap_or_default();
    let path = format!("/api/project/commands?{query}");
    let body = d.answer(Method::Post, &path, &json, Some(&k), err)?;
    if global.json {
        return line(out, &String::from_utf8_lossy(&body));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| internal(err))?;
    line(out, v["summary"].as_str().unwrap_or("Saved."))
}

/// `pernix project pause|resume` (pause-agents C8): one POST on the pause route, no `--project`
/// default. Refusals print the daemon text through `answer`.
fn pauses(
    d: &Daemon,
    verb: &Project,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let keys = |ks: &[ProjectKey]| ks.iter().map(|k| k.as_str().to_owned()).collect();
    let (path, json) = match verb {
        Project::Pause {
            projects,
            reason,
            quote,
        } => (
            "/api/pauses",
            serde_json::to_vec(&PauseRequest {
                projects: keys(projects),
                reason: reason.clone(),
                quote: quote.clone(),
            }),
        ),
        Project::Resume { projects, quote } => (
            "/api/pauses/resume",
            serde_json::to_vec(&ResumeRequest {
                projects: keys(projects),
                quote: quote.clone(),
            }),
        ),
        _ => return Err(internal(err)),
    };
    let json = json.map_err(|_| internal(err))?;
    let body = d.answer(Method::Post, path, &json, None, err)?;
    if global.json {
        return line(out, &String::from_utf8_lossy(&body));
    }
    line(out, "Saved.")
}

/// History rows a page asks. The daemon also ends a page at 4 MiB of rows (one row at least,
/// under 1 MiB even for an escape-heavy charter), so a page stays under the CLI's reply cap.
const PAGE: usize = 20;

/// Every history page newest first, joined into one JSON array (F5).
fn history(d: &Daemon, query: &str, err: &mut dyn Write) -> Result<Vec<u8>, u8> {
    let mut all = b"[".to_vec();
    let mut before = String::new();
    loop {
        let path = format!("/api/project/history?{query}&limit={PAGE}{before}");
        let body = d.answer(Method::Get, &path, &[], None, err)?;
        // Through `Value`: rows borrow strings, and escaped text cannot borrow from the bytes.
        let v: Value = serde_json::from_slice(&body).map_err(|_| internal(err))?;
        let rows = Vec::<ProjectEventView<'_>>::deserialize(&v).map_err(|_| internal(err))?;
        // The daemon's bytes, not a re-encode: `[` and `]` dropped, rows joined by `,`.
        if let Some(inner) = body
            .get(1..body.len().saturating_sub(1))
            .filter(|b| !b.is_empty())
        {
            if all.len() > 1 {
                all.push(b',');
            }
            all.extend_from_slice(inner);
        }
        // A short page may be byte-bounded: only an empty page ends the walk.
        match rows.last() {
            Some(last) => before = format!("&before={}", last.id),
            None => break,
        }
    }
    all.push(b']');
    Ok(all)
}

// ---- local inputs ----

pub(crate) fn usage(err: &mut dyn Write, msg: &str) -> u8 {
    let _ = writeln!(err, "{msg}");
    Local::Usage.code()
}

/// UTF-8 file text; exit 5 when missing, unreadable or not UTF-8.
pub(crate) fn read_text(p: &Path, err: &mut dyn Write) -> Result<Box<str>, u8> {
    let local = |err: &mut dyn Write, e: &dyn std::fmt::Display| {
        let _ = writeln!(err, "{}: {e}", p.display());
        Local::Local.code()
    };
    let b = fs::read(p).map_err(|e| local(err, &e))?;
    String::from_utf8(b)
        .map(Into::into)
        .map_err(|_| local(err, &"not UTF-8"))
}

/// The write body of a write verb; `None` for reads.
fn command(verb: &Project, err: &mut dyn Write) -> Result<Option<ProjectCommand>, u8> {
    Ok(Some(match verb {
        Project::Charter {
            edit:
                Some(CharterEdit::Edit {
                    file,
                    base,
                    resolves,
                }),
        } => {
            let base = match base.as_str() {
                "none" => None,
                b => Some(ProjectEventId::parse(b).map_err(|_| {
                    usage(err, "--base: expected a rev like pe_0123456789, or none")
                })?),
            };
            ProjectCommand::SaveCharter {
                base,
                text: read_text(file, err)?,
                resolves: (!resolves.is_empty()).then(|| resolves.clone().into()),
            }
        }
        Project::Ruling(Ruling::Add {
            quote,
            quote_file,
            item,
            given,
        }) => {
            let quote = match (quote, quote_file) {
                (Some(q), _) => q.as_str().into(),
                (None, Some(f)) => read_text(f, err)?,
                // clap requires one of the two.
                (None, None) => return Err(usage(err, "--quote or --quote-file is required")),
            };
            let given = match given {
                None => None,
                Some(g) => Some(
                    parse_utc_seconds(g)
                        .ok_or_else(|| usage(err, "--given: expected YYYY-MM-DDTHH:MM:SSZ"))?,
                ),
            };
            // D7: a ruling cited on an item came from its thread, else it was verbal.
            let source = if item.is_some() {
                RulingSource::Thread
            } else {
                RulingSource::Verbal
            };
            ProjectCommand::AddRuling {
                quote,
                given,
                source: Some(source),
                item: item.map(|i| i.to_string().into()),
            }
        }
        Project::Ruling(Ruling::Retire { id }) => ProjectCommand::RetireRuling { id: *id },
        Project::Context {
            change: Some(ContextChange::Add { path, link, why }),
            ..
        } => ProjectCommand::AddContext {
            path: path.as_deref().map(Into::into),
            link: link.as_deref().map(Into::into),
            why: why.as_str().into(),
        },
        Project::Context {
            change: Some(ContextChange::Rm { id }),
            ..
        } => ProjectCommand::RemoveContext { id: *id },
        Project::Context {
            change:
                Some(ContextChange::Note {
                    title,
                    text,
                    machine,
                    replaces,
                }),
            ..
        } => ProjectCommand::AddNote {
            title: title.as_str().into(),
            text: text.as_str().into(),
            machine: machine.as_deref().map(Into::into),
            replaces: *replaces,
        },
        Project::RoleAgent(a) => ProjectCommand::SetRoleAgent {
            role: a.role,
            entry: a.entry(),
            quote: a.quote.as_deref().map(Into::into),
        },
        _ => return Ok(None),
    }))
}

pub(crate) fn idem_key(global: &Global) -> Option<Box<str>> {
    if let Some(k) = &global.key {
        return Some(k.as_str().into());
    }
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).ok()?;
    let k = format!("pj-{:016x}", u64::from_le_bytes(b));
    parse_idem_key(&k).ok().map(|_| k.into())
}

// ---- daemon ----

pub(crate) struct Daemon {
    data: PathBuf,
    listener: PathBuf,
    token: [u8; 64],
    timeout: Duration,
    terminal: Option<Box<str>>,
    agent: Option<Box<str>>,
}

impl Daemon {
    pub(crate) fn open(global: &Global, env: &Env, err: &mut dyn Write) -> Option<Daemon> {
        let Some(data) = conn::data_dir(global.data_dir.as_deref(), env) else {
            let _ = writeln!(err, "no data dir: set HOME or pass --data-dir");
            return None;
        };
        // For the messages only: without `run/pipe` on Windows the service is down, as without the
        // socket on Unix, and `connect` says so.
        let listener = conn::listener(&data).unwrap_or_else(|_| data.join("run").join("pipe"));
        let token = match conn::token(&data) {
            Ok(t) => t,
            Err(e) => {
                conn::unreachable(err, &data, &listener, &e);
                return None;
            }
        };
        Some(Daemon {
            data,
            listener,
            token,
            timeout: Duration::from_secs(global.timeout),
            terminal: crate::build::claim(env),
            agent: crate::build::agent(env),
        })
    }

    /// Finds the listener again on each call: on Windows a service that starts writes `run/pipe`.
    /// Never connects to that file itself: it would get the token (R1.2).
    fn connect(&self) -> Result<conn::Conn, Local> {
        conn::listener(&self.data)
            .and_then(|l| conn::connect(&l, self.timeout))
            .map_err(|_| Local::Unreachable)
    }

    /// `/healthz` (protocol check, unless `health` is false), then one request.
    fn call(
        &self,
        method: Method,
        path: &str,
        body: &[u8],
        key: Option<&str>,
        health: bool,
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), Local> {
        let mut c = self.connect()?;
        let _ = c.set_read_timeout(Some(self.timeout));
        let h = Headers {
            token: &self.token,
            terminal: self.terminal.as_deref(),
            agent: self.agent.as_deref(),
            key,
        };
        if health && let Some(r) = http::healthz(&mut c, &h, err)? {
            return Ok(r);
        }
        let b = if body.is_empty() {
            Body::Empty
        } else {
            Body::Json(body)
        };
        let head = http::request(&mut c, method, path, &h, b)?;
        let body = http::read_body(&mut c, &head)?;
        Ok((head, body))
    }

    /// The 200 body; anything else printed with its exit code.
    pub(crate) fn answer(
        &self,
        method: Method,
        path: &str,
        body: &[u8],
        key: Option<&str>,
        err: &mut dyn Write,
    ) -> Result<Vec<u8>, u8> {
        let (head, body) = self.reply(method, path, body, key, err)?;
        self.ok_body(path, &head, body, err)
    }

    /// One request, its status and body as they came; a lost connection printed with its code.
    pub(crate) fn reply(
        &self,
        method: Method,
        path: &str,
        body: &[u8],
        key: Option<&str>,
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), u8> {
        self.call(method, path, body, key, true, err).map_err(|l| {
            let code = self.lost(err, l);
            if let Some(k) = key.filter(|_| l == Local::Unreachable) {
                let _ = writeln!(err, "rerun with --key {k} to retry without a second write");
            }
            code
        })
    }

    /// The 200 body of `reply`; anything else printed with its exit code.
    pub(crate) fn ok_body(
        &self,
        path: &str,
        head: &Head,
        body: Vec<u8>,
        err: &mut dyn Write,
    ) -> Result<Vec<u8>, u8> {
        if head.status == 200 {
            return Ok(body);
        }
        if !head.json {
            let _ = writeln!(err, "internal: HTTP {} from pernixd", head.status);
            return Err(Local::Internal.code());
        }
        if path.starts_with("/api/project") && no_route(&body) {
            let _ = writeln!(
                err,
                "pernixd {} does not know pernix project; upgrade pernixd",
                self.version()
            );
            return Err(crate::exit::code(pernix_model::wire::ErrorKind::NotFound));
        }
        Err(out::error(err, &body).unwrap_or_else(|l| {
            let _ = writeln!(err, "internal: undecodable error body from pernixd");
            l.code()
        }))
    }

    /// A `POST` whose answer streams (`expert draft`, expert-settings D3): no read timeout, the answer
    /// read to its end. A JSON error answer comes back as its status and body, as `answer` reads it.
    pub(crate) fn stream(
        &self,
        path: &str,
        body: &[u8],
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), u8> {
        let r = self.stream_once(path, body, err);
        r.map_err(|l| self.lost(err, l))
    }

    fn stream_once(
        &self,
        path: &str,
        body: &[u8],
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), Local> {
        let mut c = self.connect()?;
        let h = Headers {
            token: &self.token,
            terminal: self.terminal.as_deref(),
            agent: self.agent.as_deref(),
            key: None,
        };
        if let Some(r) = http::healthz(&mut c, &h, err)? {
            return Ok(r);
        }
        let head = http::request(&mut c, Method::Post, path, &h, Body::Json(body))?;
        let b = http::read_all(&mut c, &head)?;
        Ok((head, b))
    }

    /// The daemon's version from `/healthz`; `unknown` when it does not answer.
    fn version(&self) -> String {
        let v = self
            .call(Method::Get, "/healthz", &[], None, false, &mut io::sink())
            .ok()
            .and_then(|(_, b)| serde_json::from_slice::<Value>(&b).ok());
        v.as_ref()
            .and_then(|v| v["version"].as_str())
            .unwrap_or("unknown")
            .to_owned()
    }

    pub(crate) fn lost(&self, err: &mut dyn Write, l: Local) -> u8 {
        conn::lost(err, l, &self.data, &self.listener)
    }
}

/// `not-found` id `route`: a daemon older than the project routes (R12.2).
pub(crate) fn no_route(body: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    Error::deserialize(&v).is_ok_and(|e| matches!(e.detail, ErrorDetail::NotFound { id: "route" }))
}

pub(crate) fn internal(err: &mut dyn Write) -> u8 {
    let _ = writeln!(err, "internal: unexpected response from pernixd");
    Local::Internal.code()
}

/// `RepoRow.project` of the open repo holding the current directory (D9).
pub(crate) fn default_key(d: &Daemon, err: &mut dyn Write) -> Result<String, u8> {
    let body = d.answer(Method::Get, "/api/system", &[], None, err)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| internal(err))?;
    let sys = SystemStatus::deserialize(&v).map_err(|_| internal(err))?;
    let cwd = std::env::current_dir().and_then(fs::canonicalize).ok();
    let row = sys
        .repos
        .iter()
        .filter_map(|r| Some((fs::canonicalize(r.path).ok()?, r)))
        .filter(|(p, _)| cwd.as_ref().is_some_and(|c| c.starts_with(p)))
        .max_by_key(|(p, _)| p.as_os_str().len());
    match row {
        None => Err(usage(
            err,
            "this directory is in no repo pernixd has open; pass --project <key>",
        )),
        Some((_, r)) => match r.project {
            Some(p) => Ok(p.to_owned()),
            None => Err(usage(
                err,
                "this repo has no project in Orca; pass --project <key>",
            )),
        },
    }
}

// ---- output ----

/// One entry; a note prints its title and machine, its text only when `full`. A note changed
/// apart on two clones names the other note of `all` that replaces the same one.
fn context_line(s: &mut String, c: &ContextView<'_>, all: &[ContextView<'_>], full: bool) {
    let target = match c.kind {
        ContextKind::Path => format!("path {}  {}", c.path.unwrap_or_default(), c.why),
        ContextKind::Link => format!("link {}  {}", c.link.unwrap_or_default(), c.why),
        ContextKind::Note => {
            let mut t = format!("note  {}", c.why);
            if let Some(m) = c.machine {
                let _ = write!(t, "  [machine {m}]");
            }
            let twin = all
                .iter()
                .find(|o| o.id != c.id && o.replaces.is_some() && o.replaces == c.replaces);
            if let Some(o) = twin {
                let _ = write!(t, "  [conflict with {}: merge into one]", o.id);
            }
            t
        }
    };
    let _ = writeln!(
        s,
        "{}  {target}  by {} at {}",
        c.id,
        actor(&c.by),
        utc(c.at)
    );
    if let (true, Some(n)) = (full, c.text) {
        for l in n.lines() {
            let _ = writeln!(s, "    {l}");
        }
    }
}

fn line(out: &mut dyn Write, s: &str) -> Result<(), u8> {
    writeln!(out, "{s}").map_err(|_| Local::Local.code())
}

fn print_read(
    verb: &Project,
    json: bool,
    body: &[u8],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let bad = || Local::Internal.code();
    let v: Value = serde_json::from_slice(body).map_err(|_| bad())?;
    if let Project::History = verb {
        if json {
            return line(out, &String::from_utf8_lossy(body));
        }
        let rows = Vec::<ProjectEventView<'_>>::deserialize(&v).map_err(|_| bad())?;
        let mut s = String::new();
        for r in &rows {
            let _ = writeln!(
                s,
                "{}  {}  {}  by {}",
                utc(r.at),
                out::name(&r.kind),
                r.id,
                actor(&r.by)
            );
        }
        return write(out, &s);
    }
    let p = ProjectView::deserialize(&v).map_err(|_| bad())?;
    let mut s = String::new();
    match verb {
        // The daemon's field order: re-encode the typed views, not the (key-sorted) `Value`.
        Project::Rulings { .. } if json => return line(out, &to_json(&p.rulings)),
        Project::Context {
            change: Some(ContextChange::Show { id }),
            ..
        } => {
            let Some(c) = p.context.iter().find(|c| c.id == *id) else {
                return Err(usage(err, &format!("{id} is no active context entry")));
            };
            if json {
                return line(out, &to_json(c));
            }
            context_line(&mut s, c, &p.context, true);
        }
        Project::Context { .. } if json => return line(out, &to_json(&p.context)),
        _ if json => return line(out, &String::from_utf8_lossy(body)),
        Project::Rulings { .. } => p.rulings.iter().for_each(|r| ruling(&mut s, r)),
        Project::Context { full, .. } => {
            for c in &p.context {
                context_line(&mut s, c, &p.context, *full);
            }
        }
        Project::Charter { .. } => {
            if let Some(c) = &p.charter {
                s.push_str(c.text);
                if !c.text.ends_with('\n') {
                    s.push('\n');
                }
            } else {
                s.push_str("no charter saved\n");
            }
            conflicts(&mut s, &p);
        }
        _ => {
            let _ = writeln!(s, "project {}  repos {}", p.project, p.repos);
            if let Some(z) = &p.pause {
                let by = match z.by {
                    PauseBy::Human => "you",
                    PauseBy::Foreman => "the foreman",
                };
                let reason = z.reason.as_deref().map(|r| format!(": {r}"));
                let _ = writeln!(
                    s,
                    "paused by {by} at {}{}",
                    utc(z.at),
                    reason.unwrap_or_default()
                );
            }
            match &p.charter {
                None => s.push_str("charter none\n"),
                Some(c) => {
                    let _ = writeln!(s, "charter {}", saved(c));
                    if let Some(head) = c.text.lines().find(|l| !l.trim().is_empty()) {
                        let _ = writeln!(s, "  {head}");
                    }
                }
            }
            let _ = writeln!(
                s,
                "rulings {}  context {}",
                p.rulings.len(),
                p.context.len()
            );
            for r in &p.unreadable {
                let _ = writeln!(s, "unreadable project data in {r}");
            }
            conflicts(&mut s, &p);
        }
    }
    write(out, &s)
}

fn to_json<T: serde::Serialize>(v: &T) -> String {
    // shortcut: wire views have no fallible serialize path.
    serde_json::to_string(v).unwrap_or_default()
}

fn write(out: &mut dyn Write, s: &str) -> Result<(), u8> {
    out.write_all(s.as_bytes()).map_err(|_| Local::Local.code())
}

/// `version <v> (<rev>) saved by <who> at <when>`.
fn saved(c: &CharterView<'_>) -> String {
    format!(
        "version {} ({}) saved by {} at {}",
        c.version,
        c.rev,
        actor(&c.by),
        utc(c.at)
    )
}

/// One line per unresolved conflict, then the command that settles them all (D4).
fn conflicts(s: &mut String, p: &ProjectView<'_>) {
    if p.conflicts.is_empty() {
        return;
    }
    for c in &p.conflicts {
        let _ = writeln!(s, "conflict: {} is not in the current charter", saved(c));
    }
    let base = p
        .charter
        .as_ref()
        .map_or_else(|| "none".into(), |c| c.rev.to_string());
    let _ = write!(s, "resolve: pernix project charter edit --base {base}");
    for c in &p.conflicts {
        let _ = write!(s, " --resolves {}", c.rev);
    }
    s.push_str(" --file <f>\n");
}

fn ruling(s: &mut String, r: &RulingView<'_>) {
    let _ = write!(
        s,
        "{}  given {}  {}",
        r.id,
        utc(r.given),
        out::name(&r.source)
    );
    if let Some(i) = r.item {
        let _ = write!(s, "  item {i}");
    }
    let _ = write!(s, "  by {} at {}", actor(&r.by), utc(r.at));
    if let (Some(by), Some(at)) = (&r.retired_by, r.retired_at) {
        let _ = write!(s, "  retired by {} at {}", actor(by), utc(at));
    }
    s.push('\n');
    for l in r.quote.lines() {
        let _ = writeln!(s, "  {l}");
    }
}

#[cfg(test)]
mod tests {
    use pernix_model::Millis;
    use pernix_model::wire::ActorView;

    use super::*;

    fn note(n: u8, replaces: Option<ProjectEventId>) -> ContextView<'static> {
        ContextView {
            id: ProjectEventId::from_raw([n; 5]),
            kind: ContextKind::Note,
            path: None,
            link: None,
            text: Some("Run bin/pnpm.mjs\nwith node 22."),
            machine: (n == 2).then_some("mac-1"),
            replaces,
            why: "pnpm does not start",
            by: ActorView::Human,
            at: Millis(0),
        }
    }

    /// it_3402bde059 D4: one line per entry, text only when full; two notes that change one
    /// note name each other.
    #[test]
    fn note_lines_title_machine_conflict_text() {
        let old = Some(ProjectEventId::from_raw([9; 5]));
        let all = [note(1, None), note(2, old), note(3, old)];
        let mut s = String::new();
        context_line(&mut s, &all[0], &all, false);
        assert!(s.contains("  note  pnpm does not start  by "), "{s}");
        assert!(!s.contains("node 22") && !s.contains("conflict"), "{s}");
        let mut s = String::new();
        context_line(&mut s, &all[1], &all, true);
        let want = format!(
            "  note  pnpm does not start  [machine mac-1]  [conflict with {}: merge into one]  by ",
            all[2].id
        );
        assert!(s.contains(&want), "{s}");
        assert!(
            s.ends_with("\n    Run bin/pnpm.mjs\n    with node 22.\n"),
            "{s}"
        );
    }
}
