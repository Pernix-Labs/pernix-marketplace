//! Hand-written HTTP/1.1 client over `Conn` (DC1, DC4).

use std::fs::File;
use std::io::{self, Cursor, Read, Write};

use pernix_model::wire::Health;

use crate::conn::{Conn, PROTOCOL};
use crate::exit::Local;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    const fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

/// Request headers beyond `Host`, `Content-Length`, `Content-Type`. `Debug` redacts the token (R1.2).
#[derive(Clone, Copy, Default)]
pub struct Headers<'a> {
    pub token: &'a [u8],
    pub terminal: Option<&'a str>,
    pub agent: Option<&'a str>,
    pub key: Option<&'a str>,
}

impl std::fmt::Debug for Headers<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Headers")
            .field("token", &"<redacted>")
            .field("terminal", &self.terminal)
            .field("agent", &self.agent)
            .field("key", &self.key)
            .finish()
    }
}

#[derive(Debug)]
pub enum Body<'a> {
    Empty,
    Json(&'a [u8]),
    /// File, its length, its media type (`Content-Type` of the uploads route).
    File(&'a mut File, u64, &'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub status: u16,
    /// `Content-Length`; `None` = `Transfer-Encoding: chunked` (read through [`Chunked`]).
    pub len: Option<u64>,
    pub json: bool,
}

/// First `Pernix-Paused` header of this process; `run` writes it to stderr once (pause-agents C6).
pub static PAUSED: std::sync::OnceLock<Box<str>> = std::sync::OnceLock::new();

/// Largest body `read_body` accepts: the biggest download (`IMAGE_MAX`) is above the 1 MiB JSON cap.
const BODY_MAX: u64 = pernix_model::IMAGE_MAX;

/// Request head bytes into `buf` (stack); too long -> `Internal`.
pub fn write_head<'b>(
    buf: &'b mut [u8],
    method: Method,
    path: &str,
    headers: &Headers<'_>,
    body: &Body<'_>,
) -> Result<&'b [u8], Local> {
    let mut c = Cursor::new(&mut *buf);
    head_into(&mut c, method, path, headers, body).map_err(|_| Local::Internal)?;
    let n = usize::try_from(c.position()).map_err(|_| Local::Internal)?;
    Ok(&buf[..n])
}

fn head_into(
    c: &mut Cursor<&mut [u8]>,
    method: Method,
    path: &str,
    h: &Headers<'_>,
    body: &Body<'_>,
) -> io::Result<()> {
    write!(
        c,
        "{} {path} HTTP/1.1\r\nHost: pernixd\r\n",
        method.as_str()
    )?;
    c.write_all(b"X-Pernix-Token: ")?;
    c.write_all(h.token)?;
    c.write_all(b"\r\n")?;
    for (name, v) in [
        ("X-Pernix-Terminal", h.terminal),
        ("X-Pernix-Agent", h.agent),
        ("Idempotency-Key", h.key),
    ] {
        if let Some(v) = v {
            write!(c, "{name}: {v}\r\n")?;
        }
    }
    match body {
        Body::Empty => {}
        Body::Json(b) => write!(
            c,
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        )?,
        Body::File(_, len, media) => {
            write!(c, "Content-Type: {media}\r\nContent-Length: {len}\r\n")?;
        }
    }
    c.write_all(b"\r\n")
}

/// Refusal of a write from an expert terminal (experts D9), printed before any request is sent.
pub(crate) const EXPERT_RUN_REFUSED: &str =
    "An expert can't change the board. Read commands still work.";

/// POST routes an expert may call: they change no board state. Render is pure, read-now asks
/// pernixd to read Orca, watch acks journal the caller's own watch cursor.
const EXPERT_RUN_READS: [(&str, &str); 3] = [
    crate::forms::RENDER,
    crate::forms::READ_NOW,
    crate::forms::ACKS,
];

/// `Env::pernix_expert_run` of this process, set once by `run`.
static EXPERT_RUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Called by `run` with `Env::pernix_expert_run`: the transport refuses writes from then on.
pub(crate) fn set_expert_run(on: bool) {
    EXPERT_RUN.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Every write method is refused while `PERNIX_EXPERT_RUN` is set, except the listed reads.
fn expert_run_refuses(method: Method, path: &str) -> bool {
    if method == Method::Get || !EXPERT_RUN.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let bare = path.split('?').next().unwrap_or(path);
    !EXPERT_RUN_READS
        .iter()
        .any(|&(m, p)| m == method.as_str() && p == bare)
}

/// Writes one request, parses the response head from a 4 KiB stack buffer. A daemon may answer
/// and close before reading the body (a refused upload): on a write error its answer, when one
/// parses, wins over `Unreachable`.
pub fn request(
    conn: &mut Conn,
    method: Method,
    path: &str,
    headers: &Headers<'_>,
    body: Body<'_>,
) -> Result<Head, Local> {
    // The refusal text is printed by `conn::lost`.
    if expert_run_refuses(method, path) {
        return Err(Local::ExpertRun);
    }
    // 4 KiB: a `pernix watch` arm path carries up to 64 `item`/`thread` parameters.
    let mut buf = [0u8; 4096];
    let head = write_head(&mut buf, method, path, headers, &body)?;
    let sent = conn
        .write_all(head)
        .map_err(|_| Local::Unreachable)
        .and_then(|()| match body {
            Body::Empty => Ok(()),
            Body::Json(b) => conn.write_all(b).map_err(|_| Local::Unreachable),
            Body::File(f, len, _) => send_file(&mut f.take(len), len, conn),
        });
    match sent {
        Ok(()) => read_head(conn),
        Err(Local::Unreachable) => read_head(conn).map_err(|_| Local::Unreachable),
        Err(e) => Err(e),
    }
}

/// Copies exactly `len` bytes: file read errors are `Local` (5), conn write errors `Unreachable` (3).
fn send_file(f: &mut dyn Read, len: u64, conn: &mut dyn Write) -> Result<(), Local> {
    let mut buf = [0u8; 8192];
    let mut sent = 0u64;
    loop {
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Local::Local),
        };
        conn.write_all(&buf[..n]).map_err(|_| Local::Unreachable)?;
        sent += n as u64;
    }
    if sent != len {
        return Err(Local::Local); // file shrank after the size check
    }
    Ok(())
}

/// Reads until `\r\n\r\n` into `conn.buf`; the bytes after it stay buffered for `read_body`.
fn read_head(conn: &mut Conn) -> Result<Head, Local> {
    let (s, e) = (conn.start, conn.end);
    conn.buf.copy_within(s..e, 0);
    conn.start = 0;
    conn.end = e - s;
    let mut from = 0;
    loop {
        if let Some(i) = conn.buf[from..conn.end]
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
        {
            let end = from + i + 4;
            conn.start = end;
            return parse_head(&conn.buf[..end]);
        }
        if conn.end == conn.buf.len() {
            return Err(Local::Internal); // head over 4 KiB
        }
        from = conn.end.saturating_sub(3);
        if conn.fill().map_err(|_| Local::Unreachable)? == 0 {
            return Err(Local::Unreachable);
        }
    }
}

/// Status line and headers, up to and including the blank line.
pub fn parse_head(head: &[u8]) -> Result<Head, Local> {
    let text = std::str::from_utf8(head).map_err(|_| Local::Internal)?;
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.strip_prefix("HTTP/1.1 "))
        .and_then(|l| l.get(..3))
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
        .ok_or(Local::Internal)?;
    let (mut len, mut chunked, mut json) = (None, false, false);
    for line in lines.filter(|l| !l.is_empty()) {
        let (name, value) = line.split_once(':').ok_or(Local::Internal)?;
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            len = Some(value.parse::<u64>().map_err(|_| Local::Internal)?);
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            if !value.eq_ignore_ascii_case("chunked") {
                return Err(Local::Internal);
            }
            chunked = true;
        } else if name.eq_ignore_ascii_case("content-type") {
            json = value
                .split(';')
                .next()
                .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"));
        } else if name.eq_ignore_ascii_case("pernix-paused") {
            let _ = PAUSED.set(value.into());
        }
    }
    let len = match (len, chunked) {
        (Some(_), true) => return Err(Local::Internal),
        (Some(n), false) => Some(n),
        (None, true) => None,
        // 204 and 304 carry no body and need no length.
        (None, false) if matches!(status, 204 | 304) => Some(0),
        (None, false) => return Err(Local::Internal),
    };
    Ok(Head { status, len, json })
}

/// Exactly `head.len` bytes into one presized `Vec`.
pub fn read_body(conn: &mut Conn, head: &Head) -> Result<Vec<u8>, Local> {
    let len = head.len.ok_or(Local::Internal)?;
    if len > BODY_MAX {
        return Err(Local::Internal);
    }
    let len = usize::try_from(len).map_err(|_| Local::Internal)?;
    let mut body = vec![0u8; len];
    conn.read_exact(&mut body).map_err(|_| Local::Unreachable)?;
    Ok(body)
}

/// The body to its end: by `Content-Length`, or chunked when the answer streams (expert-settings D3).
pub fn read_all(conn: &mut Conn, head: &Head) -> Result<Vec<u8>, Local> {
    if head.len.is_some() {
        return read_body(conn, head);
    }
    let mut body = Vec::new();
    Chunked::new(&mut *conn)
        .take(BODY_MAX + 1)
        .read_to_end(&mut body)
        .map_err(|_| Local::Unreachable)?;
    if u64::try_from(body.len()).is_ok_and(|n| n > BODY_MAX) {
        return Err(Local::Internal);
    }
    Ok(body)
}

/// `GET /healthz` (DC3): `app == "pernix"` and `protocol == PROTOCOL`, else the R1.5 line and
/// `Protocol`. Body (≤ 256 B) read into the stack. A JSON error answer (`unavailable` while the
/// daemon drains) is returned as `Some` for the caller's error table (R14.1, R15).
pub fn healthz(
    conn: &mut Conn,
    headers: &Headers<'_>,
    err: &mut dyn Write,
) -> Result<Option<(Head, Vec<u8>)>, Local> {
    let head = request(conn, Method::Get, "/healthz", headers, Body::Empty)?;
    if head.status >= 400 && head.json {
        return Ok(Some((head, read_body(conn, &head)?)));
    }
    if head.status != 200 {
        return Err(Local::Internal);
    }
    let mut buf = [0u8; 256];
    let body = buf
        .get_mut(..usize::try_from(head.len.ok_or(Local::Internal)?).map_err(|_| Local::Internal)?)
        .ok_or(Local::Internal)?;
    conn.read_exact(body).map_err(|_| Local::Unreachable)?;
    let h: Health<'_> = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
    if let Some(line) = mismatch(h.app, h.protocol, PROTOCOL) {
        let _ = writeln!(err, "{line}");
        return Err(Local::Protocol);
    }
    Ok(None)
}

/// The R1.5 refusal line when the daemon is not pernix or speaks another protocol than `cli`.
fn mismatch(app: &str, daemon: u32, cli: u32) -> Option<String> {
    (app != "pernix" || daemon != cli)
        .then(|| format!("protocol mismatch: pernix {cli}, pernixd {daemon}"))
}

/// `Transfer-Encoding: chunked` body decoder (RFC 9112 7.1). The state survives a read error
/// (a read timeout mid size line resumes where it stopped). Extensions and trailers are skipped;
/// a bad size line is `InvalidData`; EOF before the last chunk is `UnexpectedEof`.
#[derive(Debug)]
pub struct Chunked<R> {
    inner: R,
    state: Chunk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chunk {
    /// Size line: value so far, digit count, inside an extension.
    Size(u64, u8, bool),
    /// `\r` of the size line seen; the value.
    SizeLf(u64),
    Data(u64),
    DataCr,
    DataLf,
    /// Trailer section: bytes on the current line, `\r` seen.
    Trailer(u32, bool),
    Done,
}

impl<R: Read> Chunked<R> {
    pub fn new(inner: R) -> Chunked<R> {
        Chunked {
            inner,
            state: Chunk::Size(0, 0, false),
        }
    }

    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }

    fn byte(&mut self) -> io::Result<u8> {
        let mut b = [0u8; 1];
        match self.inner.read(&mut b)? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            _ => Ok(b[0]),
        }
    }
}

fn bad_chunk() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "bad chunk")
}

impl<R: Read> Read for Chunked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            self.state = match self.state {
                Chunk::Done => return Ok(0),
                Chunk::Data(left) => {
                    let want = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
                    let n = self.inner.read(&mut buf[..want])?;
                    if n == 0 {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    let left = left - n as u64;
                    self.state = if left == 0 {
                        Chunk::DataCr
                    } else {
                        Chunk::Data(left)
                    };
                    return Ok(n);
                }
                Chunk::Size(v, digits, ext) => match self.byte()? {
                    b'\r' if digits > 0 => Chunk::SizeLf(v),
                    _ if ext => Chunk::Size(v, digits, true),
                    b';' | b' ' | b'\t' if digits > 0 => Chunk::Size(v, digits, true),
                    c => {
                        let d = (c as char).to_digit(16).ok_or_else(bad_chunk)?;
                        if digits == 16 {
                            return Err(bad_chunk());
                        }
                        Chunk::Size(v << 4 | u64::from(d), digits + 1, false)
                    }
                },
                Chunk::SizeLf(v) => match self.byte()? {
                    b'\n' if v == 0 => Chunk::Trailer(0, false),
                    b'\n' => Chunk::Data(v),
                    _ => return Err(bad_chunk()),
                },
                Chunk::DataCr => match self.byte()? {
                    b'\r' => Chunk::DataLf,
                    _ => return Err(bad_chunk()),
                },
                Chunk::DataLf => match self.byte()? {
                    b'\n' => Chunk::Size(0, 0, false),
                    _ => return Err(bad_chunk()),
                },
                Chunk::Trailer(n, cr) => match self.byte()? {
                    b'\n' if cr && n == 0 => Chunk::Done,
                    b'\n' if cr => Chunk::Trailer(0, false),
                    b'\r' => Chunk::Trailer(n, true),
                    _ => Chunk::Trailer(n.saturating_add(1), false),
                },
            };
        }
    }
}

#[cfg(test)]
mod tests {
    /// R10.1 amendment (review F2): a 4-vs-5 pair refuses in both directions with the clear line.
    #[test]
    fn protocol_4_and_5_refuse_each_other() {
        assert_eq!(
            super::mismatch("pernix", 4, 5).as_deref(),
            Some("protocol mismatch: pernix 5, pernixd 4")
        );
        assert_eq!(
            super::mismatch("pernix", 5, 4).as_deref(),
            Some("protocol mismatch: pernix 4, pernixd 5")
        );
        assert_eq!(super::mismatch("pernix", 5, 5), None);
    }

    use super::*;

    #[test]
    fn headers_debug_redacts_the_token() {
        let t = "f".repeat(64);
        let h = Headers {
            token: t.as_bytes(),
            ..Headers::default()
        };
        let d = format!("{h:?}");
        assert!(d.contains("<redacted>") && !d.contains(&t), "{d}");
    }

    #[test]
    fn head_parse() {
        let h = parse_head(
            b"HTTP/1.1 404 Not Found\r\nCONTENT-type: application/json; charset=utf-8\r\n\
              Content-LENGTH: 17\r\n\r\n",
        )
        .unwrap();
        assert_eq!(
            h,
            Head {
                status: 404,
                len: Some(17),
                json: true
            }
        );
        let h =
            parse_head(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\ncontent-type: image/png\r\n\r\n")
                .unwrap();
        assert_eq!((h.status, h.len, h.json), (200, Some(0), false));
        let h = parse_head(
            b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n",
        )
        .unwrap();
        assert_eq!((h.status, h.len, h.json), (200, None, false));
        let h = parse_head(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap();
        assert_eq!((h.status, h.len), (204, Some(0)));
        for bad in [
            &b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\r\n"[..],
            b"HTTP/1.1 200 OK\r\ntransfer-encoding: gzip\r\n\r\n",
            b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\ncontent-length: 3\r\n\r\n",
            b"HTTP/1.0 200 OK\r\ncontent-length: 1\r\n\r\n",
            b"HTTP/1.1 2x0 OK\r\ncontent-length: 1\r\n\r\n",
            b"HTTP/1.1 200 OK\r\ncontent-length: -1\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nbroken\r\ncontent-length: 1\r\n\r\n",
        ] {
            assert_eq!(
                parse_head(bad),
                Err(Local::Internal),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn send_file_splits_read_and_write_errors() {
        struct Fail;
        impl Read for Fail {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("disk"))
            }
        }
        impl Write for Fail {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let data = vec![7u8; 20_000];
        let mut out = Vec::new();
        assert_eq!(send_file(&mut &data[..], 20_000, &mut out), Ok(()));
        assert_eq!(out, data);
        assert_eq!(
            send_file(&mut &data[..], 20_000, &mut Fail),
            Err(Local::Unreachable)
        );
        assert_eq!(send_file(&mut Fail, 1, &mut Vec::new()), Err(Local::Local));
        assert_eq!(
            send_file(&mut &data[..10], 20_000, &mut Vec::new()),
            Err(Local::Local)
        );
    }

    #[test]
    fn request_golden_bytes() {
        let token = "0".repeat(64); // built at runtime: no token-shaped literal in the source
        let token_bytes = token.as_bytes();
        let mut buf = [0u8; 1024];
        let h = Headers {
            token: token_bytes,
            ..Headers::default()
        };
        let got = write_head(&mut buf, Method::Get, "/healthz", &h, &Body::Empty).unwrap();
        assert_eq!(
            got,
            [
                &b"GET /healthz HTTP/1.1\r\nHost: pernixd\r\nX-Pernix-Token: "[..],
                token_bytes,
                b"\r\n\r\n"
            ]
            .concat()
        );

        let h = Headers {
            token: token_bytes,
            terminal: Some("term_1 pane_2 wt_3"),
            agent: Some("claude opus"),
            key: Some("k-1"),
        };
        let body = br#"{"kind":"move"}"#;
        let got = write_head(
            &mut buf,
            Method::Post,
            "/api/items/it_0123456789/commands",
            &h,
            &Body::Json(body),
        )
        .unwrap();
        assert_eq!(
            got,
            [
                &b"POST /api/items/it_0123456789/commands HTTP/1.1\r\nHost: pernixd\r\nX-Pernix-Token: "[..],
                token_bytes,
                b"\r\nX-Pernix-Terminal: term_1 pane_2 wt_3\r\nX-Pernix-Agent: claude opus\r\n\
                  Idempotency-Key: k-1\r\nContent-Type: application/json\r\nContent-Length: 15\r\n\r\n",
            ]
            .concat()
        );

        let h = Headers {
            token: token_bytes,
            ..Headers::default()
        };
        let got = write_head(&mut buf, Method::Delete, "/api/session", &h, &Body::Empty).unwrap();
        assert_eq!(
            got,
            [
                &b"DELETE /api/session HTTP/1.1\r\nHost: pernixd\r\nX-Pernix-Token: "[..],
                token_bytes,
                b"\r\n\r\n"
            ]
            .concat()
        );

        let long = "x".repeat(2000);
        assert_eq!(
            write_head(&mut buf, Method::Put, &long, &h, &Body::Empty),
            Err(Local::Internal)
        );
    }

    /// Hands out `parts` one per `read`, then a `WouldBlock` once per part boundary in `stall`.
    struct Parts<'a> {
        parts: Vec<&'a [u8]>,
        at: usize,
        stall: bool,
        stalled: bool,
    }
    impl Read for Parts<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.stall && !self.stalled && self.at > 0 {
                self.stalled = true;
                return Err(io::ErrorKind::WouldBlock.into());
            }
            self.stalled = false;
            let Some(p) = self.parts.get_mut(self.at) else {
                return Ok(0);
            };
            let n = p.len().min(buf.len());
            buf[..n].copy_from_slice(&p[..n]);
            *p = &p[n..];
            if p.is_empty() {
                self.at += 1;
            }
            Ok(n)
        }
    }

    fn decode(parts: Vec<&[u8]>, stall: bool) -> io::Result<Vec<u8>> {
        let mut c = Chunked::new(Parts {
            parts,
            at: 0,
            stall,
            stalled: false,
        });
        let mut out = Vec::new();
        let mut buf = [0u8; 3];
        loop {
            match c.read(&mut buf) {
                Ok(0) => return Ok(out),
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
        }
    }

    #[test]
    fn chunked_split_chunks() {
        let whole: &[u8] = b"5\r\nhello\r\nA\r\n, chunked!\r\n0\r\n\r\n";
        assert_eq!(decode(vec![whole], false).unwrap(), b"hello, chunked!");
        // Every byte its own read, with a timeout between reads: the state survives.
        let bytes: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(decode(bytes, true).unwrap(), b"hello, chunked!");
        // A frame split across chunks reads back whole.
        let split: &[u8] = b"3\r\nev:\r\n2\r\n x\r\n0\r\n\r\n";
        assert_eq!(decode(vec![split], false).unwrap(), b"ev: x");
        // Upper-case hex.
        assert_eq!(
            decode(vec![b"A\r\n0123456789\r\n0\r\n\r\n"], false).unwrap(),
            b"0123456789"
        );
    }

    #[test]
    fn chunked_extensions_and_trailer() {
        let body: &[u8] =
            b"4;name=val\r\nwire\r\n1 ; x\r\n!\r\n0;last\r\nX-Trailer: 1\r\nY: 2\r\n\r\n";
        assert_eq!(decode(vec![body], false).unwrap(), b"wire!");
    }

    #[test]
    fn chunked_bad_size() {
        for bad in [
            &b"z\r\nabc\r\n0\r\n\r\n"[..],
            b"\r\n",
            b";x\r\n",
            b"11111111111111111\r\n",
            b"3\nabc\r\n",
            b"3\r\nabcX\r\n",
        ] {
            let e = decode(vec![bad], false).unwrap_err();
            assert_eq!(
                e.kind(),
                io::ErrorKind::InvalidData,
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        let e = decode(vec![b"5\r\nab"], false).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
        let e = decode(vec![b"5\r\nhello\r\n"], false).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
    }
}
