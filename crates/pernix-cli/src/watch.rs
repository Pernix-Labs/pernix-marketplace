//! `pernix watch` client loop (design "CLI loop", DW9, DW10, R6, R8, R10): one thread, blocking
//! reads, no timer while idle. Task 5 wires [`run`] to the clap `watch` subcommand.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pernix_model::text::{parse_idem_key, parse_project_key, parse_repo_key};
use pernix_model::wire::{
    EventIdent, Health, MessageEvent, NewsEvent, PauseEvent, WatchAck, WatchHello, WatchState,
};
use pernix_model::{ItemId, ThreadId};
use serde_json::Value;

use crate::conn::{self, Conn, PROTOCOL};
use crate::exit::Local;
use crate::http::{self, Body, Chunked, Headers, Method};
use crate::line;
use crate::out::name;
use crate::sig;
use crate::spawn::{self, Prog};
use crate::{Env, build};

/// `pernix watch --help` body after the synopsis (design "CLI usage", "Line format", gate C4).
pub const HELP: &str = "\
pernix watch [--item <id>]... [--thread <id>:<thread>]...
             [--board [--project <key>] [--repo <key>] | --no-board]
             [--drain] [--json] [--agy]

Flags (checked before connecting; an error exits 2):
  --item <id>               it_ + 10 hex; repeat; --item + --thread <= 64
  --thread <id>:<thread>    item id, ':', thread id; repeat; shares the 64 cap
  --board                   watch the board (whole board without --project/--repo)
  --project <key>           with --board only
  --repo <key>              with --board only
  --no-board                clear the stored board query
  (no board flag)           stored board query kept
  --drain                   print what you missed, acknowledge it, print
                            `pernix: caught up`, exit. Run it when an Orca message
                            from `pernix` says `run pernix watch --drain`.
  --json                    one WatchLine JSON document per line
  --agy                     also send each line to agy agentapi send-message
                            $ANTIGRAVITY_CONVERSATION_ID ([A-Za-z0-9_-]{1,128});
                            not with --drain

Lines:
  <item> <kind> <key>/<group> by=<actor> [th=<thread> ]<summary>[ | read: <command>]
  <message> message|message-answer <message>/<group> by=human <summary> | read: pernix message show <message>
  <item> wait <role> <kind> <terminal>: the person answers in the terminal
  <item> start-blocked <role> <reason> <terminal>
  pernix: <state text>
  pernix: caught up         (--drain: everything missed is printed and acknowledged)

  <key>/<group> is the event identity: a line repeated after a kill between write and ack
  carries the same <item> <key>/<group>; drop repeats on it. <actor> is human, system or the
  agent handle (foreman: handle + *). th= on thread-open, thread-post, thread-state.
  wait and start-blocked lines carry no <key>/<group> and no by=.
  changes-requested ends with ' | read: pernix item notes <item> <file>'.
  Summaries: CR, LF, TAB -> space, at most 200 chars.

Doorbell: while an agent has no watch running, new events bring one Orca message from
pernix:
  subject: pernix: <n> new watch events; run pernix watch --drain
  body:    Pernix has <n> new watch events for you. Run: pernix watch --drain

Exit: 0 caught up (--drain), 1 internal or stdout closed, 2 usage, 3 daemon unavailable
(--drain), 4 protocol mismatch, 6 replaced by another watch, 12 auth, 13 not verified,
15 bad request, 128 + signal (SIGTERM 143, SIGINT 130, SIGHUP 129).
";

/// Identity item of foreman-message events (foreman-messages C3): never an issued item id.
const NO_ITEM: ItemId = ItemId::from_raw([0; 5]);
/// Burst coalescing window (R6.5).
const BURST: Duration = Duration::from_millis(50);
/// No byte for this long (keepalive every 60 s) = outage.
const IDLE: Duration = Duration::from_secs(180);
/// Pending acks on a stop signal (R10.3).
const STOP_ACKS: Duration = Duration::from_secs(2);
/// Dedupe ring (DW10).
const RING: usize = 4096;
const BACKOFF_MIN: u64 = 2;
const BACKOFF_MAX: u64 = 60;
/// `--item` + `--thread` per arm.
const SUBS_MAX: usize = 64;
/// Lines written per burst before its ack (R5.7: bounds the repeats after a kill).
pub const BURST_LINES: usize = 256;
/// Largest ack request body: the daemon's JSON cap (`pernix-api` `JSON_MAX`).
const ACK_MAX: usize = 1 << 20;
const ACK_PATH: &str = "/api/watch/acks";

/// Parsed flags as clap hands them over: valued flags as given, switches as counts.
#[derive(Clone, Debug, Default)]
pub struct WatchOpts {
    pub data_dir: Option<PathBuf>,
    /// `--timeout` seconds: connect, `/healthz` and each ack request, never the stream.
    pub timeout: u64,
    pub items: Vec<String>,
    pub threads: Vec<String>,
    pub board: usize,
    pub project: Vec<String>,
    pub repo: Vec<String>,
    pub no_board: usize,
    pub drain: usize,
    pub json: usize,
    pub agy: usize,
}

/// Checked options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Valid {
    /// `/api/events[?query]`.
    pub path: String,
    pub json: bool,
    pub drain: bool,
    /// `ANTIGRAVITY_CONVERSATION_ID` when `--agy`.
    pub agy: Option<String>,
    pub terminal: Option<Box<str>>,
    pub agent: Option<Box<str>>,
}

fn once(n: usize, flag: &str) -> Result<bool, String> {
    if n > 1 {
        return Err(format!("{flag}: given twice"));
    }
    Ok(n == 1)
}

fn one<'a>(v: &'a [String], flag: &str) -> Result<Option<&'a str>, String> {
    if v.len() > 1 {
        return Err(format!("{flag}: given twice"));
    }
    Ok(v.first().map(String::as_str))
}

fn conversation_id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

impl WatchOpts {
    /// Every usage rule of design "CLI usage" (exit 2), before connecting (R10.5). Pure.
    pub fn validate(&self, env: &Env) -> Result<Valid, String> {
        let mut q = String::new();
        let mut param = |k: &str, v: &str| {
            q.push(if q.is_empty() { '?' } else { '&' });
            q.push_str(k);
            q.push('=');
            q.push_str(v);
        };
        if self.items.len() + self.threads.len() > SUBS_MAX {
            return Err(format!("--item/--thread: over {SUBS_MAX}"));
        }
        for i in &self.items {
            ItemId::parse(i).map_err(|_| format!("--item: bad item id {i:?}"))?;
            param("item", i);
        }
        for t in &self.threads {
            let (i, th) = t
                .split_once(':')
                .ok_or_else(|| format!("--thread: missing ':' in {t:?}"))?;
            ItemId::parse(i).map_err(|_| format!("--thread: bad item id {i:?}"))?;
            ThreadId::parse(th).map_err(|_| format!("--thread: bad thread id {th:?}"))?;
            param("thread", t);
        }
        let board = once(self.board, "--board")?;
        let no_board = once(self.no_board, "--no-board")?;
        let project = one(&self.project, "--project")?;
        let repo = one(&self.repo, "--repo")?;
        if board && no_board {
            return Err("--no-board: not with --board".into());
        }
        if no_board && (project.is_some() || repo.is_some()) {
            return Err("--no-board: not with --project or --repo".into());
        }
        if !board && project.is_some() {
            return Err("--project: needs --board".into());
        }
        if !board && repo.is_some() {
            return Err("--repo: needs --board".into());
        }
        if board {
            param("board", "set");
        }
        if no_board {
            param("board", "clear");
        }
        if let Some(p) = project {
            parse_project_key(p).map_err(|_| format!("--project: bad project key {p:?}"))?;
            param("project", p);
        }
        if let Some(r) = repo {
            parse_repo_key(r).map_err(|_| format!("--repo: bad repo key {r:?}"))?;
            param("repo", r);
        }
        let drain = once(self.drain, "--drain")?;
        if drain && self.agy > 0 {
            return Err("--drain: --agy is for streams outside Orca".into());
        }
        if drain {
            param("drain", "1");
        }
        let json = once(self.json, "--json")?;
        let agy = if once(self.agy, "--agy")? {
            let cid = env
                .antigravity_conversation_id
                .as_deref()
                .and_then(OsStr::to_str)
                .filter(|c| conversation_id(c))
                .ok_or("--agy: ANTIGRAVITY_CONVERSATION_ID unset or not [A-Za-z0-9_-]{1,128}")?;
            Some(cid.to_owned())
        } else {
            None
        };
        Ok(Valid {
            path: format!("/api/events{q}"),
            json,
            drain,
            agy,
            terminal: build::claim(env),
            agent: build::agent(env),
        })
    }
}

/// Runs the watch until a stop condition; returns the exit code (design "Exit codes").
pub fn run(env: &Env, opts: &WatchOpts, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let v = match opts.validate(env) {
        Ok(v) => v,
        Err(line) => {
            let _ = writeln!(err, "{line}");
            return Local::Usage.code();
        }
    };
    let Some(data) = conn::data_dir(opts.data_dir.as_deref(), env) else {
        let _ = writeln!(err, "no data dir: set HOME or pass --data-dir");
        return Local::Unreachable.code();
    };
    if let Err(e) = sig::install() {
        let _ = writeln!(err, "internal: signal handlers: {e}");
        return Local::Internal.code();
    }
    let mut w = Watch {
        v,
        env,
        data,
        timeout: Duration::from_secs(opts.timeout.max(1)),
        out,
        err,
        listener: PathBuf::new(),
        token: [0; 64],
        sid: None,
        ring: VecDeque::with_capacity(RING),
        pending_ev: Vec::with_capacity(256),
        lines: Vec::with_capacity(4096),
        ends: Vec::with_capacity(64),
        burst_ev: Vec::with_capacity(256),
        marks: Vec::with_capacity(64),
        ack_conn: None,
        ack_buf: Vec::with_capacity(4096),
        fbuf: vec![0; 8192],
        start: 0,
        end: 0,
        outage: false,
        caught: false,
    };
    w.main()
}

/// How a connection attempt or stream ended.
enum Flow {
    Exit(u8),
    /// Outage: reason for the `daemon unavailable` line.
    Down(String),
}

struct Watch<'a> {
    v: Valid,
    env: &'a Env,
    data: PathBuf,
    timeout: Duration,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
    listener: PathBuf,
    token: [u8; 64],
    /// Stream id of the last `hello`; acks carry it (a replaced stream's id still counts).
    sid: Option<u64>,
    ring: VecDeque<EventIdent>,
    /// Written, not yet acked (204).
    pending_ev: Vec<EventIdent>,
    /// Burst lines and each line's end offset (`--agy` sends one per line).
    lines: Vec<u8>,
    ends: Vec<usize>,
    burst_ev: Vec<EventIdent>,
    /// Per burst line: `burst_ev` length before its frame, so a stop mid `--agy` acks only the
    /// identities of lines whose send finished (R5.3).
    marks: Vec<usize>,
    ack_conn: Option<Conn>,
    ack_buf: Vec<u8>,
    /// Stream bytes; `fbuf[start..end]` not yet parsed. Grows to the largest frame.
    fbuf: Vec<u8>,
    start: usize,
    end: usize,
    outage: bool,
    /// A drain's `caught-up` frame arrived (design "Drain loop" 5).
    caught: bool,
}

/// The human line of an `ev` frame. A wait and a start-blocked op have their own lines
/// (wait-permission D15, D17).
fn ev_line(out: &mut Vec<u8>, e: &line::Event<'_>) {
    match (&e.wait, &e.blocked) {
        (Some(w), _) => line::wait(out, e.ident.item, &w.role, &w.kind, &name(&w.terminal)),
        (None, Some(b)) => {
            line::start_blocked(out, e.ident.item, &b.role, &b.reason, &name(&b.terminal));
        }
        (None, None) => line::event(out, e),
    }
}

fn reason(e: &io::Error) -> String {
    e.kind().to_string()
}

fn timed_out(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

/// Sleeps `d`, waking early on a stop signal (backoff and `--agy` retries only).
fn nap(d: Duration) {
    let until = Instant::now() + d;
    while sig::caught().is_none() {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(Duration::from_millis(100)));
    }
}

impl Watch<'_> {
    fn main(&mut self) -> u8 {
        let mut backoff = BACKOFF_MIN;
        loop {
            if let Some(s) = sig::caught() {
                return self.stop(s);
            }
            match self.session(&mut backoff) {
                Flow::Exit(code) => return code,
                Flow::Down(why) => {
                    // A signal mid-connect reads as an outage; report the stop alone.
                    if let Some(s) = sig::caught() {
                        return self.stop(s);
                    }
                    // A drain never reconnects (doorbell R5.5).
                    if self.v.drain {
                        if !self.say(&WatchState::DaemonUnavailable { reason: why.into() }) {
                            return Local::Internal.code();
                        }
                        return Local::Unreachable.code();
                    }
                    if !self.outage {
                        self.outage = true;
                        if !self.say(&WatchState::DaemonUnavailable { reason: why.into() }) {
                            return Local::Internal.code();
                        }
                    }
                    nap(Duration::from_secs(backoff));
                    backoff = (backoff * 2).min(BACKOFF_MAX);
                }
            }
        }
    }

    /// One state line written and flushed on its own; false = stdout closed.
    fn say(&mut self, s: &WatchState<'_>) -> bool {
        self.lines.clear();
        self.ends.clear();
        self.marks.clear();
        self.state_line(s);
        self.write_lines()
    }

    fn state_line(&mut self, s: &WatchState<'_>) {
        if self.v.json {
            line::state_json(&mut self.lines, s);
        } else {
            line::state(&mut self.lines, s);
        }
        self.ends.push(self.lines.len());
    }

    fn write_lines(&mut self) -> bool {
        let ok = self
            .out
            .write_all(&self.lines)
            .and_then(|()| self.out.flush());
        if ok.is_err() {
            let _ = writeln!(self.err, "pernix watch: stdout closed");
        }
        ok.is_ok()
    }

    fn headers(&self) -> Headers<'_> {
        Headers {
            token: &self.token,
            terminal: self.v.terminal.as_deref(),
            agent: self.v.agent.as_deref(),
            key: None,
        }
    }

    /// Connect, `/healthz`, pending acks, arm, stream (steps 2-5).
    fn session(&mut self, backoff: &mut u64) -> Flow {
        self.ack_conn = None; // a new daemon may be listening
        match conn::listener(&self.data) {
            Ok(l) => self.listener = l,
            Err(e) => return Flow::Down(reason(&e)),
        }
        match conn::token(&self.data) {
            Ok(t) => self.token = t,
            Err(e) => return Flow::Down(reason(&e)),
        }
        let mut c = match conn::connect(&self.listener, self.timeout) {
            Ok(c) => c,
            Err(e) => return Flow::Down(reason(&e)),
        };
        if let Err(e) = c.set_read_timeout(Some(self.timeout)) {
            return Flow::Down(reason(&e));
        }
        if let Some(f) = self.healthz(&mut c) {
            return f;
        }
        if !self.pending_ev.is_empty() {
            self.ack(self.timeout);
        }
        let head = match http::request(
            &mut c,
            Method::Get,
            &self.v.path,
            &self.headers(),
            Body::Empty,
        ) {
            Ok(h) => h,
            Err(Local::Unreachable) => return Flow::Down("stream closed".into()),
            Err(_) => return self.internal("unexpected response from pernixd"),
        };
        if head.status != 200 {
            return self.refused(&mut c, &head);
        }
        if head.len.is_some() {
            return self.internal("watch stream is not chunked");
        }
        if self.outage {
            self.outage = false;
            if !self.say(&WatchState::DaemonOk) {
                return Flow::Exit(Local::Internal.code());
            }
        }
        *backoff = BACKOFF_MIN;
        if let Err(e) = c.set_read_timeout(Some(IDLE)) {
            return Flow::Down(reason(&e));
        }
        self.stream(Chunked::new(c))
    }

    fn internal(&mut self, why: &str) -> Flow {
        let _ = writeln!(self.err, "internal: {why}");
        Flow::Exit(Local::Internal.code())
    }

    /// `None` = healthy. Mismatch -> state line, exit 4 (R10.2).
    fn healthz(&mut self, c: &mut Conn) -> Option<Flow> {
        let head = match http::request(c, Method::Get, "/healthz", &self.headers(), Body::Empty) {
            Ok(h) => h,
            Err(Local::Unreachable) => return Some(Flow::Down("no answer".into())),
            Err(_) => return Some(self.internal("unexpected /healthz answer")),
        };
        let body = match http::read_body(c, &head) {
            Ok(b) => b,
            Err(_) => return Some(Flow::Down("no answer".into())),
        };
        if head.status != 200 {
            // `unavailable` while the daemon drains: an outage, not an exit.
            return Some(Flow::Down(format!("healthz {}", head.status)));
        }
        let Ok(h) = serde_json::from_slice::<Health<'_>>(&body) else {
            return Some(self.internal("unexpected /healthz body"));
        };
        if h.app != "pernix" || h.protocol != PROTOCOL {
            let daemon = h.protocol;
            if !self.say(&WatchState::ProtocolMismatch {
                daemon,
                cli: PROTOCOL,
            }) {
                return Some(Flow::Exit(Local::Internal.code()));
            }
            return Some(Flow::Exit(Local::Protocol.code()));
        }
        None
    }

    /// Non-200 arm answer: P6 error table; `not-verified` also prints the state line.
    fn refused(&mut self, c: &mut Conn, head: &http::Head) -> Flow {
        let body = match (head.json, http::read_body(c, head)) {
            (true, Ok(b)) => b,
            (_, Err(Local::Unreachable)) => return Flow::Down("stream closed".into()),
            _ => return self.internal("unexpected response from pernixd"),
        };
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        match v["kind"].as_str() {
            Some("unavailable") => return Flow::Down("unavailable".into()),
            Some("not-verified") => {
                let why = v["message"].as_str().unwrap_or("not-verified");
                if !self.say(&WatchState::NotVerified { reason: why.into() }) {
                    return Flow::Exit(Local::Internal.code());
                }
            }
            _ => {}
        }
        match crate::out::error(self.err, &body) {
            Ok(code) => Flow::Exit(code),
            Err(_) => self.internal("unexpected response from pernixd"),
        }
    }

    /// Frame loop (step 4): read, coalesce a burst until 50 ms pass without a byte, write, ack.
    fn stream(&mut self, mut body: Chunked<Conn>) -> Flow {
        self.start = 0;
        self.end = 0;
        self.lines.clear();
        self.ends.clear();
        self.marks.clear();
        let mut burst = false;
        loop {
            while let Some((ev, data)) = self.next_frame() {
                let stop = self.frame(ev, data);
                if self.caught {
                    return self.caught_up();
                }
                if let Some(code) = stop {
                    return match self.flush() {
                        Ok(()) => Flow::Exit(code),
                        Err(f) => f,
                    };
                }
                if self.ends.len() >= BURST_LINES
                    && let Err(f) = self.flush()
                {
                    return f;
                }
            }
            let busy = !self.ends.is_empty() || !self.burst_ev.is_empty();
            // Windows pipes have no read timeout (conn.rs): each read is one burst.
            if busy && cfg!(windows) {
                if let Err(f) = self.flush() {
                    return f;
                }
            } else if busy && !burst {
                burst = true;
                if let Err(e) = body.get_mut().set_read_timeout(Some(BURST)) {
                    return Flow::Down(reason(&e));
                }
            }
            if self.end == self.fbuf.len() {
                self.make_room();
            }
            let got = body.read(&mut self.fbuf[self.end..]);
            match got {
                Ok(0) => return self.flush_then(Flow::Down("stream closed".into())),
                Ok(n) => self.end += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if timed_out(&e) && burst => {
                    burst = false;
                    if let Err(f) = self.flush() {
                        return f;
                    }
                    if let Err(e) = body.get_mut().set_read_timeout(Some(IDLE)) {
                        return Flow::Down(reason(&e));
                    }
                }
                Err(_) => return self.flush_then(Flow::Down("stream closed".into())),
            }
            if let Some(s) = sig::caught() {
                if let Err(f) = self.flush() {
                    return f;
                }
                return Flow::Exit(self.stop(s));
            }
        }
    }

    fn flush_then(&mut self, f: Flow) -> Flow {
        match self.flush() {
            Ok(()) => f,
            Err(e) => e,
        }
    }

    /// Compacts or grows `fbuf` so a read has room.
    fn make_room(&mut self) {
        if self.start > 0 {
            self.fbuf.copy_within(self.start..self.end, 0);
            self.end -= self.start;
            self.start = 0;
        } else {
            let n = self.fbuf.len() * 2;
            self.fbuf.resize(n, 0);
        }
    }

    /// Next complete frame as (`event` name range, `data` range) in `fbuf`; consumes it.
    fn next_frame(&mut self) -> Option<((usize, usize), (usize, usize))> {
        loop {
            let buf = &self.fbuf[self.start..self.end];
            let i = buf.windows(2).position(|w| w == b"\n\n")?;
            let base = self.start;
            self.start += i + 2;
            let (mut ev, mut data) = (None, None);
            let mut at = base;
            // `id:` lines and comments (keepalive) are skipped.
            for l in self.fbuf[base..base + i].split(|&b| b == b'\n') {
                let e = at + l.len();
                at = e + 1;
                if let Some(v) = l.strip_prefix(b"event: ") {
                    ev = Some((e - v.len(), e));
                } else if let Some(v) = l.strip_prefix(b"data: ") {
                    data = Some((e - v.len(), e));
                }
            }
            if let (Some(ev), Some(data)) = (ev, data) {
                return Some((ev, data));
            }
        }
    }

    fn seen(&self, id: &EventIdent) -> bool {
        self.ring.contains(id)
    }

    fn remember(&mut self, s: EventIdent) {
        if self.ring.len() == RING {
            self.ring.pop_front();
        }
        self.ring.push_back(s);
    }

    /// One frame into the burst; `Some(code)` = exit after the burst is written.
    fn frame(&mut self, ev: (usize, usize), data: (usize, usize)) -> Option<u8> {
        let fbuf = std::mem::take(&mut self.fbuf);
        let (n, mark) = (self.ends.len(), self.burst_ev.len());
        let r = self.frame_in(&fbuf[ev.0..ev.1], &fbuf[data.0..data.1]);
        if self.ends.len() > n {
            self.marks.push(mark);
        }
        self.fbuf = fbuf;
        r
    }

    fn frame_in(&mut self, ev: &[u8], data: &[u8]) -> Option<u8> {
        match ev {
            b"hello" => match serde_json::from_slice::<WatchHello>(data) {
                Ok(h) => self.sid = Some(h.watch),
                Err(_) => self.bad_frame("hello"),
            },
            b"ev" => {
                let Some(e) = line::decode_event(data) else {
                    self.bad_frame("ev");
                    return None;
                };
                let id = e.ident;
                self.burst_ev.push(id);
                if self.seen(&id) {
                    return None; // replayed after lost acks (R5.6): acked again, not printed
                }
                self.remember(id);
                if self.v.json {
                    line::splice(&mut self.lines, "event", data);
                } else {
                    ev_line(&mut self.lines, &e);
                }
                self.ends.push(self.lines.len());
            }
            b"state" => {
                let Ok(s) = serde_json::from_slice::<WatchState<'_>>(data) else {
                    self.bad_frame("state");
                    return None;
                };
                // Printed by `caught_up` once the daemon took the final ack.
                if s == WatchState::CaughtUp {
                    self.caught = true;
                    return None;
                }
                if self.v.json {
                    line::splice(&mut self.lines, "state", data);
                } else {
                    line::state(&mut self.lines, &s);
                }
                self.ends.push(self.lines.len());
                if s == WatchState::Replaced {
                    return Some(Local::Replaced.code());
                }
            }
            b"msg" => {
                let Ok(m) = serde_json::from_slice::<MessageEvent>(data) else {
                    self.bad_frame("msg");
                    return None;
                };
                let Ok(key) = parse_idem_key(&m.id.to_string()) else {
                    self.bad_frame("msg");
                    return None;
                };
                let id = EventIdent {
                    item: NO_ITEM,
                    key,
                    group: u16::try_from(m.n).unwrap_or(u16::MAX),
                };
                self.burst_ev.push(id);
                if self.seen(&id) {
                    return None;
                }
                self.remember(id);
                if self.v.json {
                    line::splice(&mut self.lines, "message", data);
                } else {
                    line::message(&mut self.lines, &m);
                }
                self.ends.push(self.lines.len());
            }
            b"pause" => {
                let ok = serde_json::from_slice::<PauseEvent>(data)
                    .ok()
                    .and_then(|p| Some((parse_idem_key(&format!("pz{}", p.n)).ok()?, p)));
                let Some((key, p)) = ok else {
                    self.bad_frame("pause");
                    return None;
                };
                let id = EventIdent {
                    item: NO_ITEM,
                    key,
                    group: 0,
                };
                self.burst_ev.push(id);
                if self.seen(&id) {
                    return None;
                }
                self.remember(id);
                if self.v.json {
                    line::splice(&mut self.lines, "pause", data);
                } else {
                    line::pause(&mut self.lines, &p);
                }
                self.ends.push(self.lines.len());
            }
            b"news" => {
                let ok = serde_json::from_slice::<NewsEvent>(data)
                    .ok()
                    .and_then(|p| Some((parse_idem_key(&format!("up{}", p.n)).ok()?, p)));
                let Some((key, p)) = ok else {
                    self.bad_frame("news");
                    return None;
                };
                let id = EventIdent {
                    item: NO_ITEM,
                    key,
                    group: 0,
                };
                self.burst_ev.push(id);
                if self.seen(&id) {
                    return None;
                }
                self.remember(id);
                if self.v.json {
                    line::splice(&mut self.lines, "news", data);
                } else {
                    line::news(&mut self.lines, &p);
                }
                self.ends.push(self.lines.len());
            }
            _ => {}
        }
        None
    }

    fn bad_frame(&mut self, ev: &str) {
        let _ = writeln!(self.err, "pernix watch: skipped a bad {ev} frame");
    }

    /// Writes the burst in one write, sends `--agy`, then acks it. `Err` = stdout closed:
    /// exit 1 without acking (R10.4).
    fn flush(&mut self) -> Result<(), Flow> {
        if self.ends.is_empty() && self.burst_ev.is_empty() {
            return Ok(());
        }
        if !self.ends.is_empty() && !self.write_lines() {
            return Err(Flow::Exit(Local::Internal.code()));
        }
        if self.v.agy.is_some() {
            let lines = std::mem::take(&mut self.lines);
            let mut from = 0;
            for i in 0..self.ends.len() {
                let to = self.ends[i];
                // A stop leaves this line and the rest unacked: written, never sent, they
                // replay on the next watch (R5.3, R10.3).
                if sig::caught().is_some() || !self.agy(&lines[from..to - 1]) {
                    self.burst_ev.truncate(self.marks[i]);
                    break;
                }
                from = to;
            }
            self.lines = lines;
        }
        self.lines.clear();
        self.ends.clear();
        self.marks.clear();
        self.pending_ev.append(&mut self.burst_ev);
        self.ack(self.timeout);
        Ok(())
    }

    /// Drain end (design "Drain loop" 5): the burst written and acked, then one ack with
    /// `caughtUp`; its 204 prints `pernix: caught up`, exit 0. Any other answer: exit 3, the
    /// lines repeat on the next drain (Q2).
    fn caught_up(&mut self) -> Flow {
        if let Err(f) = self.flush() {
            return f;
        }
        let Some(sid) = self.sid else {
            return self.internal("caught-up before hello");
        };
        // Pending identities go in `ack`'s batches under `ACK_MAX` (R1-F6); what it could not
        // ack keeps the drain from catching up.
        self.ack(self.timeout);
        if !self.pending_ev.is_empty() {
            return Flow::Down("ack failed".into());
        }
        self.ack_buf.clear();
        let a = WatchAck {
            watch: sid,
            events: [].as_slice().into(),
            caught_up: true,
        };
        if serde_json::to_writer(&mut self.ack_buf, &a).is_err() {
            return self.internal("ack encode");
        }
        match self.post_ack(self.timeout) {
            Some(204) => {
                self.pending_ev.clear();
                if !self.say(&WatchState::CaughtUp) {
                    return Flow::Exit(Local::Internal.code());
                }
                Flow::Exit(0)
            }
            Some(status) => Flow::Down(format!("ack {status}")),
            None => Flow::Down("no answer".into()),
        }
    }

    /// `agy agentapi send-message <cid> <line>`; failure -> stderr, retry after 1 s and 2 s,
    /// then give up (R8.3). False = a stop signal cut it short before a send finished.
    fn agy(&mut self, line: &[u8]) -> bool {
        let Some(cid) = self.v.agy.as_deref() else {
            return true;
        };
        let line = String::from_utf8_lossy(line);
        let args: [&OsStr; 4] = [
            OsStr::new("agentapi"),
            OsStr::new("send-message"),
            OsStr::new(cid),
            OsStr::new(&*line),
        ];
        for wait in [0, 1, 2] {
            if wait > 0 {
                nap(Duration::from_secs(wait));
            }
            if sig::caught().is_some() {
                return false;
            }
            let why = match spawn::run(Prog::Agy, &args, &[], Prog::Agy.timeout(), self.env) {
                Ok(o) if o.status.success() => return true,
                Ok(o) => format!("exit {}", o.status.code().unwrap_or(-1)),
                Err(e) => e.to_string(),
            };
            let _ = writeln!(self.err, "pernix watch: agy send-message failed: {why}");
        }
        true // given up after the retries: acked (R8.3)
    }

    /// `POST /api/watch/acks` with every pending identity on the keep-alive ack connection, in
    /// batches under [`ACK_MAX`]. 204 clears a batch; an unknown stream (daemon restarted) drops
    /// all, as they replay and the ring suppresses the repeat; 400 or 413 drops the batch with
    /// one stderr line (it replays too); any other answer keeps the rest for the next try.
    fn ack(&mut self, deadline: Duration) {
        let Some(sid) = self.sid else {
            return;
        };
        while !self.pending_ev.is_empty() {
            let mut ne = self.pending_ev.len();
            loop {
                self.ack_buf.clear();
                let a = WatchAck {
                    watch: sid,
                    events: self.pending_ev[..ne].into(),
                    caught_up: false,
                };
                if serde_json::to_writer(&mut self.ack_buf, &a).is_err() {
                    return;
                }
                if self.ack_buf.len() <= ACK_MAX || ne <= 1 {
                    break;
                }
                ne /= 2;
            }
            let Some(status) = self.post_ack(deadline) else {
                return;
            };
            match status {
                204 => {}
                404 => {
                    self.pending_ev.clear();
                    return;
                }
                400 | 413 => {
                    let _ = writeln!(
                        self.err,
                        "pernix watch: daemon refused an ack batch (HTTP {status}); its lines may repeat on the next watch"
                    );
                }
                _ => return,
            }
            self.pending_ev.drain(..ne);
        }
    }

    /// Sends `ack_buf`; the status, `None` when no answer came. Keeps the connection on 204.
    fn post_ack(&mut self, deadline: Duration) -> Option<u16> {
        let mut c = match self.ack_conn.take() {
            Some(c) => c,
            None => conn::connect(&self.listener, self.timeout).ok()?,
        };
        c.set_read_timeout(Some(deadline)).ok()?;
        let head = http::request(
            &mut c,
            Method::Post,
            ACK_PATH,
            &self.headers(),
            Body::Json(&self.ack_buf),
        )
        .ok()?;
        if head.status == 204 {
            self.ack_conn = Some(c);
        } else {
            http::read_body(&mut c, &head).ok()?;
        }
        Some(head.status)
    }

    /// Stop signal (step 6): pending acks within 2 s, `stopped by` line, 128 + signo.
    fn stop(&mut self, signo: i32) -> u8 {
        self.ack(STOP_ACKS.min(self.timeout));
        let _ = self.say(&WatchState::Exit {
            signal: sig::name(signo).into(),
        });
        u8::try_from(128 + signo).unwrap_or(Local::Internal.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    const IT: &str = "it_3f9a01c2d4";
    const TH: &str = "th_0200000000";

    fn claim() -> Env {
        Env {
            orca_terminal_handle: Some("term_ab".into()),
            orca_pane_key: Some("pane-1".into()),
            orca_worktree_id: Some("wt-1".into()),
            ..Env::default()
        }
    }

    fn opts(f: impl FnOnce(&mut WatchOpts)) -> WatchOpts {
        let mut o = WatchOpts::default();
        f(&mut o);
        o
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    fn bad(o: &WatchOpts, env: &Env, flag: &str) {
        let e = o.validate(env).unwrap_err();
        assert!(e.starts_with(flag), "{e} should name {flag}");
        assert!(!e.contains('\n'), "one line: {e}");
    }

    /// wait-permission D15, D17: a wait and a start-blocked frame get their own lines.
    #[test]
    fn wait_and_start_blocked_frames_get_their_lines() {
        let term = "term_00000000-0000-4000-8000-000000000001";
        let wait = format!(
            r#"{{"id":{{"item":"{IT}","key":"k_7a2f","group":0}},"actor":"system","kind":"wait","summary":"s","detail":{{"wait":{{"wait":{{"role":"expert","name":"reviewer","agent":"claude","kind":"sign-in","since":1798372440000,"terminal":"{term}"}}}}}}}}"#
        );
        let blocked = format!(
            r#"{{"id":{{"item":"{IT}","key":"k_7a2e","group":0}},"actor":"system","kind":"start-blocked","summary":"s","detail":{{"op":{{"start-blocked":{{"role":"qa","agent":"claude","reason":"agent-trust-workspace","kind":"trust","terminal":"{term}"}}}}}}}}"#
        );
        let mut out = Vec::new();
        for data in [wait, blocked] {
            let e = line::decode_event(data.as_bytes()).unwrap();
            ev_line(&mut out, &e);
        }
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!(
                "{IT} wait expert sign-in {term}: the person answers in the terminal\n\
                 {IT} start-blocked qa agent-trust-workspace {term}\n"
            )
        );
    }

    #[test]
    fn query_from_flags() {
        let env = claim();
        let v = opts(|_| {}).validate(&env).unwrap();
        assert_eq!(v.path, "/api/events");
        assert_eq!(v.terminal.as_deref(), Some("term_ab pane-1 wt-1"));
        assert!(!v.json && v.agy.is_none());
        let v = opts(|o| {
            o.items = s(&[IT, "it_0000000001"]);
            o.threads = s(&[&format!("{IT}:{TH}")]);
            o.board = 1;
            o.project = s(&["proj"]);
            o.repo = s(&["github.com/o/r"]);
            o.drain = 1;
            o.json = 1;
        })
        .validate(&env)
        .unwrap();
        assert_eq!(
            v.path,
            format!(
                "/api/events?item={IT}&item=it_0000000001&thread={IT}:{TH}&board=set&project=proj&repo=github.com/o/r&drain=1"
            )
        );
        assert!(v.json && v.drain);
        let v = opts(|o| o.no_board = 1).validate(&Env::default()).unwrap();
        assert_eq!(v.path, "/api/events?board=clear");
        assert_eq!(v.terminal, None);
    }

    #[test]
    fn usage_errors() {
        let env = claim();
        let many: Vec<String> = (0..65).map(|i| format!("it_{i:010x}")).collect();
        bad(&opts(|o| o.items = many.clone()), &env, "--item/--thread");
        bad(
            &opts(|o| {
                o.items = many[..40].to_vec();
                o.threads = vec![format!("{IT}:{TH}"); 25];
            }),
            &env,
            "--item/--thread",
        );
        assert!(
            opts(|o| o.items = many[..64].to_vec())
                .validate(&env)
                .is_ok()
        );
        bad(&opts(|o| o.items = s(&["it_XYZ"])), &env, "--item");
        bad(&opts(|o| o.threads = s(&[IT])), &env, "--thread");
        bad(
            &opts(|o| o.threads = s(&[&format!("bad:{TH}")])),
            &env,
            "--thread",
        );
        bad(
            &opts(|o| o.threads = s(&[&format!("{IT}:th_x")])),
            &env,
            "--thread",
        );
        bad(&opts(|o| o.board = 2), &env, "--board");
        bad(&opts(|o| o.no_board = 2), &env, "--no-board");
        bad(
            &opts(|o| {
                o.board = 1;
                o.no_board = 1;
            }),
            &env,
            "--no-board",
        );
        bad(
            &opts(|o| {
                o.no_board = 1;
                o.board = 0;
                o.repo = s(&["r"]);
            }),
            &env,
            "--no-board",
        );
        bad(&opts(|o| o.project = s(&["p"])), &env, "--project");
        bad(&opts(|o| o.repo = s(&["r"])), &env, "--repo");
        bad(
            &opts(|o| {
                o.board = 1;
                o.project = s(&["p", "q"]);
            }),
            &env,
            "--project",
        );
        bad(
            &opts(|o| {
                o.board = 1;
                o.repo = s(&["a b"]);
            }),
            &env,
            "--repo",
        );
        bad(
            &opts(|o| {
                o.board = 1;
                o.project = s(&[""]);
            }),
            &env,
            "--project",
        );
        bad(&opts(|o| o.drain = 2), &env, "--drain");
        bad(&opts(|o| o.json = 2), &env, "--json");
        bad(&opts(|o| o.agy = 2), &env, "--agy");
        for cid in [
            None,
            Some(""),
            Some("has space"),
            Some(&*"c".repeat(129)),
            Some("semi;colon"),
        ] {
            let env = Env {
                antigravity_conversation_id: cid.map(OsString::from),
                ..claim()
            };
            bad(&opts(|o| o.agy = 1), &env, "--agy");
        }
        let env = Env {
            antigravity_conversation_id: Some("conv_ID-1".into()),
            ..claim()
        };
        assert_eq!(
            opts(|o| o.agy = 1).validate(&env).unwrap().agy.as_deref(),
            Some("conv_ID-1")
        );
    }

    #[test]
    fn usage_exits_2_before_connecting() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let o = opts(|o| {
            o.drain = 2;
            o.data_dir = Some(PathBuf::from("/nonexistent-pernix-watch"));
        });
        assert_eq!(run(&Env::default(), &o, &mut out, &mut err), 2);
        assert!(out.is_empty());
        assert!(String::from_utf8(err).unwrap().starts_with("--drain:"));
    }

    #[test]
    fn help_carries_the_line_forms() {
        assert!(HELP.contains(
            "<item> <kind> <key>/<group> by=<actor> [th=<thread> ]<summary>[ | read: <command>]"
        ));
    }

    /// Doorbell R7.1: `--mail` and `--mail-types` are gone (clap usage error, exit 2).
    #[test]
    fn mail_flags_rejected() {
        for args in [
            &["pernix", "watch", "--mail"][..],
            &["pernix", "watch", "--mail-types", "status"],
            &["pernix", "watch", "--mail", "--mail-types", "status"],
        ] {
            let r = crate::cli::parse(args.iter().map(OsString::from));
            assert!(
                matches!(r, Err(crate::cli::Stop::Usage(_))),
                "{args:?}: {r:?}"
            );
        }
    }

    /// Doorbell R5.8 (Q3 A1): `--drain --agy` is a usage error, before connecting.
    #[test]
    fn drain_with_agy_is_usage() {
        let env = Env {
            antigravity_conversation_id: Some("conv_1".into()),
            ..claim()
        };
        bad(
            &opts(|o| {
                o.drain = 1;
                o.agy = 1;
            }),
            &env,
            "--drain",
        );
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let o = opts(|o| {
            o.drain = 1;
            o.agy = 1;
            o.data_dir = Some(PathBuf::from("/nonexistent-pernix-watch"));
        });
        assert_eq!(run(&env, &o, &mut out, &mut err), 2);
        assert!(out.is_empty());
        assert_eq!(
            String::from_utf8(err).unwrap(),
            "--drain: --agy is for streams outside Orca\n"
        );
    }

    /// R1-F6: a drain end with more pending identities than one ack holds acks them in batches
    /// under `ACK_MAX`, then posts an empty `caughtUp` ack.
    #[cfg(unix)]
    #[test]
    fn drain_caught_up_ack_batched() {
        use std::io::{BufRead as _, BufReader};
        use std::sync::{Arc, Mutex};
        let dir = crate::testutil::Scratch::new("ack");
        let sock = dir.join("s");
        let l = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let bodies = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let seen = Arc::clone(&bodies);
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(c) = c else { return };
                let mut w = c.try_clone().unwrap();
                let mut r = BufReader::new(c);
                loop {
                    let mut len = 0;
                    let mut line = String::new();
                    loop {
                        line.clear();
                        if r.read_line(&mut line).unwrap_or(0) == 0 {
                            break;
                        }
                        if line == "\r\n" {
                            break;
                        }
                        let lower = line.to_ascii_lowercase();
                        if let Some(v) = lower.strip_prefix("content-length:") {
                            len = v.trim().parse().unwrap();
                        }
                    }
                    if line != "\r\n" {
                        break;
                    }
                    let mut body = vec![0; len];
                    r.read_exact(&mut body).unwrap();
                    seen.lock().unwrap().push(body);
                    w.write_all(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap();
                }
            }
        });
        let env = claim();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let id = EventIdent {
            item: ItemId::parse(IT).unwrap(),
            key: pernix_model::text::parse_idem_key("k1").unwrap(),
            group: 0,
        };
        const N: usize = 40_000;
        let mut w = Watch {
            v: opts(|o| o.drain = 1).validate(&env).unwrap(),
            env: &env,
            data: PathBuf::new(),
            timeout: Duration::from_secs(10),
            out: &mut out,
            err: &mut err,
            listener: sock,
            token: [0; 64],
            sid: Some(7),
            ring: VecDeque::new(),
            pending_ev: vec![id; N],
            lines: Vec::new(),
            ends: Vec::new(),
            burst_ev: Vec::new(),
            marks: Vec::new(),
            ack_conn: None,
            ack_buf: Vec::new(),
            fbuf: vec![0; 8192],
            start: 0,
            end: 0,
            outage: false,
            caught: true,
        };
        assert!(matches!(w.caught_up(), Flow::Exit(0)));
        drop(w);
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains("pernix: caught up")
        );
        let bodies = bodies.lock().unwrap();
        assert!(bodies.len() >= 3, "{} acks", bodies.len());
        assert!(bodies.iter().all(|b| b.len() <= ACK_MAX));
        let v: Vec<Value> = bodies
            .iter()
            .map(|b| serde_json::from_slice(b).unwrap())
            .collect();
        let (last, rest) = v.split_last().unwrap();
        assert_eq!(last["caughtUp"], true, "{last}");
        assert_eq!(last["events"].as_array().map(Vec::len), Some(0));
        assert!(rest.iter().all(|a| a["caughtUp"] != true));
        let acked: usize = rest
            .iter()
            .map(|a| a["events"].as_array().unwrap().len())
            .sum();
        assert_eq!(acked, N);
    }
}
