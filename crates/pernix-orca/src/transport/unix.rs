//! Unix socket transport (DD6): stack `sockaddr_un`, per-read timeouts from the deadline.

use std::io::{self, Read, Write};
use std::ops::Range;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Instant;

use super::{TransportError, read_line, remaining};

pub(super) fn exchange(
    socket: &Path,
    request: &[u8],
    buf: &mut Vec<u8>,
    deadline: Instant,
    is_keepalive: &dyn Fn(&[u8]) -> bool,
) -> Result<Range<usize>, TransportError> {
    let mut stream = UnixStream::connect(socket).map_err(|e| TransportError::Connect(e.kind()))?;
    // As for reads: a failed set only means the peer closed, which the write reports.
    let _ = stream.set_write_timeout(Some(remaining(deadline)?));
    stream.write_all(request).map_err(|e| match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => TransportError::Timeout,
        kind => TransportError::Connect(kind),
    })?;
    read_line(buf, is_keepalive, |dst| {
        loop {
            // macOS fails this with EINVAL once the peer closed; the read then cannot block.
            let _ = stream.set_read_timeout(Some(remaining(deadline)?));
            match stream.read(dst) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Err(TransportError::Timeout);
                }
                Err(_) => return Err(TransportError::Eof),
            }
        }
    })
}
