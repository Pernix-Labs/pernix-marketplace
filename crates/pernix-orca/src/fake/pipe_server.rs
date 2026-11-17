//! Synchronous named-pipe server primitive for the fake and transport tests.
//! A thread blocked in `accept` is stopped by connecting a dummy client to the pipe.
// Win32 pipe calls need FFI; every `unsafe` block states its invariant in a `// SAFETY:` comment.
#![allow(unsafe_code)]

use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    FlushFileBuffers, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

/// One `CreateNamedPipeW` instance (byte mode, default DACL).
pub struct PipeServer {
    handle: HANDLE,
}

// SAFETY: a pipe handle is a kernel object usable from any thread.
unsafe impl Send for PipeServer {}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

impl PipeServer {
    /// `name` is NUL-terminated UTF-16.
    pub fn new(name: &[u16]) -> io::Result<PipeServer> {
        if name.last() != Some(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: `name` is NUL-terminated (checked above); null security attributes = default DACL.
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                64 << 10,
                64 << 10,
                0,
                null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(PipeServer { handle })
    }

    /// Blocks until a client connects.
    pub fn accept(&mut self) -> io::Result<()> {
        // SAFETY: `self.handle` is the open, synchronous pipe; null = no overlapped I/O.
        if unsafe { ConnectNamedPipe(self.handle, null_mut()) } != 0 {
            return Ok(());
        }
        // SAFETY: no preconditions; reads this thread's last error.
        match unsafe { GetLastError() } {
            ERROR_PIPE_CONNECTED => Ok(()), // the client connected before the call
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Reads one line (without `\n`) into `buf`. Bytes after the `\n` are dropped.
    pub fn read_line(&mut self, buf: &mut Vec<u8>) -> io::Result<()> {
        buf.clear();
        let mut chunk = [0u8; 4096];
        loop {
            let mut n = 0u32;
            // SAFETY: `self.handle` is open; `chunk` holds `len` writable bytes for this
            // synchronous read; `n` is a valid out pointer.
            check(unsafe {
                ReadFile(
                    self.handle,
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    &raw mut n,
                    null_mut(),
                )
            })?;
            let got = chunk.get(..n as usize).unwrap_or_default();
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if let Some(i) = got.iter().position(|&b| b == b'\n') {
                buf.extend_from_slice(got.get(..i).unwrap_or_default());
                return Ok(());
            }
            buf.extend_from_slice(got);
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut rest = bytes;
        while !rest.is_empty() {
            let len = u32::try_from(rest.len()).unwrap_or(u32::MAX);
            let mut n = 0u32;
            // SAFETY: `self.handle` is open; `rest` holds `len` readable bytes for this
            // synchronous write; `n` is a valid out pointer.
            check(unsafe { WriteFile(self.handle, rest.as_ptr(), len, &raw mut n, null_mut()) })?;
            rest = rest.get(n as usize..).unwrap_or_default();
        }
        Ok(())
    }

    /// Waits until the client read what was written (or left), then drops the client.
    pub fn disconnect(&mut self) -> io::Result<()> {
        // SAFETY: `self.handle` is open. A flush error means the client already closed.
        unsafe { FlushFileBuffers(self.handle) };
        // SAFETY: `self.handle` is open.
        check(unsafe { DisconnectNamedPipe(self.handle) })
    }
}

impl Drop for PipeServer {
    fn drop(&mut self) {
        // SAFETY: `self.handle` is open and owned by this value only.
        unsafe { CloseHandle(self.handle) };
    }
}
