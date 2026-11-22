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
    pub len: u64,
    pub json: bool,
}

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
    let mut buf = [0u8; 1024];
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
    let (mut len, mut json) = (None, false);
    for line in lines.filter(|l| !l.is_empty()) {
        let (name, value) = line.split_once(':').ok_or(Local::Internal)?;
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            len = Some(value.parse::<u64>().map_err(|_| Local::Internal)?);
        } else if name.eq_ignore_ascii_case("content-type") {
            json = value
                .split(';')
                .next()
                .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"));
        }
    }
    Ok(Head {
        status,
        len: len.ok_or(Local::Internal)?,
        json,
    })
}

/// Exactly `head.len` bytes into one presized `Vec`.
pub fn read_body(conn: &mut Conn, head: &Head) -> Result<Vec<u8>, Local> {
    if head.len > BODY_MAX {
        return Err(Local::Internal);
    }
    let len = usize::try_from(head.len).map_err(|_| Local::Internal)?;
    let mut body = vec![0u8; len];
    conn.read_exact(&mut body).map_err(|_| Local::Unreachable)?;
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
        .get_mut(..usize::try_from(head.len).map_err(|_| Local::Internal)?)
        .ok_or(Local::Internal)?;
    conn.read_exact(body).map_err(|_| Local::Unreachable)?;
    let h: Health<'_> = serde_json::from_slice(body).map_err(|_| Local::Internal)?;
    if h.app != "pernix" || h.protocol != PROTOCOL {
        let _ = writeln!(
            err,
            "protocol mismatch: pernix {PROTOCOL}, pernixd {}",
            h.protocol
        );
        return Err(Local::Protocol);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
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
                len: 17,
                json: true
            }
        );
        let h =
            parse_head(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\ncontent-type: image/png\r\n\r\n")
                .unwrap();
        assert_eq!((h.status, h.len, h.json), (200, 0, false));
        for bad in [
            &b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\r\n"[..],
            b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n",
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
}
