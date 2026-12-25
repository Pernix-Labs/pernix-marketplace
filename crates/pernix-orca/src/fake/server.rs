//! Fake runtime server thread: accepts, and serves each connection (one request line) on its own
//! thread, so a silent client never pins the accept loop (Windows pipe reads have no timeout).

use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use super::Script;
use crate::json::{Scanner, Token, unescape};
use crate::method::Method;

/// State shared between the test thread and the server thread.
#[derive(Debug, Default)]
pub(super) struct Shared {
    pub fixtures: PathBuf,
    pub scripts: HashMap<Method, VecDeque<Script>>,
    pub calls: Vec<(Box<str>, Box<[u8]>)>,
    pub runtime_id: String,
    pub token: String,
    pub app_version: Option<String>,
    pub reject_token: bool,
    /// One-shot `terminal.focus` error code.
    pub focus_error: Option<String>,
    /// One-shot wait before the next `terminal.focus` reply.
    pub focus_delay: Option<Duration>,
    pub stopped: bool,
    /// The server thread has its socket (or pipe instance) up.
    pub listening: bool,
    pub shutdown: bool,
}

#[derive(Default)]
pub(super) struct State {
    shared: Mutex<Shared>,
    /// Signalled on every `stopped`, `listening` and `shutdown` change.
    pub changed: Condvar,
}

impl State {
    pub fn new(shared: Shared) -> State {
        State {
            shared: Mutex::new(shared),
            changed: Condvar::new(),
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_listening(&self, listening: bool) {
        self.lock().listening = listening;
        self.changed.notify_all();
    }
}

/// Server thread body: listens unless stopped, until shutdown.
pub(super) fn run(state: &Arc<State>, endpoint: &Path) {
    loop {
        {
            let mut s = state.lock();
            while s.stopped && !s.shutdown {
                s = state
                    .changed
                    .wait(s)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if s.shutdown {
                return;
            }
        }
        let Ok(mut listener) = Listener::bind(endpoint) else {
            return;
        };
        state.set_listening(true);
        loop {
            let conn = listener.accept();
            {
                let s = state.lock();
                if s.shutdown {
                    return;
                }
                if s.stopped {
                    break;
                }
            }
            if let Ok(mut conn) = conn {
                let state = Arc::clone(state);
                thread::spawn(move || serve(&state, &mut conn));
            }
        }
        drop(listener);
        state.set_listening(false);
    }
}

/// Unblocks a server thread waiting in `accept` (the connection carries no request).
pub(super) fn wake(endpoint: &Path) {
    #[cfg(unix)]
    let _ = std::os::unix::net::UnixStream::connect(endpoint);
    #[cfg(windows)]
    let _ = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(endpoint);
}

trait Conn {
    /// One line without `\n`; bytes after it are dropped.
    fn read_line(&mut self, buf: &mut Vec<u8>) -> io::Result<()>;
    fn write(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Ends the connection once the client has what was written.
    fn close(&mut self);
}

#[cfg(unix)]
struct Listener {
    inner: std::os::unix::net::UnixListener,
    path: PathBuf,
}

#[cfg(unix)]
impl Listener {
    fn bind(path: &Path) -> io::Result<Listener> {
        let _ = std::fs::remove_file(path);
        Ok(Listener {
            inner: std::os::unix::net::UnixListener::bind(path)?,
            path: path.to_path_buf(),
        })
    }

    fn accept(&mut self) -> io::Result<std::os::unix::net::UnixStream> {
        let (stream, _) = self.inner.accept()?;
        // A client that never sends cannot hold the thread.
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        Ok(stream)
    }
}

/// Stopped means refused: the socket file goes with the listener.
#[cfg(unix)]
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
impl Conn for std::os::unix::net::UnixStream {
    fn read_line(&mut self, buf: &mut Vec<u8>) -> io::Result<()> {
        use std::io::Read;
        let mut chunk = [0u8; 4096];
        loop {
            let n = self.read(&mut chunk)?;
            let got = chunk.get(..n).unwrap_or_default();
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if let Some(i) = got.iter().position(|&b| b == b'\n') {
                buf.extend_from_slice(got.get(..i).unwrap_or_default());
                return Ok(());
            }
            buf.extend_from_slice(got);
            if buf.len() > 1 << 20 {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        io::Write::write_all(self, bytes)
    }

    fn close(&mut self) {
        let _ = self.shutdown(std::net::Shutdown::Both);
    }
}

/// Keeps one idle pipe instance ahead, so a client never finds the name missing while running.
#[cfg(windows)]
struct Listener {
    name: Box<[u16]>,
    next: super::pipe_server::PipeServer,
}

#[cfg(windows)]
impl Listener {
    fn bind(path: &Path) -> io::Result<Listener> {
        use std::os::windows::ffi::OsStrExt;
        let name: Box<[u16]> = path.as_os_str().encode_wide().chain([0]).collect();
        let next = super::pipe_server::PipeServer::new(&name)?;
        Ok(Listener { name, next })
    }

    fn accept(&mut self) -> io::Result<super::pipe_server::PipeServer> {
        let accepted = self.next.accept();
        let fresh = super::pipe_server::PipeServer::new(&self.name)?;
        let conn = std::mem::replace(&mut self.next, fresh);
        accepted.map(|()| conn)
    }
}

#[cfg(windows)]
impl Conn for super::pipe_server::PipeServer {
    fn read_line(&mut self, buf: &mut Vec<u8>) -> io::Result<()> {
        super::pipe_server::PipeServer::read_line(self, buf)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        super::pipe_server::PipeServer::write(self, bytes)
    }

    fn close(&mut self) {
        let _ = self.disconnect();
    }
}

fn serve(state: &State, conn: &mut dyn Conn) {
    let mut line = Vec::new();
    if conn.read_line(&mut line).is_ok() {
        let (delay, out) = answer(state, &line);
        thread::sleep(delay);
        let _ = conn.write(&out);
    }
    conn.close();
}

struct Request<'a> {
    /// Raw JSON value, echoed as is.
    id: &'a [u8],
    /// Escaped string contents.
    token: &'a [u8],
    method: Box<str>,
    /// Raw JSON value.
    params: &'a [u8],
}

/// Contents of a JSON string value span (quotes included), still escaped.
fn inner(value: &[u8]) -> Option<&[u8]> {
    match value {
        [b'"', inner @ .., b'"'] => Some(inner),
        _ => None,
    }
}

fn parse(line: &[u8]) -> Option<Request<'_>> {
    let mut sc = Scanner::new(line).ok()?;
    if sc.next_token().ok()? != Some(Token::ObjStart) {
        return None;
    }
    let (mut id, mut token, mut method, mut params) = (None, None, None, None);
    while let Some(key) = sc.next_key().ok()? {
        let value = Some(sc.skip_value().ok()?.bytes(line));
        match key.bytes(line) {
            b"id" => id = value,
            b"authToken" => token = value,
            b"method" => method = value,
            b"params" => params = value,
            _ => {}
        }
    }
    sc.finish().ok()?;
    Some(Request {
        id: id?,
        token: inner(token?)?,
        method: unescape(inner(method?)?).ok()?,
        params: params.unwrap_or(b"{}"),
    })
}

/// `s` as a JSON string literal (ids, versions, paths: only `\` and `"` need escaping).
pub(super) fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

struct Envelope<'a> {
    id: &'a [u8],
    runtime_id: &'a str,
}

impl Envelope<'_> {
    fn ok(&self, result: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(result.len() + 128);
        out.extend_from_slice(b"{\"id\":");
        out.extend_from_slice(self.id);
        out.extend_from_slice(b",\"ok\":true,\"result\":");
        out.extend_from_slice(result);
        self.meta(&mut out);
        out
    }

    fn error(&self, code: &str, message: &str) -> Vec<u8> {
        let mut out = b"{\"id\":".to_vec();
        out.extend_from_slice(self.id);
        let error = format!(
            ",\"ok\":false,\"error\":{{\"code\":{},\"message\":{}}}",
            json_str(code),
            json_str(message)
        );
        out.extend_from_slice(error.as_bytes());
        self.meta(&mut out);
        out
    }

    fn meta(&self, out: &mut Vec<u8>) {
        let meta = format!(
            ",\"_meta\":{{\"runtimeId\":{}}}}}\n",
            json_str(self.runtime_id)
        );
        out.extend_from_slice(meta.as_bytes());
    }
}

/// The delay before writing and the bytes to write for one request line.
fn answer(state: &State, line: &[u8]) -> (Duration, Vec<u8>) {
    let none = Duration::ZERO;
    let Some(req) = parse(line) else {
        let env = Envelope {
            id: b"null",
            runtime_id: &state.lock().runtime_id,
        };
        return (
            none,
            env.error("invalid_request", "fake: unparsable request"),
        );
    };
    let mut s = state.lock();
    s.calls.push((req.method.clone(), req.params.into()));
    let runtime_id = s.runtime_id.clone();
    let env = Envelope {
        id: req.id,
        runtime_id: &runtime_id,
    };
    if s.reject_token || req.token != s.token.as_bytes() {
        return (none, env.error("unauthorized", "fake: auth token rejected"));
    }
    if *req.method == *crate::FOCUS {
        let code = s.focus_error.take();
        let delay = s.focus_delay.take().unwrap_or(none);
        let list = default_fixture(&s.fixtures, Method::TerminalList, b"{}");
        drop(s);
        return (delay, focus(&env, code, &list, req.params));
    }
    let method = Method::from_name(&req.method)
        .ok()
        .filter(|m| m.socket_name().is_some());
    let Some(method) = method else {
        return (none, env.error("method_not_found", "fake: unknown method"));
    };
    let script = s.scripts.get_mut(&method).and_then(VecDeque::pop_front);
    let fixtures = s.fixtures.clone();
    let app_version = s.app_version.clone();
    drop(s);
    let reply = |env: &Envelope<'_>, path: &Path| match std::fs::read(path) {
        Err(e) => env.error("fake_fixture_missing", &format!("{}: {e}", path.display())),
        Ok(mut result) => {
            // Raw newlines cannot occur inside JSON strings: removing them keeps the value.
            result.retain(|b| !matches!(b, b'\n' | b'\r'));
            match method {
                Method::TerminalShow => match show(&result, req.params) {
                    Some(one) => env.ok(one),
                    None => env.error("terminal_handle_stale", "fake: no fixture for handle"),
                },
                Method::StatusGet => {
                    let result = patch(&result, b"runtimeId", &runtime_id);
                    match &app_version {
                        Some(v) => env.ok(&patch(&result, b"appVersion", v)),
                        None => env.ok(&result),
                    }
                }
                _ => env.ok(&result),
            }
        }
    };
    let default = default_fixture(&fixtures, method, req.params);
    match script {
        None => (none, reply(&env, &default)),
        Some(Script::Fixture(path)) => (none, reply(&env, &fixtures.join(path))),
        Some(Script::Bytes(mut raw)) => {
            raw.push(b'\n');
            (none, raw)
        }
        Some(Script::Error { code, message }) => (none, env.error(&code, &message)),
        Some(Script::Delay(ms)) => (Duration::from_millis(ms), reply(&env, &default)),
        Some(Script::Keepalives(n)) => {
            let mut out = b"{\"_keepalive\":true}\n".repeat(n as usize);
            out.extend_from_slice(&reply(&env, &default));
            (none, out)
        }
        Some(Script::CloseMid) => {
            let mut out = reply(&env, &default);
            out.truncate(out.len() / 2);
            (none, out)
        }
        Some(Script::WrongId) => {
            let wrong = Envelope {
                id: b"\"wrong-id\"",
                runtime_id: &runtime_id,
            };
            (none, reply(&wrong, &default))
        }
        Some(Script::Runtime(id)) => {
            let other = Envelope {
                id: req.id,
                runtime_id: &id,
            };
            (none, reply(&other, &default))
        }
        Some(Script::NotJson) => (none, b"fake: this is not json\n".to_vec()),
    }
}

/// Ok `{}` when the `terminal` param is a handle string in the `terminal.list` fixture.
fn focus(env: &Envelope<'_>, code: Option<String>, list: &Path, params: &[u8]) -> Vec<u8> {
    if let Some(code) = code {
        return env.error(&code, "fake: scripted focus error");
    }
    let listed = param(params, b"terminal").is_some_and(|h| {
        let quoted = [&b"\""[..], h, b"\""].concat();
        std::fs::read(list).is_ok_and(|l| l.windows(quoted.len()).any(|w| w == quoted))
    });
    if listed {
        env.ok(b"{}")
    } else {
        env.error("terminal_not_found", "fake: no listed terminal for handle")
    }
}

/// Synthetic catalog fixtures (C13), the default when `fixtures` has no file for a catalog method.
const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/orca/catalog"
);

/// `<fixtures>/<method>.json`; catalog methods fall back to `installed.json` and
/// `models-<agent>.json` (the `agent` param) in `CATALOG`.
fn default_fixture(fixtures: &Path, method: Method, params: &[u8]) -> PathBuf {
    let own = fixtures.join(format!("{}.json", method.name()));
    // The `workerList` recent and retained reads answer from `<method>.recent.json` and
    // `<method>.retained.json` when present.
    let recent = fixtures.join(format!("{}.recent.json", method.name()));
    let retained = fixtures.join(format!("{}.retained.json", method.name()));
    let catalog = Path::new(CATALOG);
    match method {
        Method::WorkerList if params == crate::method::WORKER_RECENT_PARAMS && recent.exists() => {
            recent
        }
        Method::WorkerList
            if params == crate::method::WORKER_RETAINED_PARAMS && retained.exists() =>
        {
            retained
        }
        _ if own.exists() => own,
        Method::AgentsInstalled => catalog.join("installed.json"),
        Method::ModelCatalog => {
            let agent = param(params, b"agent").unwrap_or_default();
            catalog.join(format!("models-{}.json", String::from_utf8_lossy(agent)))
        }
        _ => own,
    }
}

/// Inner bytes of the top-level string param `key`.
fn param<'a>(params: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut sc = Scanner::new(params).ok()?;
    if sc.next_token().ok()? != Some(Token::ObjStart) {
        return None;
    }
    while let Some(k) = sc.next_key().ok()? {
        let v = sc.skip_value().ok()?;
        if k.bytes(params) == key {
            return inner(v.bytes(params));
        }
    }
    None
}

/// `terminal.show` fixture is `{handle: result}`: the entry named by any string in `params`.
fn show<'a>(fixture: &'a [u8], params: &[u8]) -> Option<&'a [u8]> {
    let mut wanted = Vec::new();
    let mut sc = Scanner::new(params).ok()?;
    if sc.next_token().ok()? != Some(Token::ObjStart) {
        return None;
    }
    while sc.next_key().ok()?.is_some() {
        if let Some(s) = inner(sc.skip_value().ok()?.bytes(params)) {
            wanted.push(s);
        }
    }
    let mut sc = Scanner::new(fixture).ok()?;
    if sc.next_token().ok()? != Some(Token::ObjStart) {
        return None;
    }
    while let Some(key) = sc.next_key().ok()? {
        let value = sc.skip_value().ok()?;
        if wanted.contains(&key.bytes(fixture)) {
            return Some(value.bytes(fixture));
        }
    }
    None
}

/// `result` with top-level `key`'s value replaced by the string `value` (unchanged if absent).
fn patch(result: &[u8], key: &[u8], value: &str) -> Vec<u8> {
    let found = (|| {
        let mut sc = Scanner::new(result).ok()?;
        if sc.next_token().ok()? != Some(Token::ObjStart) {
            return None;
        }
        while let Some(k) = sc.next_key().ok()? {
            let v = sc.skip_value().ok()?;
            if k.bytes(result) == key {
                return Some(v);
            }
        }
        None
    })();
    let Some(v) = found else {
        return result.to_vec();
    };
    let mut out = result.get(..v.start as usize).unwrap_or_default().to_vec();
    out.extend_from_slice(json_str(value).as_bytes());
    out.extend_from_slice(result.get(v.end as usize..).unwrap_or_default());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_replaces_top_level_key_only() {
        let src = br#"{"a":{"appVersion":"x"},"appVersion":"1.4.259","b":1}"#;
        assert_eq!(
            patch(src, b"appVersion", "9.9.9"),
            br#"{"a":{"appVersion":"x"},"appVersion":"9.9.9","b":1}"#
        );
        assert_eq!(patch(br#"{"b":1}"#, b"appVersion", "9"), br#"{"b":1}"#);
    }

    #[test]
    fn parse_request() {
        let line = br#"{"id":"p7","authToken":"t\"k","method":"terminal.list","params":{"a":1}}"#;
        let req = parse(line).unwrap();
        assert_eq!(req.id, br#""p7""#);
        assert_eq!(req.token, br#"t\"k"#);
        assert_eq!(&*req.method, "terminal.list");
        assert_eq!(req.params, br#"{"a":1}"#);
        assert!(parse(b"{\"id\":1}").is_none());
    }
}
