//! Executes a `Plan`: key derivation (DC10), file refs (DC11), composite failure report (R5.2).
//!
//! Steps run in order over one connection; values fed forward live as `serde_json::Value`
//! (created id, staged bodies, the item read, the system read). All output waits until the
//! last body is read and the watchdog is disarmed (DC4, DC6).

use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::text::{TextError, check_body};
use serde_json::Value;

use crate::Env;
use crate::build::{BodyT, Fill, Hole, Pick, Plan, Route, Step, step_key};
use crate::cli::Global;
use crate::conn::{self, Conn, Watchdog};
use crate::exit::Local;
use crate::forms;
use crate::help_guard;
use crate::http::{self, Body, Head, Headers, Method};
use crate::login;
use crate::media::{self, Refused};
use crate::out::{self, Shape};
use crate::spawn;
use crate::start;
use crate::svc;

/// The daemon's pause line for this agent, once, before exit (pause-agents C6, R3.7).
pub fn paused(err: &mut dyn Write) {
    if let Some(l) = crate::http::PAUSED.get() {
        let _ = writeln!(err, "{l}");
    }
}

/// `pernix watch`: clap flags plus the global ones into `WatchOpts`; the loop owns the exit code.
pub fn watch(
    a: &crate::cli::WatchArgs,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let opts = crate::watch::WatchOpts {
        data_dir: global.data_dir.clone(),
        timeout: global.timeout,
        items: a.items.clone(),
        threads: a.threads.clone(),
        board: a.board.into(),
        project: a.project.clone(),
        repo: a.repo.clone(),
        no_board: a.no_board.into(),
        drain: a.drain.into(),
        json: global.json.into(),
        agy: a.agy.into(),
    };
    crate::watch::run(env, &opts, out, err)
}

pub fn daemon(
    d: &crate::cli::Daemon,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    crate::svc::run(d, global, env, out, err)
}

/// Runs every step in order; returns the exit code.
pub fn execute(
    plan: &Plan,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    execute_once(plan, global, env, out, err, false)
}

/// `restarted`: the R11.2 restart already ran in this process (at most once, R11.3).
fn execute_once(
    plan: &Plan,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
    restarted: bool,
) -> u8 {
    let Some(data) = conn::data_dir(global.data_dir.as_deref(), env) else {
        let _ = writeln!(err, "no data dir: set HOME or pass --data-dir");
        return Local::Unreachable.code();
    };
    // Local checks first: the listener can fail on Windows only, and must not change the exit (R15.1).
    if let Err((code, line)) = check_uploads(plan) {
        let _ = writeln!(err, "{line}");
        return code;
    }
    let texts = match read_texts(plan) {
        Ok(t) => t,
        Err((code, line)) => {
            let _ = writeln!(err, "{line}");
            return code;
        }
    };
    let listener = match conn::listener(&data) {
        Ok(l) => l,
        Err(e) => {
            // Never connect to the `run/pipe` file itself: it would get the token (R1.2).
            conn::unreachable(err, &data, &data.join("run").join("pipe"), &e);
            return Local::Unreachable.code();
        }
    };
    let token = match conn::token(&data) {
        Ok(t) => t,
        Err(e) => {
            conn::unreachable(err, &data, &listener, &e);
            return Local::Unreachable.code();
        }
    };
    let timeout = Duration::from_secs(global.timeout);
    let keyed = plan.keyed();
    // Reads need no key: `base` stays empty and is never printed (only keyed runs name it).
    let mut kb = [0u8; 22];
    let base: &str = match &global.key {
        Some(k) => k,
        None if keyed == 0 => "",
        None => match random_key(&mut kb) {
            Some(k) => k,
            None => {
                let _ = writeln!(err, "no entropy for an idempotency key; pass --key");
                return Local::Local.code();
            }
        },
    };
    let line = Line::new(global.timeout, if keyed > 0 { base } else { "" });
    let wd = Watchdog::arm(timeout, line);
    let conn = match conn::connect(&listener, timeout) {
        Ok(c) => c,
        Err(e) => {
            wd.disarm();
            conn::unreachable(err, &data, &listener, &e);
            return Local::Unreachable.code();
        }
    };
    let mut r = Runner {
        plan,
        env,
        conn,
        token: &token,
        base,
        keyed,
        n: 0,
        sent: false,
        texts,
        created: None,
        staged: Vec::new(),
        at: None,
        item: None,
        fix: None,
        system: None,
        hits: None,
        wd,
        timeout,
        line,
    };
    let end = r.steps();
    r.wd.disarm();
    if let End::Mismatch = end {
        // Nothing was sent past `/healthz`: rerunning the whole plan is safe.
        drop(r);
        // Help may not restart the service: it gets exit 4, as after a restart.
        let restarted = restarted || help_guard::is_help(&data, env);
        return match svc::mismatch(&data, env, err, restarted) {
            Ok(()) => execute_once(plan, global, env, out, err, true),
            Err(code) => code,
        };
    }
    finish(&r, end, global, out, err, &listener, &data)
}

/// How the step loop stopped.
enum End {
    /// Last body read (success or `wire::Error`).
    Body(Head, Vec<u8>, &'static str),
    /// Local failure: code and its one stderr line.
    Local(u8, String),
    /// Transport failed; `sent` = a keyed mutation was written.
    Lost,
    /// `/healthz` answered another protocol (R11.2).
    Mismatch,
}

struct Runner<'a> {
    plan: &'a Plan,
    env: &'a Env,
    conn: Conn,
    token: &'a [u8],
    base: &'a str,
    keyed: usize,
    /// Keyed mutations sent so far.
    n: usize,
    /// A keyed mutation was written (transport loss names the key, R3.3).
    sent: bool,
    texts: Vec<(PathBuf, String)>,
    created: Option<String>,
    staged: Vec<Value>,
    at: Option<String>,
    item: Option<Value>,
    /// The refused entry of a `ModelMissing` answer, for its fix lines.
    fix: Option<start::EntryFix>,
    system: Option<Value>,
    /// `item list --text`: the search response that filters the final board body (R2.7).
    hits: Option<Value>,
    /// Request timeout: covers daemon I/O only, paused around `gh`/`git` spawns (DC6).
    wd: Watchdog,
    /// Request budget left: `--timeout` minus daemon I/O time already spent (DC6).
    timeout: Duration,
    line: Line,
}

/// Watchdog line, formatted only when it fires: `no answer within <S>s[; rerun with --key <K>]`.
#[derive(Clone, Copy)]
struct Line {
    secs: u64,
    key: [u8; 32],
    len: usize,
}

impl Line {
    /// `key` is a `cli::key` (1-32 B) or a 22 B random key; empty = no rerun hint.
    fn new(secs: u64, key: &str) -> Line {
        let mut l = Line {
            secs,
            key: [0; 32],
            len: key.len().min(32),
        };
        l.key[..l.len].copy_from_slice(&key.as_bytes()[..l.len]);
        l
    }
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "no answer within {}s", self.secs)?;
        match std::str::from_utf8(&self.key[..self.len]) {
            Ok(k) if !k.is_empty() => write!(f, "; rerun with --key {k}"),
            _ => Ok(()),
        }
    }
}

/// Request path on the stack; longer than the 1 KiB request head could hold -> error.
struct ReqPath {
    b: [u8; 1024],
    n: usize,
}

impl ReqPath {
    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl std::fmt::Write for ReqPath {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = self.n + s.len();
        self.b
            .get_mut(self.n..end)
            .ok_or(std::fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.n = end;
        Ok(())
    }
}

fn local(code: u8, line: impl Into<String>) -> End {
    End::Local(code, line.into())
}

impl Runner<'_> {
    fn steps(&mut self) -> End {
        let plan = self.plan;
        let h = Headers {
            token: self.token,
            terminal: plan.terminal.as_deref(),
            agent: plan.agent.as_deref(),
            key: None,
        };
        let mut sink = Vec::new();
        match http::healthz(&mut self.conn, &h, &mut sink) {
            Ok(None) => {}
            Ok(Some((head, body))) => return End::Body(head, body, "/healthz"),
            Err(Local::Protocol) => return End::Mismatch,
            Err(e) => return transport(e),
        }
        if plan.shape == Shape::FormHelp && matches!(plan.steps.first(), Some(Step::Read(_))) {
            return self.form_help();
        }
        let last = self.plan.steps.len().saturating_sub(1);
        for (i, step) in self.plan.steps.iter().enumerate() {
            let (head, body, path) = match step {
                Step::Read(route) => match self.read(route) {
                    Ok(x) => x,
                    Err(e) => return e,
                },
                Step::Upload { item, path, image } => match self.upload(*item, path, *image) {
                    Ok(x) => x,
                    Err(e) => return e,
                },
                Step::Mutate { route, body } => match self.mutate(route, body) {
                    Ok(x) => x,
                    Err(e) => return e,
                },
            };
            // RG2: the refusal names the open coords from the item; an unlinked one its next step.
            if head.status >= 300
                && let Some(id) = match (plan.shape, step) {
                    (Shape::Move(id), _)
                        if out::dag_incomplete(&body) || out::done_refused(&body) =>
                    {
                        Some(id)
                    }
                    (shape, Step::Mutate { route, .. }) if out::unlinked(&body, shape) => {
                        match route.id {
                            Some(crate::build::Ref::Id(id)) => Some(id),
                            _ => None,
                        }
                    }
                    _ => None,
                }
            {
                let item = Route {
                    method: forms::ITEM.0,
                    path: forms::ITEM.1,
                    id: Some(crate::build::Ref::Id(id)),
                    query: None,
                    thread: None,
                };
                self.item = self
                    .read(&item)
                    .ok()
                    .filter(|(h, _, _)| h.status == 200)
                    .and_then(|(_, b, _)| serde_json::from_slice(&b).ok());
            }
            if head.status >= 300
                && let Step::Mutate { route, body: sent } = step
                && start::model_missing(&body)
            {
                self.fix = self.entry_fix(route, sent);
            }
            if i == last || head.status >= 300 {
                if let Some(h) = self.hits.as_ref().filter(|_| head.status < 300) {
                    return match out::keep(&body, h) {
                        Some(body) => End::Body(head, body, path),
                        None => bad_response(),
                    };
                }
                return End::Body(head, body, path);
            }
            if let Err(e) = self.feed(step, &body) {
                return e;
            }
        }
        local(Local::Internal.code(), "internal: empty plan")
    }

    /// The refused item entry of a `ModelMissing` mutation, with the agents Orca lists (`GET
    /// /api/agents`). An agent the daemon fills from the item (a hole) is not named here; a model
    /// hole takes the item's model.
    fn entry_fix(&mut self, route: &Route, sent: &BodyT) -> Option<start::EntryFix> {
        let v: Value = serde_json::from_slice(&sent.json).ok()?;
        let id = match &route.id {
            Some(crate::build::Ref::Id(id)) => id.to_string(),
            _ => return None,
        };
        let filled = |at: &str| sent.holes.iter().any(|f| &*f.at == at);
        let (prefix, agent, model, effort, quote, delta) = match v["kind"].as_str()? {
            "set-role-agent" => {
                let e = &v["entry"];
                (
                    format!("pernix item role-agent {id} {}", v["role"].as_str()?),
                    e["agent"].clone(),
                    e["model"].clone(),
                    e["effort"].clone(),
                    v["quote"].clone(),
                    None,
                )
            }
            "edit-agent-model" if filled("/agent") => return None,
            "edit-agent-model" => {
                let no_model = filled("/model") || v["model"].is_null();
                let model = if filled("/model") {
                    self.item.as_ref()?["model"].clone()
                } else {
                    v["model"].clone()
                };
                (
                    String::new(),
                    v["agent"].clone(),
                    model,
                    Value::Null,
                    Value::Null,
                    Some(no_model),
                )
            }
            _ => return None,
        };
        let agents = Route {
            method: forms::AGENTS.0,
            path: forms::AGENTS.1,
            id: None,
            query: None,
            thread: None,
        };
        let (h, b, _) = self.read(&agents).ok()?;
        if h.status != 200 {
            return None;
        }
        Some(start::EntryFix {
            prefix,
            agents: serde_json::from_slice(&b).ok()?,
            agent,
            model,
            effort,
            quote,
            delta,
        })
    }

    /// Records what later steps need from a non-final response.
    fn feed(&mut self, step: &Step, body: &[u8]) -> Result<(), End> {
        let v: Value = serde_json::from_slice(body).map_err(|_| bad_response())?;
        match step {
            Step::Read(r) if r.path == forms::ITEM.1 => {
                self.item = Some(v);
                self.resolve_file()?;
            }
            Step::Read(r) if r.path == forms::SYSTEM.1 => self.system = Some(v),
            Step::Read(r) if r.path == forms::SEARCH.1 => self.hits = Some(v),
            Step::Read(_) => {}
            Step::Upload { .. } => self.staged.push(v),
            Step::Mutate { route, .. } => {
                if route.path == forms::CREATE.1 {
                    self.created = v["item"].as_str().map(str::to_owned);
                }
            }
        }
        Ok(())
    }

    /// `Pick::Name`: newest attachment of that name (max `at`, then list order), DC11.
    fn resolve_file(&mut self) -> Result<(), End> {
        let Some(f) = &self.plan.file else {
            return Ok(());
        };
        let Pick::Name(name) = &f.pick else {
            return Ok(());
        };
        let item = self.item.as_ref().ok_or_else(bad_response)?;
        let newest = item["attachments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a["name"].as_str() == Some(name))
            .max_by_key(|a| a["at"].as_i64().unwrap_or(i64::MIN));
        let Some(a) = newest else {
            let id = item["id"].as_str().unwrap_or("?");
            return Err(local(
                16,
                format!("not-found: no attachment named {name} on {id}"),
            ));
        };
        if f.markdown && a["media"] != "markdown" {
            return Err(local(2, format!("{name} is not a markdown attachment")));
        }
        self.at = a["id"].as_str().map(str::to_owned);
        Ok(())
    }

    /// The attachment the plan names: its id as given, else the one `resolve_file` found.
    fn picked(&self) -> Result<String, End> {
        match self.plan.file.as_ref().map(|f| &f.pick) {
            Some(Pick::Id(at)) => Ok(at.to_string()),
            _ => self.at.clone().ok_or_else(bad_response),
        }
    }

    fn path(&self, route: &Route, item: Option<crate::build::Ref>) -> Result<ReqPath, End> {
        use std::fmt::Write as _;
        let mut p = ReqPath { b: [0; 1024], n: 0 };
        let long = |_| local(1, "internal: request path too long");
        let mut rest = route.path;
        while let Some(i) = rest.find('{') {
            p.write_str(&rest[..i]).map_err(long)?;
            rest = &rest[i..];
            if let Some(r) = rest.strip_prefix("{id}") {
                match item.or(route.id) {
                    Some(crate::build::Ref::Id(id)) => write!(p, "{id}"),
                    Some(crate::build::Ref::Created) => {
                        p.write_str(self.created.as_deref().ok_or_else(bad_response)?)
                    }
                    Some(crate::build::Ref::Message(m)) => write!(p, "{m}"),
                    None => return Err(local(1, "internal: route needs an item id")),
                }
                .map_err(long)?;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("{at}") {
                p.write_str(&self.picked()?).map_err(long)?;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("{th}") {
                let th = route
                    .thread
                    .ok_or_else(|| local(1, "internal: route needs a thread"))?;
                write!(p, "{th}").map_err(long)?;
                rest = r;
            } else {
                return Err(local(1, "internal: unknown route placeholder"));
            }
        }
        p.write_str(rest).map_err(long)?;
        if let Some(q) = &route.query {
            write!(p, "?{q}").map_err(long)?;
        }
        Ok(p)
    }

    fn exchange(
        &mut self,
        method: Method,
        path: &str,
        key: Option<&str>,
        body: Body<'_>,
    ) -> Result<(Head, Vec<u8>), End> {
        let plan = self.plan;
        let h = Headers {
            token: self.token,
            terminal: plan.terminal.as_deref(),
            agent: plan.agent.as_deref(),
            key,
        };
        let head = http::request(&mut self.conn, method, path, &h, body).map_err(transport)?;
        let body = http::read_body(&mut self.conn, &head).map_err(transport)?;
        Ok((head, body))
    }

    fn read(&mut self, route: &Route) -> Result<(Head, Vec<u8>, &'static str), End> {
        let path = self.path(route, None)?;
        let (h, b) = self.exchange(method(route.method), path.as_str(), None, Body::Empty)?;
        Ok((h, b, route.path))
    }

    /// `settings form-help` read: the setting's body with `state` added. A state read that fails
    /// or is unreadable is `unknown`: no line, exit 0.
    fn form_help(&mut self) -> End {
        let (head, body, path) = match self.read(&Route::new(forms::AI_HELP, None)) {
            Ok(x) => x,
            Err(e) => return e,
        };
        if head.status >= 300 {
            return End::Body(head, body, path);
        }
        let Ok(mut v) = serde_json::from_slice::<Value>(&body) else {
            return bad_response();
        };
        let state = match self.read(&Route::new(forms::AI_HELP_STATE, None)) {
            Ok((h, b, _)) if h.status < 300 => serde_json::from_slice::<Value>(&b)
                .ok()
                .and_then(|s| s["state"].as_str().map(str::to_owned)),
            _ => None,
        };
        v["state"] = Value::from(state.unwrap_or_else(|| "unknown".into()));
        match serde_json::to_vec(&v) {
            Ok(b) => End::Body(head, b, path),
            Err(_) => bad_response(),
        }
    }

    fn upload(
        &mut self,
        item: crate::build::Ref,
        path: &Path,
        image: bool,
    ) -> Result<(Head, Vec<u8>, &'static str), End> {
        let (mut f, len, m) = open_upload(path, image).map_err(|(c, l)| local(c, l))?;
        let route = Route {
            method: forms::UPLOADS.0,
            path: forms::UPLOADS.1,
            id: Some(item),
            query: None,
            thread: None,
        };
        let p = self.path(&route, None)?;
        let ct = media::content_type(&m).to_owned();
        let (h, b) = self.exchange(Method::Post, p.as_str(), None, Body::File(&mut f, len, &ct))?;
        Ok((h, b, forms::UPLOADS.1))
    }

    fn mutate(
        &mut self,
        route: &Route,
        body: &BodyT,
    ) -> Result<(Head, Vec<u8>, &'static str), End> {
        let path = self.path(route, None)?;
        let small = std::str::from_utf8(&body.json).is_ok_and(|j| over_body(j).is_none());
        let json = if body.holes.is_empty() && small {
            None
        } else {
            Some(self.fill(body)?)
        };
        let bytes = json.as_deref().unwrap_or(&body.json);
        let key = if route.keyed() {
            self.n += 1;
            let k = step_key(self.base, self.n, self.keyed).map_err(|u| local(2, u.0))?;
            Some(k)
        } else {
            None
        };
        let b = if bytes.is_empty() {
            Body::Empty
        } else {
            Body::Json(bytes)
        };
        if key.is_some() {
            self.sent = true;
        }
        let k = key.as_ref().map(|k| k.as_str().to_owned());
        let (h, b) = self.exchange(method(route.method), path.as_str(), k.as_deref(), b)?;
        Ok((h, b, route.path))
    }

    /// Runs `f` (gh/git spawns, each with its own kill deadline) with the watchdog disarmed,
    /// then re-arms it for the remaining daemon I/O.
    fn unwatched<T>(&mut self, f: impl FnOnce() -> T) -> T {
        self.wd.disarm();
        self.timeout = self.timeout.saturating_sub(self.wd.armed_for());
        let v = f();
        self.wd = Watchdog::arm(self.timeout, self.line);
        v
    }

    /// Body with every hole filled; text fields checked against the P2 body limit (R7.5).
    fn fill(&mut self, body: &BodyT) -> Result<Vec<u8>, End> {
        let mut v: Value = serde_json::from_slice(&body.json).map_err(|_| bad_response())?;
        for f in &body.holes {
            let value = self.hole(f, &v)?;
            match value {
                Fillv::Set(x) => *slot(&mut v, &f.at)? = x,
                Fillv::Merge(fields) => {
                    let o = slot(&mut v, &f.at)?;
                    for k in ["hash", "size", "lines", "media"] {
                        o[k] = fields[k].clone();
                    }
                }
            }
        }
        for p in ["/body", "/post/body", "/description"] {
            if let Some(max) = v.pointer(p).and_then(Value::as_str).and_then(over_body) {
                return Err(local(
                    17,
                    format!("too-large: {} over {max} bytes", &p[1..]),
                ));
            }
        }
        serde_json::to_vec(&v).map_err(|_| bad_response())
    }

    fn hole(&mut self, f: &Fill, body: &Value) -> Result<Fillv, End> {
        let item = || self.item.as_ref().ok_or_else(bad_response);
        Ok(match &f.hole {
            Hole::Staged(n) => Fillv::Merge(
                self.staged
                    .get(usize::from(*n))
                    .ok_or_else(bad_response)?
                    .clone(),
            ),
            Hole::Text(p) => {
                let t = self
                    .texts
                    .iter()
                    .find(|(q, _)| q == p)
                    .ok_or_else(bad_response)?;
                Fillv::Set(Value::String(t.1.clone()))
            }
            Hole::At => Fillv::Set(Value::String(self.picked()?)),
            Hole::DocHash(doc) => {
                let it = item()?;
                let i = *doc as usize;
                let cur = it["docs"][i]["current"].as_str().ok_or_else(|| {
                    local(
                        16,
                        format!("not-found: {} has no current version", out::name(doc)),
                    )
                })?;
                let a = it["attachments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|a| a["id"] == cur)
                    .ok_or_else(bad_response)?;
                Fillv::Set(a["hash"].clone())
            }
            Hole::Run(a) => {
                let runs = item()?["qa"]["runs"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice);
                let at = a.to_string();
                let n = runs
                    .iter()
                    .position(|r| r["attachment"] == at.as_str())
                    .ok_or_else(|| local(16, format!("not-found: no QA run with report {at}")))?;
                Fillv::Set(Value::from(n))
            }
            Hole::Agent => Fillv::Set(item()?["agent"].clone()),
            Hole::Model => Fillv::Set(item()?["model"].clone()),
            Hole::Login => {
                let repo = body["repo"].as_str().unwrap_or_default().to_owned();
                let sys = self.system.as_ref().ok_or_else(bad_response)?;
                let rows = sys["repos"].as_array().map_or(&[][..], Vec::as_slice);
                // The id, else the one row with that name, as the daemon resolves it.
                let named: Vec<&Value> =
                    rows.iter().filter(|r| r["name"] == repo.as_str()).collect();
                let row = match (rows.iter().find(|r| r["repo"] == repo.as_str()), &named[..]) {
                    (Some(r), _) | (None, &[r]) => r,
                    (None, []) => {
                        return Err(local(
                            16,
                            format!("not-found: repo {repo} is not in pernix system"),
                        ));
                    }
                    (None, _) => {
                        let ids: Vec<&str> =
                            named.iter().filter_map(|r| r["repo"].as_str()).collect();
                        return Err(local(
                            15,
                            format!(
                                "bad-request: repo name {repo} matches {}; use one id",
                                ids.join(", ")
                            ),
                        ));
                    }
                };
                // Bound already: send that login, no gh/git (R12.2 step 1); the daemon answers `LoginBound`.
                if let Some(l) = row["login"].as_str() {
                    return Ok(Fillv::Set(Value::String(l.to_owned())));
                }
                let clone = PathBuf::from(row["path"].as_str().unwrap_or_default());
                let env = self.env;
                let l = self.unwatched(|| login::resolve(&mut spawn::Os(env), &clone)).map_err(|_| {
                    local(
                        5,
                        format!("gh: cannot resolve a login; pass pernix repo login {repo} --login <login>"),
                    )
                })?;
                Fillv::Set(Value::String(l.into()))
            }
            Hole::Logins => {
                let env = self.env;
                let accts = self
                    .unwatched(|| login::accounts(&mut spawn::Os(env)))
                    .map_err(|_| {
                        local(
                            5,
                            "gh: cannot list accounts; pass pernix logins set <login>...",
                        )
                    })?;
                Fillv::Set(
                    accts
                        .iter()
                        .map(|a| Value::String(a.login.to_string()))
                        .collect(),
                )
            }
        })
    }

    /// Composite failure: what is done stays; rerun with the same key replays it (R5.2, DC9).
    fn done(&self) -> Option<String> {
        let mut done = Vec::new();
        if let Some(c) = &self.created {
            done.push(format!("created {c}"));
        }
        for s in &self.staged {
            done.push(format!("staged {}", s["hash"].as_str().unwrap_or("?")));
        }
        (!done.is_empty()).then(|| {
            format!(
                "done before the failure: {}; rerun with --key {}",
                done.join(", "),
                self.base
            )
        })
    }
}

enum Fillv {
    Set(Value),
    /// `Staged` fields onto the object at the pointer.
    Merge(Value),
}

fn transport(e: Local) -> End {
    match e {
        Local::Unreachable => End::Lost,
        Local::Local => local(5, "local: file changed while uploading"),
        Local::Protocol => local(4, "protocol mismatch"),
        Local::ExpertRun => local(Local::ExpertRun.code(), crate::http::EXPERT_RUN_REFUSED),
        Local::Usage | Local::Internal | Local::Replaced | Local::Locked => bad_response(),
    }
}

fn slot<'v>(v: &'v mut Value, at: &str) -> Result<&'v mut Value, End> {
    v.pointer_mut(at).ok_or_else(bad_response)
}

fn bad_response() -> End {
    local(1, "internal: unexpected response from pernixd")
}

fn method(m: &str) -> Method {
    match m {
        "POST" => Method::Post,
        "PUT" => Method::Put,
        "DELETE" => Method::Delete,
        _ => Method::Get,
    }
}

/// First bytes of `f` (up to `buf.len()`).
fn read_head(f: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// Every `Step::Upload` file checked (exists, size cap, sniff) before connecting (R8.2).
fn check_uploads(plan: &Plan) -> Result<(), (u8, String)> {
    for s in &plan.steps {
        if let Step::Upload { path, image, .. } = s {
            open_upload(path, *image)?;
        }
    }
    Ok(())
}

/// Opens `path` for upload: length, media type from its first bytes, rewound.
fn open_upload(
    path: &Path,
    image: bool,
) -> Result<(File, u64, pernix_model::MediaType), (u8, String)> {
    let shown = path.display();
    let io = |e: io::Error| (5, format!("{shown}: {e}"));
    let mut f = File::open(path).map_err(io)?;
    let len = f.metadata().map_err(io)?.len();
    let mut head = [0u8; media::HEAD];
    let n = read_head(&mut f, &mut head).map_err(io)?;
    let sniff = if image { media::image } else { media::sniff };
    let m = match sniff(path, &head[..n], len) {
        Ok(m) => m,
        Err(Refused::Svg) => return Err((2, format!("{shown}: SVG is not accepted"))),
        Err(Refused::NotImage) => {
            return Err((2, format!("{shown}: not a PNG, JPEG, GIF or WebP image")));
        }
        Err(Refused::TooLarge { limit }) => {
            return Err((
                17,
                format!("too-large: {shown} is {len} bytes, limit {limit}"),
            ));
        }
    };
    f.seek(io::SeekFrom::Start(0)).map_err(io)?;
    Ok((f, len, m))
}

/// `Some(limit)` when `s` is over the P2 body limit; the number lives only in `check_body`.
fn over_body(s: &str) -> Option<usize> {
    match check_body(s) {
        Ok(_) => None,
        Err(TextError::TooLong { max, .. }) => Some(max),
        Err(_) => Some(0),
    }
}

/// Every `Hole::Text` file (`-` = stdin) read before connecting: UTF-8, P2 body limit.
fn read_texts(plan: &Plan) -> Result<Vec<(PathBuf, String)>, (u8, String)> {
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    for s in &plan.steps {
        let Step::Mutate { body, .. } = s else {
            continue;
        };
        for f in &body.holes {
            let Hole::Text(p) = &f.hole else { continue };
            if out.iter().any(|(q, _)| q == p) {
                continue;
            }
            let shown = p.display();
            let mut bytes = Vec::new();
            let r = if p.as_os_str() == "-" {
                io::stdin().lock().read_to_end(&mut bytes)
            } else {
                File::open(p).and_then(|mut f| f.read_to_end(&mut bytes))
            };
            r.map_err(|e| (5, format!("{shown}: {e}")))?;
            let text =
                String::from_utf8(bytes).map_err(|_| (2, format!("{shown}: not UTF-8 text")))?;
            if let Some(max) = over_body(&text) {
                return Err((17, format!("too-large: {shown} over {max} bytes")));
            }
            out.push((p.clone(), text));
        }
    }
    Ok(out)
}

/// 16 random bytes, base64url without padding: 22 chars (DC10).
fn random_key(s: &mut [u8; 22]) -> Option<&str> {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).ok()?;
    let mut bits = 0u32;
    let mut n = 0;
    let mut i = 0;
    for x in b {
        bits = (bits << 8) | u32::from(x);
        n += 8;
        while n >= 6 {
            n -= 6;
            s[i] = A[((bits >> n) & 63) as usize];
            i += 1;
        }
    }
    if n > 0 {
        s[i] = A[((bits << (6 - n)) & 63) as usize];
    }
    std::str::from_utf8(s).ok()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn finish(
    r: &Runner<'_>,
    end: End,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
    listener: &Path,
    data: &Path,
) -> u8 {
    // A local failure is one stderr line: what is done is folded into it (R14.4, R5.2).
    let done = r.done();
    let (head, body, path) = match end {
        End::Body(h, b, p) => (h, b, p),
        End::Local(code, line) => {
            let _ = match &done {
                Some(d) => writeln!(err, "{line}; {d}"),
                None => writeln!(err, "{line}"),
            };
            return code;
        }
        End::Lost => {
            let _ = match (&done, r.sent) {
                (Some(d), _) => writeln!(err, "connection to pernixd lost; {d}"),
                (None, true) => writeln!(
                    err,
                    "connection to pernixd lost; rerun with --key {}",
                    r.base
                ),
                (None, false) => {
                    conn::unreachable(err, data, listener, &io::Error::other("lost"));
                    Ok(())
                }
            };
            return Local::Unreachable.code();
        }
        // Handled in `execute_once` before `finish`.
        End::Mismatch => return Local::Protocol.code(),
    };
    let code = answer(r, head, &body, path, global, out, err);
    if code != 0
        && let Some(d) = done
    {
        let _ = writeln!(err, "{d}");
    }
    code
}

/// Prints the last response; returns the exit code.
fn answer(
    r: &Runner<'_>,
    head: Head,
    body: &[u8],
    path: &str,
    global: &Global,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    if head.status >= 400 {
        if !head.json {
            let _ = writeln!(err, "internal: HTTP {} from pernixd", head.status);
            return Local::Internal.code();
        }
        if global.json {
            let code = out::error(&mut io::sink(), body);
            let _ = out::json(out, body);
            return code.unwrap_or_else(|l| l.code());
        }
        if let Shape::Move(id) = r.plan.shape
            && let Some(item) = &r.item
            && let Ok(Some(code)) = out::t7_refusal(err, id, item, body)
        {
            return code;
        }
        return match out::refusal(err, body, r.plan.shape) {
            Ok(c) => {
                if let Some(item) = &r.item
                    && out::unlinked(body, r.plan.shape)
                {
                    out::link_step(err, item);
                }
                if let Some(item) = &r.item
                    && matches!(r.plan.shape, Shape::Move(_))
                    && out::done_refused(body)
                {
                    out::done_step(err, body, item);
                }
                if let Some(f) = &r.fix
                    && !global.json
                {
                    start::entry_fix(f, err);
                }
                c
            }
            Err(l) => {
                let _ = writeln!(err, "internal: undecodable error body from pernixd");
                l.code()
            }
        };
    }
    if !(200..300).contains(&head.status) {
        let _ = writeln!(err, "internal: HTTP {} from pernixd", head.status);
        return Local::Internal.code();
    }
    let p = r.plan;
    if path == forms::ATTACHMENT.1 {
        return match &p.output {
            Some(o) => match std::fs::write(o, body) {
                Ok(()) => 0,
                Err(e) => {
                    let _ = writeln!(err, "{}: {e}", o.display());
                    Local::Local.code()
                }
            },
            None => match out.write_all(body) {
                Ok(()) => 0,
                Err(_) => Local::Local.code(),
            },
        };
    }
    let printed = if global.json {
        out::w(out::json(out, body))
    } else {
        let o = out::Opts {
            html: p.html,
            created: r.created.is_some() || path == forms::CREATE.1,
            now: now_ms(),
        };
        out::human(out, p.shape, body, o)
    };
    if let Err(l) = printed {
        let _ = writeln!(err, "internal: cannot print the response");
        return l.code();
    }
    if p.browser
        && p.shape == Shape::Other
        && let Ok(v) = serde_json::from_slice::<Value>(body)
        && let Some(url) = v["url"].as_str()
    {
        let _ = out.flush();
        let _ = spawn::open_url(url, r.env); // a failed opener does not fail `open` (R13.1)
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_keys_are_valid_and_fresh() {
        let (mut x, mut y) = ([0u8; 22], [0u8; 22]);
        let a = random_key(&mut x).unwrap().to_owned();
        let b = random_key(&mut y).unwrap().to_owned();
        assert_eq!(a.len(), 22);
        assert_ne!(a, b);
        assert!(crate::cli::key(&a).is_ok());
        assert_eq!(step_key(&a, 2, 3).unwrap().as_str(), format!("{a}-2"));
    }
}
