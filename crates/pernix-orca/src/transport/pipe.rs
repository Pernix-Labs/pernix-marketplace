//! Windows named-pipe transport: overlapped I/O with a deadline (DD6).
// Win32 pipe calls need FFI; every `unsafe` block states its invariant in a `// SAFETY:` comment.
#![allow(unsafe_code)]

use std::io;
use std::ops::Range;
use std::ptr::{null, null_mut};
use std::time::Instant;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_BUSY, GENERIC_READ, GENERIC_WRITE, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::WaitNamedPipeW;
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use super::{TransportError, read_line, remaining};

/// An owned handle, closed on drop.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `self.0` is a handle this value opened and nothing else closes.
            unsafe { CloseHandle(self.0) };
        }
    }
}

thread_local! {
    /// One manual-reset event per thread, reused by every call (DD6). Null if creation failed.
    // SAFETY: null security attributes and name are allowed; the result is checked before use.
    static EVENT: Owned = Owned(unsafe { CreateEventW(null(), 1, 0, null()) });
}

fn os_error(code: u32) -> io::ErrorKind {
    io::Error::from_raw_os_error(i32::try_from(code).unwrap_or(i32::MAX)).kind()
}

/// Milliseconds left, at least 1 and below `INFINITE`; 0 once the deadline passed.
fn remaining_ms(deadline: Instant) -> u32 {
    remaining(deadline).map_or(0, |d| {
        u32::try_from(d.as_millis())
            .unwrap_or(u32::MAX - 1)
            .clamp(1, u32::MAX - 1)
    })
}

/// `name` is the NUL-terminated UTF-16 pipe name cached at discovery.
pub(super) fn exchange(
    name: &[u16],
    request: &[u8],
    buf: &mut Vec<u8>,
    deadline: Instant,
    is_keepalive: &dyn Fn(&[u8]) -> bool,
) -> Result<Range<usize>, TransportError> {
    if name.last() != Some(&0) {
        return Err(TransportError::Connect(io::ErrorKind::InvalidInput));
    }
    let pipe = open(name, deadline)?;
    EVENT.with(|event| {
        if event.0.is_null() {
            return Err(TransportError::Connect(io::ErrorKind::Other));
        }
        write_all(request, deadline, |rest| {
            let len = u32::try_from(rest.len()).unwrap_or(u32::MAX);
            overlapped(pipe.0, event.0, deadline, |ov| {
                // SAFETY: `pipe` is open; `rest` holds `len` bytes and outlives the I/O, which
                // `overlapped` completes or cancels before returning; `ov` is valid likewise.
                unsafe { WriteFile(pipe.0, rest.as_ptr(), len, null_mut(), ov) }
            })
        })?;
        read_line(buf, is_keepalive, |dst| {
            let len = u32::try_from(dst.len()).unwrap_or(u32::MAX);
            overlapped(pipe.0, event.0, deadline, |ov| {
                // SAFETY: as for `WriteFile`: `dst` holds `len` writable bytes and outlives the
                // I/O, which `overlapped` completes or cancels before returning.
                unsafe { ReadFile(pipe.0, dst.as_mut_ptr(), len, null_mut(), ov) }
            })
            .map_err(|e| match e {
                TransportError::Timeout => TransportError::Timeout,
                // Broken pipe and other read failures: the stream ended.
                _ => TransportError::Eof,
            })
        })
    })
}

/// Writes `request` with `write` (bytes written per call). The deadline is checked on every
/// pass: a write that completes synchronously with 0 bytes never waits, so it cannot spin.
fn write_all(
    request: &[u8],
    deadline: Instant,
    mut write: impl FnMut(&[u8]) -> Result<usize, TransportError>,
) -> Result<(), TransportError> {
    let mut rest = request;
    while !rest.is_empty() {
        remaining(deadline)?;
        let n = write(rest)?;
        rest = rest.get(n..).unwrap_or_default();
    }
    Ok(())
}

/// Opens the pipe; `ERROR_PIPE_BUSY` waits once for a free instance within the deadline.
fn open(name: &[u16], deadline: Instant) -> Result<Owned, TransportError> {
    let mut waited = false;
    loop {
        // SAFETY: `name` is NUL-terminated (checked by the caller); null security attributes
        // and template handle are allowed.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            return Ok(Owned(handle));
        }
        // SAFETY: no preconditions; reads this thread's last error.
        let code = unsafe { GetLastError() };
        if code != ERROR_PIPE_BUSY || waited {
            return Err(TransportError::Connect(os_error(code)));
        }
        waited = true;
        let ms = remaining_ms(deadline);
        if ms == 0 {
            return Err(TransportError::Timeout);
        }
        // SAFETY: `name` is NUL-terminated (checked by the caller).
        unsafe { WaitNamedPipeW(name.as_ptr(), ms) };
    }
}

/// Starts one overlapped I/O with `start` and waits for it until `deadline`. On timeout the
/// I/O is cancelled and waited for, so its buffer and `OVERLAPPED` are free on every return.
fn overlapped(
    pipe: HANDLE,
    event: HANDLE,
    deadline: Instant,
    start: impl FnOnce(*mut OVERLAPPED) -> i32,
) -> Result<usize, TransportError> {
    // SAFETY: `OVERLAPPED` is a plain C struct whose documented initial state is all zeros.
    let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
    ov.hEvent = event;
    // `ReadFile`/`WriteFile` reset the manual-reset event when they start the I/O.
    if start(&raw mut ov) == 0 {
        // SAFETY: no preconditions; reads this thread's last error.
        let code = unsafe { GetLastError() };
        if code != ERROR_IO_PENDING {
            return Err(TransportError::Connect(os_error(code)));
        }
        // SAFETY: `event` is a valid event handle owned by `EVENT` for this thread.
        if unsafe { WaitForSingleObject(event, remaining_ms(deadline)) } != WAIT_OBJECT_0 {
            let mut n = 0;
            // SAFETY: `pipe` is open and `ov` is the pending I/O's struct; waiting for the
            // cancelled I/O to finish keeps `ov` and the buffer alive until the system is done.
            unsafe {
                CancelIoEx(pipe, &raw const ov);
                GetOverlappedResult(pipe, &raw const ov, &raw mut n, 1);
            }
            return Err(TransportError::Timeout);
        }
    }
    let mut n = 0u32;
    // SAFETY: the I/O completed (synchronously or signalled); `ov` belongs to it.
    if unsafe { GetOverlappedResult(pipe, &raw const ov, &raw mut n, 0) } == 0 {
        // SAFETY: no preconditions; reads this thread's last error.
        let code = unsafe { GetLastError() };
        return Err(TransportError::Connect(os_error(code)));
    }
    Ok(n as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn zero_byte_writes_stop_at_the_deadline() {
        let deadline = Instant::now() + Duration::from_millis(50);
        let r = write_all(b"{}\n", deadline, |_| Ok(0));
        assert!(matches!(r, Err(TransportError::Timeout)), "{r:?}");
    }

    #[test]
    fn partial_writes_finish() {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut sent = Vec::new();
        let r = write_all(b"abcde", deadline, |rest| {
            sent.push(rest[0]);
            Ok(1)
        });
        assert!(r.is_ok());
        assert_eq!(sent, b"abcde");
    }
}
