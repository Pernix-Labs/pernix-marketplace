//! NDJSON client: request build, envelope parse, retry once (R1.4, R2, DD5).

use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::discovery::{self, Discovery, Secret};
use crate::error::{ErrorKind, JsonType, ProtocolReason, ReadError};
use crate::json::{ScanError, Scanner, Span, Token, unescape};
use crate::method::Method;
use crate::snapshot::Path;
use crate::transport::{self, INITIAL_BUF, MAX_LINE, TransportError};

/// Remote error caps in bytes (design "String caps"); longer values are truncated.
const MAX_CODE: usize = 128;
const MAX_MESSAGE: usize = 1024;
const REDACTED: &str = "<redacted>";

/// Dynamic part of a request's params.
#[derive(Clone, Copy, Debug)]
pub enum Param<'a> {
    None,
    /// `terminal.show` handle; validated `term_` + UUID before sending (R3.4).
    Handle(&'a str),
    /// Escaped JSON string span from the previous page's cursor, sent verbatim.
    Cursor(&'a [u8]),
    /// `agentSession.modelCatalog` agent id; validated `[a-z0-9-]{1,24}` before sending.
    Agent(&'a str),
    /// `workerList` only: the recent read's params replace the table params.
    Recent,
    /// `workerList` only: the retained read's params replace the table params; `Some` = its cursor.
    Retained(Option<&'a [u8]>),
}

/// A successful call: the `result` value's bytes inside the reused response buffer.
#[derive(Debug)]
pub struct Reply<'a> {
    pub result: &'a [u8],
    /// `_meta.runtimeId` differed from the known one (retried; caller re-probes, R6.7).
    pub runtime_changed: bool,
}

pub struct Client {
    dir: PathBuf,
    disc: Option<Discovery>,
    /// Token of the last good discovery, kept through a failed rediscovery to scrub CLI errors.
    last_token: Option<Secret>,
    next_id: u64,
    /// Reused request line (256 B initial, DD4).
    req: Vec<u8>,
    /// Reused response buffer (1 MiB initial, DD4).
    resp: Vec<u8>,
}

/// A known miss code for `err.method` (R4.6): the item is gone, not drift, not counted.
pub fn is_miss(err: &ReadError) -> bool {
    matches!(&err.kind, ErrorKind::Remote { code, .. } if err.method.miss_codes().contains(&&**code))
}

/// Token rejection codes (protocol contract item 4).
fn is_auth(code: &str) -> bool {
    code == "unauthorized" || code.starts_with("invalid_auth")
}

/// `{"_keepalive":true}`, tolerant of whitespace and extra keys.
fn is_keepalive(line: &[u8]) -> bool {
    let Ok(mut sc) = Scanner::new(line) else {
        return false;
    };
    sc.next_token() == Ok(Some(Token::ObjStart))
        && matches!(sc.next_key(), Ok(Some(k)) if k.bytes(line) == b"_keepalive")
        && sc.next_token() == Ok(Some(Token::Bool(true)))
}

/// `term_` + 8-4-4-4-12 hex: nothing in it needs JSON escaping (DD5).
pub(crate) fn valid_handle(h: &str) -> bool {
    let Some(uuid) = h.strip_prefix("term_") else {
        return false;
    };
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Decimal digits of `n` rendered on the stack.
fn render(mut n: u64, buf: &mut [u8; 20]) -> &[u8] {
    let mut i = buf.len();
    loop {
        i -= 1;
        if let Some(d) = buf.get_mut(i) {
            *d = b'0' + (n % 10) as u8;
        }
        n /= 10;
        if n == 0 {
            break;
        }
    }
    buf.get(i..).unwrap_or_default()
}

/// What one attempt produced, as ranges into `resp` so a retry can reuse the buffer.
enum Attempt {
    Ok {
        result: Range<usize>,
        /// `_meta.runtimeId` string, escaped.
        runtime: Range<usize>,
        same_runtime: bool,
    },
    /// Connect failure or token rejection: rediscover and retry.
    Retry(ErrorKind),
    Fail(ErrorKind),
}

/// Envelope fields as spans into the line. Strings exclude quotes; `result` is the whole value.
#[derive(Default)]
pub(crate) struct Envelope {
    id: Option<Span>,
    pub(crate) ok: Option<bool>,
    pub(crate) result: Option<Span>,
    code: Option<Span>,
    message: Option<Span>,
    runtime_id: Option<Span>,
}

impl Envelope {
    /// `ok:false` error as a token-scrubbed, capped `Remote` (R8.5); `None` without a `code`.
    /// The one remote-error path of the socket and the CLI.
    pub(crate) fn remote(&self, line: &[u8], token: &[u8]) -> Option<ErrorKind> {
        let code = scrub(self.code?.bytes(line), token, MAX_CODE);
        let message = self
            .message
            .map_or_else(|| "".into(), |m| scrub(m.bytes(line), token, MAX_MESSAGE));
        Some(ErrorKind::Remote { code, message })
    }
}

fn scan_err(e: ScanError) -> ErrorKind {
    match e {
        ScanError::Malformed(r) => ErrorKind::Protocol(r),
        ScanError::Cap(got) => ErrorKind::Shape {
            path: "result".into(),
            expected: JsonType::Any,
            got,
        },
    }
}

const ENVELOPE: ErrorKind = ErrorKind::Protocol(ProtocolReason::Envelope);

/// String value next, else `None` with the value skipped.
fn str_value(sc: &mut Scanner<'_>) -> Result<Option<Span>, ScanError> {
    let v = sc.skip_value()?;
    let src = sc.src();
    Ok(match v.bytes(src) {
        [b'"', .., b'"'] if v.end - v.start >= 2 => Some(Span {
            start: v.start + 1,
            end: v.end - 1,
        }),
        _ => None,
    })
}

/// Iterates the object whose `{` is next, `f` handling (or skipping) each key's value.
fn object(
    sc: &mut Scanner<'_>,
    mut f: impl FnMut(&mut Scanner<'_>, &[u8]) -> Result<(), ScanError>,
) -> Result<bool, ScanError> {
    let src = sc.src();
    match sc.next_token()? {
        Some(Token::ObjStart) => {}
        Some(Token::ArrStart) => {
            // Not an object: skip the rest of the array.
            let mut i = 0;
            while sc.next_elem(i)? {
                sc.skip_value()?;
                i += 1;
            }
            return Ok(false);
        }
        Some(_) => return Ok(false),
        None => return Err(ScanError::Malformed(ProtocolReason::NotJson)),
    }
    while let Some(key) = sc.next_key()? {
        f(sc, key.bytes(src))?;
    }
    Ok(true)
}

/// Socket envelope parse, for the fuzz hook (`fake::parse_all`).
#[cfg(feature = "fake")]
pub(crate) fn check_envelope(line: &[u8]) -> Result<(), ErrorKind> {
    parse_envelope(line).map(|_| ())
}

pub(crate) fn parse_envelope(line: &[u8]) -> Result<Envelope, ErrorKind> {
    let mut sc = Scanner::new(line).map_err(scan_err)?;
    let mut env = Envelope::default();
    let is_obj = object(&mut sc, |sc, key| {
        match key {
            b"id" => env.id = str_value(sc)?,
            b"ok" => {
                env.ok = match sc.next_token()? {
                    Some(Token::Bool(b)) => Some(b),
                    Some(Token::ObjStart | Token::ArrStart) => {
                        return Err(ScanError::Malformed(ProtocolReason::Envelope));
                    }
                    _ => None,
                }
            }
            b"result" => env.result = Some(sc.skip_value()?),
            b"error" => {
                object(sc, |sc, key| {
                    match key {
                        b"code" => env.code = str_value(sc)?,
                        b"message" => env.message = str_value(sc)?,
                        _ => {
                            sc.skip_value()?;
                        }
                    }
                    Ok(())
                })?;
            }
            b"_meta" => {
                object(sc, |sc, key| {
                    if key == b"runtimeId" {
                        env.runtime_id = str_value(sc)?;
                    } else {
                        sc.skip_value()?;
                    }
                    Ok(())
                })?;
            }
            _ => {
                sc.skip_value()?;
            }
        }
        Ok(())
    })
    .map_err(scan_err)?;
    sc.finish().map_err(scan_err)?;
    if !is_obj {
        return Err(ENVELOPE);
    }
    Ok(env)
}

/// Escaped span equals the unescaped `known` string.
fn same_str(raw: &[u8], known: &str) -> bool {
    raw == known.as_bytes() || (raw.contains(&b'\\') && unescape(raw).is_ok_and(|s| *s == *known))
}

/// Unescaped, token-scrubbed, capped at `cap` bytes on a char boundary (R8.5).
fn scrub(raw: &[u8], token: &[u8], cap: usize) -> Box<str> {
    let mut s =
        unescape(raw).map_or_else(|_| String::from_utf8_lossy(raw).into_owned(), String::from);
    if !token.is_empty() {
        // The token is held escaped; scrub both forms.
        if let Ok(plain) = unescape(token)
            && !plain.is_empty()
        {
            s = s.replace(&*plain, REDACTED);
        }
        s = s.replace(&*String::from_utf8_lossy(token), REDACTED);
    }
    let mut end = s.len().min(cap);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s.into()
}

impl Client {
    /// `dir` = resolved user-data dir; allocates the reusable buffers. Discovery is read on the first call.
    pub fn new(dir: PathBuf) -> Client {
        Client {
            dir,
            disc: None,
            last_token: None,
            next_id: 0,
            req: Vec::with_capacity(256),
            resp: Vec::with_capacity(INITIAL_BUF),
        }
    }

    /// Current discovery, if the last (re)discovery succeeded.
    pub fn discovery(&self) -> Option<&Discovery> {
        self.disc.as_ref()
    }

    /// Escaped token of the last good discovery (empty before one), for scrubbing only.
    pub fn last_token(&self) -> &[u8] {
        self.last_token.as_ref().map_or(&[], Secret::expose)
    }

    /// Re-reads discovery; `true` if the runtime id differs from the previous one.
    fn discover(&mut self) -> Result<bool, ErrorKind> {
        let old = self.disc.take();
        let new = discovery::read(&self.dir).map_err(ErrorKind::Discovery)?;
        let changed = old.is_some_and(|o| o.runtime_id != new.runtime_id);
        self.last_token = Some(new.token.clone());
        self.disc = Some(new);
        Ok(changed)
    }

    /// One call with rediscover-and-retry once (R1.4) within `timeout`.
    pub fn call(
        &mut self,
        method: Method,
        param: Param<'_>,
        timeout: Duration,
    ) -> Result<Reply<'_>, ReadError> {
        let mut params = method.params();
        let extra = match param {
            Param::None => None,
            Param::Recent if method == Method::WorkerList => {
                params = crate::method::WORKER_RECENT_PARAMS;
                None
            }
            Param::Retained(c) if method == Method::WorkerList => {
                params = crate::method::WORKER_RETAINED_PARAMS;
                c.map(|c| (&b"cursor"[..], c))
            }
            Param::Recent | Param::Retained(_) => return Err(self.err(method, ENVELOPE)),
            Param::Handle(h) if valid_handle(h) => Some((&b"terminal"[..], h.as_bytes())),
            // Nothing sent (R3.4).
            Param::Handle(_) => return Err(self.err(method, ENVELOPE)),
            Param::Cursor(c) => Some((&b"cursor"[..], c)),
            Param::Agent(a) if crate::schema::agent_id(a.as_bytes()) => {
                Some((&b"agent"[..], a.as_bytes()))
            }
            Param::Agent(_) => return Err(self.err(method, ENVELOPE)),
        };
        let Some(name) = method.socket_name() else {
            return Err(self.err(method, ErrorKind::NotAllowed));
        };
        let (result, runtime_changed) = self
            .call_inner(name, params, extra, Instant::now() + timeout)
            .map_err(|kind| self.err(method, kind))?;
        Ok(Reply {
            result: self.resp.get(result).unwrap_or_default(),
            runtime_changed,
        })
    }

    /// Recorder only: `params` is a whole JSON object sent verbatim.
    #[cfg(feature = "record")]
    pub fn call_raw(&mut self, method: Method, params: &[u8]) -> Result<&[u8], ReadError> {
        let deadline = Instant::now() + Duration::from_millis(method.timeout_ms().into());
        let name = method
            .socket_name()
            .ok_or_else(|| self.err(method, ErrorKind::NotAllowed))?;
        let (result, _) = self
            .call_inner(name, params, None, deadline)
            .map_err(|kind| self.err(method, kind))?;
        Ok(self.resp.get(result).unwrap_or_default())
    }

    fn err(&self, method: Method, kind: ErrorKind) -> ReadError {
        ReadError {
            method,
            path: Path::Socket,
            kind,
        }
    }

    /// A write outside the read-only `Method` table (`focus.rs`): same retry-once and
    /// runtime-id handling; `Ok` carries `runtime_changed`, the result is dropped.
    pub(crate) fn write(
        &mut self,
        name: &'static str,
        params: &[u8],
        extra: Option<(&[u8], &[u8])>,
        deadline: Instant,
    ) -> Result<bool, ErrorKind> {
        self.call_inner(name, params, extra, deadline)
            .map(|(_, changed)| changed)
    }

    fn call_inner(
        &mut self,
        name: &str,
        params: &[u8],
        extra: Option<(&[u8], &[u8])>,
        deadline: Instant,
    ) -> Result<(Range<usize>, bool), ErrorKind> {
        let mut changed = false;
        if self.disc.is_none() {
            self.discover()?;
        }
        match self.attempt(name, params, extra, deadline) {
            Attempt::Ok {
                result,
                same_runtime: true,
                ..
            } => return Ok((result, false)),
            Attempt::Ok { .. } => changed = true,
            Attempt::Retry(_) => {}
            Attempt::Fail(kind) => return Err(kind),
        }
        changed |= self.discover()?;
        match self.attempt(name, params, extra, deadline) {
            Attempt::Ok {
                result,
                runtime,
                same_runtime,
            } => {
                // Discovery lags the runtime: adopt its id so later calls do not retry each time.
                if !same_runtime
                    && let Ok(id) = unescape(self.resp.get(runtime).unwrap_or_default())
                    && let Some(d) = &mut self.disc
                {
                    d.runtime_id = id;
                }
                Ok((result, changed || !same_runtime))
            }
            Attempt::Retry(kind) | Attempt::Fail(kind) => Err(kind),
        }
    }

    /// Builds and sends one request, classifies the reply.
    fn attempt(
        &mut self,
        name: &str,
        params: &[u8],
        extra: Option<(&[u8], &[u8])>,
        deadline: Instant,
    ) -> Attempt {
        let Some(disc) = &self.disc else {
            return Attempt::Fail(ErrorKind::Discovery(crate::route::Reason::DiscoveryMissing));
        };
        self.next_id += 1;
        let mut digits = [0u8; 20];
        let id = render(self.next_id, &mut digits);
        let req = &mut self.req;
        req.clear();
        req.extend_from_slice(b"{\"id\":\"p");
        req.extend_from_slice(id);
        req.extend_from_slice(b"\",\"authToken\":\"");
        req.extend_from_slice(disc.token.expose());
        req.extend_from_slice(b"\",\"method\":\"");
        req.extend_from_slice(name.as_bytes());
        req.extend_from_slice(b"\",\"params\":");
        match extra {
            None => req.extend_from_slice(params),
            Some((key, value)) => {
                let open = params.strip_suffix(b"}").unwrap_or(b"{");
                req.extend_from_slice(open);
                if open != b"{" {
                    req.push(b',');
                }
                req.push(b'"');
                req.extend_from_slice(key);
                req.extend_from_slice(b"\":\"");
                req.extend_from_slice(value);
                req.extend_from_slice(b"\"}");
            }
        }
        req.extend_from_slice(b"}\n");

        let line = match transport::exchange(
            &disc.endpoint,
            &self.req,
            &mut self.resp,
            deadline,
            &is_keepalive,
        ) {
            Ok(line) => line,
            Err(TransportError::Connect(k)) => return Attempt::Retry(ErrorKind::Connect(k)),
            Err(TransportError::Timeout) => return Attempt::Fail(ErrorKind::Timeout),
            Err(TransportError::TooLarge) => {
                return Attempt::Fail(ErrorKind::TooLarge {
                    cap: MAX_LINE as u32,
                });
            }
            Err(TransportError::Eof) => {
                return Attempt::Fail(ErrorKind::Protocol(ProtocolReason::Eof));
            }
        };
        let bytes = self.resp.get(line.clone()).unwrap_or_default();
        let env = match parse_envelope(bytes) {
            Ok(env) => env,
            Err(kind) => return Attempt::Fail(kind),
        };
        let at = |s: Span| s.start as usize + line.start..s.end as usize + line.start;
        match env.id.map(|s| s.bytes(bytes)) {
            Some([b'p', rest @ ..]) if rest == id => {}
            _ => return Attempt::Fail(ErrorKind::Protocol(ProtocolReason::IdMismatch)),
        }
        match env.ok {
            Some(true) => match (env.result, env.runtime_id) {
                (Some(result), Some(rid)) => Attempt::Ok {
                    result: at(result),
                    runtime: at(rid),
                    same_runtime: same_str(rid.bytes(bytes), &disc.runtime_id),
                },
                _ => Attempt::Fail(ENVELOPE),
            },
            Some(false) => match env.remote(bytes, disc.token.expose()) {
                Some(kind) if matches!(&kind, ErrorKind::Remote { code, .. } if is_auth(code)) => {
                    Attempt::Retry(kind)
                }
                Some(kind) => Attempt::Fail(kind),
                None => Attempt::Fail(ENVELOPE),
            },
            None => Attempt::Fail(ENVELOPE),
        }
    }
}

#[cfg(all(test, any(unix, all(windows, feature = "fake"))))]
pub(crate) mod tests {
    use super::*;
    use std::path::Path as FsPath;
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};

    pub(crate) const TOKEN: &str = "s3cret-Tok";
    pub(crate) const UUID_HANDLE: &str = "term_0a1b2c3d-0000-4000-8000-00000000abcd";

    /// One connection's reply: gets the request line, returns bytes to write (or sleeps).
    pub(crate) type Reply = Box<dyn FnOnce(&[u8]) -> Vec<u8> + Send>;

    pub(crate) struct Server {
        pub(crate) dir: PathBuf,
        pub(crate) endpoint_json: String,
        pub(crate) requests: Arc<Mutex<Vec<String>>>,
        pub(crate) thread: JoinHandle<()>,
        // Removes the dir on drop: held here so it outlives `dir` and the server thread.
        pub(crate) _scratch: discovery::tests::Scratch,
    }

    pub(crate) fn write_disc(dir: &FsPath, endpoint_json: &str, runtime: &str, token: &str) {
        let json = format!(
            r#"{{"runtimeId":"{runtime}","authToken":"{token}","transports":[{endpoint_json}]}}"#
        );
        std::fs::write(dir.join(discovery::FILE), json).unwrap();
    }

    pub(crate) fn ok_line(id: &str, runtime: &str, result: &str) -> Vec<u8> {
        format!(
            r#"{{"id":"{id}","ok":true,"result":{result},"_meta":{{"runtimeId":"{runtime}"}}}}"#
        )
        .into_bytes()
        .into_iter()
        .chain(*b"\n")
        .collect()
    }

    /// Request id of a request line.
    pub(crate) fn req_id(req: &[u8]) -> String {
        let s = std::str::from_utf8(req).unwrap();
        s.split('"').nth(3).unwrap().to_string()
    }

    /// Serves `replies.len()` connections in order; discovery file says runtime `rt1`, `TOKEN`.
    pub(crate) fn serve(replies: Vec<Reply>) -> Server {
        let scratch = discovery::tests::Scratch::new("cl");
        let dir = scratch.path().to_path_buf();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        #[cfg(unix)]
        let (endpoint_json, thread) = {
            use std::io::{BufRead, BufReader, Write};
            use std::os::unix::net::UnixListener;
            let path = dir.join("s.sock");
            let listener = UnixListener::bind(&path).unwrap();
            let thread = thread::spawn(move || {
                for reply in replies {
                    let (stream, _) = listener.accept().unwrap();
                    let mut reader = BufReader::new(stream);
                    let mut req = Vec::new();
                    reader.read_until(b'\n', &mut req).unwrap();
                    req.pop();
                    seen.lock()
                        .unwrap()
                        .push(String::from_utf8(req.clone()).unwrap());
                    let _ = reader.into_inner().write_all(&reply(&req));
                }
            });
            (
                format!(r#"{{"kind":"unix","endpoint":"{}"}}"#, path.display()),
                thread,
            )
        };
        #[cfg(windows)]
        let (endpoint_json, thread) = {
            use crate::fake::pipe_server::PipeServer;
            use std::sync::atomic::{AtomicU32, Ordering};
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let name = format!(r"\\.\pipe\pernix-orca-cl-{}-{n}", std::process::id());
            let wide: Box<[u16]> = name.encode_utf16().chain([0]).collect();
            let mut pipe = PipeServer::new(&wide).unwrap();
            let thread = thread::spawn(move || {
                for reply in replies {
                    pipe.accept().unwrap();
                    let mut req = Vec::new();
                    pipe.read_line(&mut req).unwrap();
                    seen.lock()
                        .unwrap()
                        .push(String::from_utf8(req.clone()).unwrap());
                    let _ = pipe.write(&reply(&req));
                    let _ = pipe.disconnect();
                }
            });
            (
                format!(
                    r#"{{"kind":"named-pipe","endpoint":"{}"}}"#,
                    name.replace('\\', r"\\")
                ),
                thread,
            )
        };
        write_disc(&dir, &endpoint_json, "rt1", TOKEN);
        Server {
            dir,
            endpoint_json,
            requests,
            thread,
            _scratch: scratch,
        }
    }

    pub(crate) fn reply(f: impl FnOnce(&[u8]) -> Vec<u8> + Send + 'static) -> Reply {
        Box::new(f)
    }

    pub(crate) fn ok_reply(result: &'static str) -> Reply {
        reply(move |req| ok_line(&req_id(req), "rt1", result))
    }

    pub(crate) fn client(s: &Server) -> Client {
        Client::new(s.dir.clone())
    }

    pub(crate) const T: Duration = Duration::from_secs(5);

    /// Neither the token nor its escaped form appears in `Display` or `Debug` (R8.5).
    fn assert_no_token(e: &ReadError) {
        for text in [e.to_string(), format!("{e:?}"), format!("{:?}", e.kind)] {
            assert!(!text.contains(TOKEN), "{text}");
        }
    }

    fn call_err(c: &mut Client, method: Method, param: Param<'_>) -> ReadError {
        let e = c.call(method, param, T).unwrap_err();
        assert_no_token(&e);
        e
    }

    #[test]
    fn success_request_line_and_result() {
        let s = serve(vec![
            ok_reply(r#"{"appVersion":"1.4.259"}"#),
            ok_reply("[1]"),
        ]);
        let mut c = client(&s);
        let r = c.call(Method::StatusGet, Param::None, T).unwrap();
        assert_eq!(r.result, br#"{"appVersion":"1.4.259"}"#);
        assert!(!r.runtime_changed);
        let r = c.call(Method::TerminalList, Param::None, T).unwrap();
        assert_eq!(r.result, b"[1]");
        s.thread.join().unwrap();
        assert_eq!(
            *s.requests.lock().unwrap(),
            [
                format!(
                    r#"{{"id":"p1","authToken":"{TOKEN}","method":"status.get","params":{{}}}}"#
                ),
                format!(
                    r#"{{"id":"p2","authToken":"{TOKEN}","method":"terminal.list","params":{{"includeVisualLayouts":false}}}}"#
                ),
            ]
        );
    }

    #[test]
    fn dynamic_params() {
        let s = serve(vec![ok_reply("{}"), ok_reply("{}")]);
        let mut c = client(&s);
        c.call(Method::TerminalShow, Param::Handle(UUID_HANDLE), T)
            .unwrap();
        c.call(Method::WorkerList, Param::Cursor(br"c-1\u0041"), T)
            .unwrap();
        s.thread.join().unwrap();
        let reqs = s.requests.lock().unwrap();
        assert!(
            reqs[0].ends_with(&format!(r#""params":{{"terminal":"{UUID_HANDLE}"}}}}"#)),
            "{}",
            reqs[0]
        );
        assert!(
            reqs[1].ends_with(r#""params":{"terminalState":"active","cursor":"c-1\u0041"}}"#),
            "{}",
            reqs[1]
        );
    }

    #[test]
    fn handle_validation_rejects_before_sending() {
        let s = serve(vec![]);
        let mut c = client(&s);
        for bad in [
            "term_bad",
            "0a1b2c3d-0000-4000-8000-00000000abcd",
            "term_0a1b2c3d-0000-4000-8000-00000000abc\"",
            "term_0a1b2c3d_0000-4000-8000-00000000abcd",
            "term_0a1b2c3d-0000-4000-8000-00000000abcde",
        ] {
            let e = call_err(&mut c, Method::TerminalShow, Param::Handle(bad));
            assert_eq!(e.kind, ENVELOPE, "{bad}");
        }
        s.thread.join().unwrap();
        assert!(s.requests.lock().unwrap().is_empty());
        assert!(valid_handle(UUID_HANDLE));
        assert!(valid_handle("term_0A1B2C3D-0000-4000-8000-00000000ABCD"));
    }

    #[test]
    fn keepalive_skipped() {
        let s = serve(vec![reply(|req| {
            let mut out = b"{\"_keepalive\":true}\n{ \"_keepalive\" : true }\n".to_vec();
            out.extend(ok_line(&req_id(req), "rt1", "7"));
            out
        })]);
        let mut c = client(&s);
        assert_eq!(
            c.call(Method::StatusGet, Param::None, T).unwrap().result,
            b"7"
        );
        s.thread.join().unwrap();
    }

    #[test]
    fn protocol_failures() {
        let cases: Vec<(Reply, ProtocolReason)> = vec![
            (
                reply(|_| ok_line("p99", "rt1", "1")),
                ProtocolReason::IdMismatch,
            ),
            (reply(|_| b"not json\n".to_vec()), ProtocolReason::NotJson),
            (reply(|_| b"[1]\n".to_vec()), ProtocolReason::Envelope),
            (
                reply(|req| {
                    format!(r#"{{"id":"{}","ok":true,"result":1}}"#, req_id(req))
                        .into_bytes()
                        .into_iter()
                        .chain(*b"\n")
                        .collect()
                }),
                ProtocolReason::Envelope,
            ),
            (
                reply(|req| {
                    format!(r#"{{"id":"{}","ok":false}}"#, req_id(req))
                        .into_bytes()
                        .into_iter()
                        .chain(*b"\n")
                        .collect()
                }),
                ProtocolReason::Envelope,
            ),
            (reply(|_| b"{\"id\":\"p".to_vec()), ProtocolReason::Eof),
        ];
        let (replies, wants): (Vec<_>, Vec<_>) = cases.into_iter().unzip();
        let n = replies.len();
        let s = serve(replies);
        let mut c = client(&s);
        for want in wants {
            let e = call_err(&mut c, Method::StatusGet, Param::None);
            assert_eq!(e.kind, ErrorKind::Protocol(want));
        }
        s.thread.join().unwrap();
        assert_eq!(s.requests.lock().unwrap().len(), n, "no retries");
    }

    #[test]
    fn remote_error_scrubbed_and_miss_flagged() {
        let long = "x".repeat(2000);
        let s = serve(vec![
            reply(|req| {
                format!(
                    r#"{{"id":"{}","ok":false,"error":{{"code":"terminal_handle_stale","message":"bad {TOKEN} \u0041","data":{{"a":[1]}}}},"_meta":{{"runtimeId":null}}}}"#,
                    req_id(req)
                )
                .into_bytes()
                .into_iter()
                .chain(*b"\n")
                .collect()
            }),
            reply(move |req| {
                format!(
                    r#"{{"id":"{}","ok":false,"error":{{"code":"method_not_found","message":"{long}"}}}}"#,
                    req_id(req)
                )
                .into_bytes()
                .into_iter()
                .chain(*b"\n")
                .collect()
            }),
        ]);
        let mut c = client(&s);
        let e = call_err(&mut c, Method::TerminalShow, Param::Handle(UUID_HANDLE));
        assert_eq!(
            e.kind,
            ErrorKind::Remote {
                code: "terminal_handle_stale".into(),
                message: "bad <redacted> A".into()
            }
        );
        assert!(is_miss(&e));
        let e = call_err(&mut c, Method::StatusGet, Param::None);
        let ErrorKind::Remote { code, message } = &e.kind else {
            panic!("{e:?}")
        };
        assert_eq!(&**code, "method_not_found");
        assert_eq!(message.len(), MAX_MESSAGE);
        assert!(!is_miss(&e));
        s.thread.join().unwrap();
        assert_eq!(s.requests.lock().unwrap().len(), 2, "no retries");
    }

    #[test]
    fn auth_rejection_rediscovers_and_retries() {
        let dir = Arc::new(Mutex::new(None::<(PathBuf, String)>));
        let shared = Arc::clone(&dir);
        let s = serve(vec![
            reply(move |req| {
                // Orca restarted: new token and runtime id in the discovery file.
                let (d, ep) = shared.lock().unwrap().clone().unwrap();
                write_disc(&d, &ep, "rt2", "new-tok");
                format!(
                    r#"{{"id":"{}","ok":false,"error":{{"code":"unauthorized","message":"token {TOKEN} rejected"}}}}"#,
                    req_id(req)
                )
                .into_bytes()
                .into_iter()
                .chain(*b"\n")
                .collect()
            }),
            reply(|req| ok_line(&req_id(req), "rt2", "1")),
        ]);
        *dir.lock().unwrap() = Some((s.dir.clone(), s.endpoint_json.clone()));
        let mut c = client(&s);
        let r = c.call(Method::StatusGet, Param::None, T).unwrap();
        assert_eq!(r.result, b"1");
        assert!(r.runtime_changed);
        assert_eq!(&*c.discovery().unwrap().runtime_id, "rt2");
        s.thread.join().unwrap();
        let reqs = s.requests.lock().unwrap();
        assert!(reqs[0].contains(TOKEN));
        assert!(reqs[1].contains(r#""authToken":"new-tok""#), "{}", reqs[1]);
    }

    #[test]
    fn auth_rejection_twice_fails_remote() {
        let rejected = |req: &[u8]| -> Vec<u8> {
            format!(
                r#"{{"id":"{}","ok":false,"error":{{"code":"invalid_auth_token","message":"{TOKEN}"}}}}"#,
                req_id(req)
            )
            .into_bytes()
            .into_iter()
            .chain(*b"\n")
            .collect()
        };
        let s = serve(vec![reply(rejected), reply(rejected)]);
        let mut c = client(&s);
        let e = call_err(&mut c, Method::StatusGet, Param::None);
        assert!(
            matches!(&e.kind, ErrorKind::Remote { code, message } if &**code == "invalid_auth_token" && &**message == REDACTED),
            "{e:?}"
        );
        s.thread.join().unwrap();
        assert_eq!(s.requests.lock().unwrap().len(), 2);
    }

    #[test]
    fn connect_failure_rediscovers() {
        let s = serve(vec![ok_reply("1")]);
        let mut c = client(&s);
        #[cfg(unix)]
        let dead = r#"{"kind":"unix","endpoint":"/nonexistent/pernix/o.sock"}"#;
        #[cfg(windows)]
        let dead = r#"{"kind":"named-pipe","endpoint":"\\\\.\\pipe\\pernix-orca-none"}"#;
        write_disc(&s.dir, dead, "rt1", TOKEN);
        c.discover().unwrap();
        write_disc(&s.dir, &s.endpoint_json, "rt1", TOKEN);
        let r = c.call(Method::StatusGet, Param::None, T).unwrap();
        assert_eq!(r.result, b"1");
        assert!(!r.runtime_changed);
        s.thread.join().unwrap();

        // Still unreachable after the retry: Connect.
        write_disc(&s.dir, dead, "rt1", TOKEN);
        let e = call_err(&mut c, Method::StatusGet, Param::None);
        assert!(matches!(e.kind, ErrorKind::Connect(_)), "{e:?}");
        // Orca gone: the discovery error wins.
        std::fs::remove_file(s.dir.join(discovery::FILE)).unwrap();
        let e = call_err(&mut c, Method::StatusGet, Param::None);
        assert_eq!(
            e.kind,
            ErrorKind::Discovery(crate::route::Reason::DiscoveryMissing)
        );
        assert!(c.discovery().is_none());
    }

    #[test]
    fn runtime_id_change_retries_and_flags() {
        let shared = Arc::new(Mutex::new(None::<(PathBuf, String)>));
        let sh = Arc::clone(&shared);
        let s = serve(vec![
            ok_reply("0"),
            reply(move |req| {
                let (d, ep) = sh.lock().unwrap().clone().unwrap();
                write_disc(&d, &ep, "rt2", TOKEN);
                ok_line(&req_id(req), "rt2", "1")
            }),
            reply(|req| ok_line(&req_id(req), "rt2", "2")),
            // Discovery file lags: rt3 is adopted after one retry, then calls are single again.
            reply(|req| ok_line(&req_id(req), "rt3", "3")),
            reply(|req| ok_line(&req_id(req), "rt3", "4")),
            reply(|req| ok_line(&req_id(req), "rt3", "5")),
        ]);
        *shared.lock().unwrap() = Some((s.dir.clone(), s.endpoint_json.clone()));
        let mut c = client(&s);
        assert!(
            !c.call(Method::StatusGet, Param::None, T)
                .unwrap()
                .runtime_changed
        );
        let r = c.call(Method::StatusGet, Param::None, T).unwrap();
        assert_eq!((r.result, r.runtime_changed), (&b"2"[..], true));
        let r = c.call(Method::StatusGet, Param::None, T).unwrap();
        assert_eq!((r.result, r.runtime_changed), (&b"4"[..], true));
        assert_eq!(&*c.discovery().unwrap().runtime_id, "rt3");
        let r = c.call(Method::StatusGet, Param::None, T).unwrap();
        assert_eq!((r.result, r.runtime_changed), (&b"5"[..], false));
        s.thread.join().unwrap();
        assert_eq!(s.requests.lock().unwrap().len(), 6);
    }

    #[test]
    fn timeout_no_retry() {
        let s = serve(vec![reply(|_| {
            thread::sleep(Duration::from_millis(600));
            Vec::new()
        })]);
        let mut c = client(&s);
        let start = Instant::now();
        let e = c
            .call(Method::StatusGet, Param::None, Duration::from_millis(150))
            .unwrap_err();
        assert_no_token(&e);
        assert_eq!(e.kind, ErrorKind::Timeout);
        assert!(start.elapsed() < Duration::from_millis(500));
        s.thread.join().unwrap();
        assert_eq!(s.requests.lock().unwrap().len(), 1);
    }

    #[test]
    fn cli_only_method_not_sent() {
        let s = serve(vec![]);
        let mut c = client(&s);
        let e = call_err(&mut c, Method::CliStatus, Param::None);
        assert_eq!(e.kind, ErrorKind::NotAllowed);
        s.thread.join().unwrap();
    }

    #[test]
    fn render_digits() {
        let mut b = [0; 20];
        assert_eq!(render(0, &mut b), b"0");
        assert_eq!(render(42, &mut b), b"42");
        assert_eq!(render(u64::MAX, &mut b), b"18446744073709551615");
    }
}
