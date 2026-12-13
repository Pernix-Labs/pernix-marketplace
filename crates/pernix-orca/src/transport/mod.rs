//! One request line out, one response line in, with a deadline (DD4, DD6).

use std::io;
use std::ops::Range;
use std::time::{Duration, Instant};

use crate::discovery::Endpoint;

#[cfg(windows)]
mod pipe;
#[cfg(unix)]
mod unix;

/// Response line cap (R2.6).
pub const MAX_LINE: usize = 16 << 20;
/// Response buffer capacity at start and after `TooLarge` (DD4).
pub const INITIAL_BUF: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportError {
    Connect(io::ErrorKind),
    Timeout,
    TooLarge,
    /// Stream ended before a full line.
    Eof,
}

/// Connects to `endpoint`, writes `request` (one line, `\n` included), reads lines into `buf`
/// until one is not a keepalive, by `deadline`. Returns that line's range in `buf` (no `\n`).
/// `buf` is used as raw storage: its length grows to its capacity once and stays there.
pub fn exchange(
    endpoint: &Endpoint,
    request: &[u8],
    buf: &mut Vec<u8>,
    deadline: Instant,
    is_keepalive: &dyn Fn(&[u8]) -> bool,
) -> Result<Range<usize>, TransportError> {
    match endpoint {
        #[cfg(unix)]
        Endpoint::Unix(socket) => unix::exchange(socket, request, buf, deadline, is_keepalive),
        #[cfg(windows)]
        Endpoint::Pipe(name) => pipe::exchange(name, request, buf, deadline, is_keepalive),
        #[allow(unreachable_patterns)] // the other platform's endpoint
        _ => Err(TransportError::Connect(io::ErrorKind::Unsupported)),
    }
}

/// Time left before `deadline`, or `Timeout`.
fn remaining(deadline: Instant) -> Result<Duration, TransportError> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or(TransportError::Timeout)
}

/// Reads lines with `read` into `buf` until one is not a keepalive. `read` fills a slice and
/// returns the byte count, 0 at end of stream. Keepalives are dropped by compaction
/// (`copy_within`) only when the buffer is full; it doubles up to `MAX_LINE` (DD4).
fn read_line(
    buf: &mut Vec<u8>,
    is_keepalive: &dyn Fn(&[u8]) -> bool,
    mut read: impl FnMut(&mut [u8]) -> Result<usize, TransportError>,
) -> Result<Range<usize>, TransportError> {
    // Once per buffer (re)allocation: the reads below need initialized bytes.
    let size = buf.capacity().clamp(4096, MAX_LINE);
    if buf.len() < size {
        buf.resize(size, 0);
    }
    // Line start, bytes read, bytes searched for `\n`.
    let (mut start, mut filled, mut scanned) = (0, 0, 0);
    loop {
        let unscanned = buf.get(scanned..filled).unwrap_or_default();
        if let Some(i) = unscanned.iter().position(|&b| b == b'\n') {
            let end = scanned + i;
            if !is_keepalive(buf.get(start..end).unwrap_or_default()) {
                return Ok(start..end);
            }
            (start, scanned) = (end + 1, end + 1);
            continue;
        }
        scanned = filled;
        if filled == buf.len() {
            if start > 0 {
                buf.copy_within(start..filled, 0);
                (filled, scanned, start) = (filled - start, filled - start, 0);
            } else if buf.len() >= MAX_LINE {
                buf.clear();
                buf.shrink_to(INITIAL_BUF);
                return Err(TransportError::TooLarge);
            } else {
                buf.resize((buf.len() * 2).min(MAX_LINE), 0);
            }
        }
        match read(buf.get_mut(filled..).unwrap_or_default())? {
            0 => return Err(TransportError::Eof),
            n => filled += n,
        }
    }
}

#[cfg(all(test, any(unix, all(windows, feature = "fake"))))]
mod tests {
    use super::*;
    use crate::discovery::tests::Scratch;
    use std::thread::{self, JoinHandle};

    const KEEPALIVE: &[u8] = br#"{"_keepalive":true}"#;

    fn keepalive(line: &[u8]) -> bool {
        line == KEEPALIVE
    }

    type Reply = Box<dyn FnOnce(&mut dyn FnMut(&[u8])) + Send>;

    /// Serves one connection: reads the request line, runs `reply` with a writer, closes.
    /// Returns the endpoint and the request line received (without `\n`).
    #[cfg(unix)]
    fn serve(dir: &Scratch, reply: Reply) -> (Endpoint, JoinHandle<Vec<u8>>) {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;
        let path = dir.path().join("s.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut request = Vec::new();
            reader.read_until(b'\n', &mut request).unwrap();
            let mut stream = reader.into_inner();
            reply(&mut |bytes| {
                let _ = stream.write_all(bytes);
            });
            request.pop();
            request
        });
        (Endpoint::Unix(path), server)
    }

    #[cfg(windows)]
    fn serve(_dir: &Scratch, reply: Reply) -> (Endpoint, JoinHandle<Vec<u8>>) {
        use crate::fake::pipe_server::PipeServer;
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let name = format!(r"\\.\pipe\pernix-orca-test-{}-{n}", std::process::id());
        let name: Box<[u16]> = name.encode_utf16().chain([0]).collect();
        let mut pipe = PipeServer::new(&name).unwrap();
        let server = thread::spawn(move || {
            pipe.accept().unwrap();
            let mut request = Vec::new();
            pipe.read_line(&mut request).unwrap();
            reply(&mut |bytes| {
                let _ = pipe.write(bytes);
            });
            let _ = pipe.disconnect();
            request
        });
        (Endpoint::Pipe(name), server)
    }

    fn call(
        endpoint: &Endpoint,
        buf: &mut Vec<u8>,
        ms: u64,
    ) -> Result<Range<usize>, TransportError> {
        let deadline = Instant::now() + Duration::from_millis(ms);
        exchange(endpoint, b"{\"id\":\"p1\"}\n", buf, deadline, &keepalive)
    }

    #[test]
    fn keepalives_and_multi_chunk_line() {
        let dir = Scratch::new("tr");
        let (endpoint, server) = serve(
            &dir,
            Box::new(|w| {
                // Over 4 KiB of keepalives forces compaction in the small buffer below.
                for _ in 0..300 {
                    w(KEEPALIVE);
                    w(b"\n");
                }
                w(br#"{"id":"p1","#);
                thread::sleep(Duration::from_millis(30));
                w(br#""ok":true}"#);
                w(b"\n{\"trailing\":1}\n");
            }),
        );
        let mut buf = Vec::with_capacity(4096);
        let line = call(&endpoint, &mut buf, 5000).unwrap();
        assert_eq!(&buf[line], br#"{"id":"p1","ok":true}"#);
        assert_eq!(buf.capacity(), 4096, "compaction, not growth");
        assert_eq!(server.join().unwrap(), br#"{"id":"p1"}"#);
    }

    #[test]
    fn line_longer_than_buffer_grows_it() {
        let body = vec![b'x'; 10_000];
        let sent = body.clone();
        let dir = Scratch::new("tr");
        let (endpoint, server) = serve(
            &dir,
            Box::new(move |w| {
                w(&sent);
                w(b"\n");
            }),
        );
        let mut buf = Vec::with_capacity(4096);
        let line = call(&endpoint, &mut buf, 5000).unwrap();
        assert_eq!(&buf[line], &body[..]);
        server.join().unwrap();
    }

    #[test]
    fn timeout() {
        let dir = Scratch::new("tr");
        let (endpoint, server) = serve(
            &dir,
            Box::new(|w| {
                w(KEEPALIVE);
                w(b"\n");
                thread::sleep(Duration::from_millis(600));
            }),
        );
        let start = Instant::now();
        assert_eq!(
            call(&endpoint, &mut Vec::new(), 150),
            Err(TransportError::Timeout)
        );
        assert!(start.elapsed() < Duration::from_millis(500));
        server.join().unwrap();
    }

    #[test]
    fn close_mid_line() {
        let dir = Scratch::new("tr");
        let (endpoint, server) = serve(&dir, Box::new(|w| w(br#"{"id":"p1","ok""#)));
        assert_eq!(
            call(&endpoint, &mut Vec::new(), 5000),
            Err(TransportError::Eof)
        );
        server.join().unwrap();
    }

    #[test]
    fn cap_is_too_large_and_shrinks() {
        let dir = Scratch::new("tr");
        let (endpoint, server) = serve(
            &dir,
            Box::new(|w| {
                let chunk = vec![b'x'; 1 << 20];
                for _ in 0..=MAX_LINE >> 20 {
                    w(&chunk);
                }
            }),
        );
        let mut buf = Vec::with_capacity(INITIAL_BUF);
        assert_eq!(
            call(&endpoint, &mut buf, 20_000),
            Err(TransportError::TooLarge)
        );
        assert!(buf.capacity() <= INITIAL_BUF, "{}", buf.capacity());
        drop(server.join());
    }

    #[cfg(unix)]
    #[test]
    fn connect_refused() {
        let dir = Scratch::new("tr");
        let path = dir.path().join("none.sock");
        let got = call(&Endpoint::Unix(path), &mut Vec::new(), 1000);
        assert!(matches!(got, Err(TransportError::Connect(_))), "{got:?}");
    }
}
