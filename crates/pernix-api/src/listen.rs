//! Listeners and accept loops (DE8): UI over TCP, CLI over a unix socket or named pipe.

use std::convert::Infallible;
use std::fmt;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::response::Response;
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use pernix_engine::DataDir;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;

use crate::routes::{App, Conn};

/// UI rebind period on `AddrInUse` (R5.2).
pub const REBIND_EVERY: Duration = Duration::from_secs(10);

/// Pause after a failed `accept` (fd exhaustion) so the loop does not spin.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listener {
    Ui,
    Cli,
}

/// Request extension: notified, it closes its connection (a stalled CLI watch reader, R11.5).
#[derive(Clone, Debug)]
pub struct Abort(pub Arc<tokio::sync::Notify>);

/// Per-connection facts the routes read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnInfo {
    pub listener: Listener,
    /// CLI peer pid; `None` = unknown (refused for claim-less requests).
    pub peer: Option<u32>,
}

/// The CLI socket path does not fit `sockaddr_un.sun_path`; `bind_cli` returns it inside
/// an `io::Error` of kind `InvalidInput` (downcast with `get_ref`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketPathTooLong {
    pub path: PathBuf,
    pub len: usize,
    pub max: usize,
}

impl fmt::Display for SocketPathTooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "CLI socket path is {} bytes, the OS allows {}: {}",
            self.len,
            self.max,
            self.path.display()
        )
    }
}

impl std::error::Error for SocketPathTooLong {}

/// `sun_path` bytes minus the trailing NUL.
#[cfg(target_os = "linux")]
pub const SUN_PATH_MAX: usize = 107;
#[cfg(all(unix, not(target_os = "linux")))]
pub const SUN_PATH_MAX: usize = 103;

/// The CLI listener: `run/pernixd.sock` (dir 0700, socket 0600) or the owner-only pipe.
#[derive(Debug)]
pub enum CliListener {
    #[cfg(unix)]
    Unix(tokio::net::UnixListener),
    #[cfg(windows)]
    Pipe {
        name: PathBuf,
        next: tokio::net::windows::named_pipe::NamedPipeServer,
    },
}

impl CliListener {
    /// Socket path or pipe name.
    pub fn path(&self) -> PathBuf {
        match self {
            #[cfg(unix)]
            CliListener::Unix(l) => l
                .local_addr()
                .ok()
                .and_then(|a| a.as_pathname().map(Path::to_path_buf))
                .unwrap_or_default(),
            #[cfg(windows)]
            CliListener::Pipe { name, .. } => name.clone(),
        }
    }
}

/// Makes `dir` owner-only, creating it when missing: unix mode 0700; Windows a protected
/// DACL `D:P(A;OICI;GA;;;<user SID>)` that files and dirs created inside inherit.
///
/// Call contract (R5.3, R5.4): `pernixd` calls it on the data dir right after
/// `DataDir::create` and before any secret (`cli.token`, `session.key`, `sessions`) or
/// `logins` / `repos` file is written, so every later file is owner-only from creation.
/// Existing children get the inherited ACE too (Windows propagation).
pub fn owner_only_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(windows)]
    win::owner_only_dir(dir)?;
    Ok(())
}

/// `127.0.0.1` only (R5.1), the one loopback `host_ok` and the open URL accept: any other
/// address is refused before binding.
pub fn bind_ui(addr: SocketAddr) -> io::Result<TcpListener> {
    if addr.ip() != std::net::Ipv4Addr::LOCALHOST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "UI listener binds 127.0.0.1 only",
        ));
    }
    let l = std::net::TcpListener::bind(addr)?;
    l.set_nonblocking(true)?;
    TcpListener::from_std(l)
}

/// Stale socket: connect probe; refused -> unlink and bind; accepted -> `AddrInUse` ("already running").
#[cfg(unix)]
pub fn bind_cli(data: &DataDir) -> io::Result<CliListener> {
    use std::os::unix::fs::PermissionsExt as _;

    let run = data.0.join("run");
    owner_only_dir(&run)?;
    let path = run.join("pernixd.sock");
    let len = path.as_os_str().len();
    if len > SUN_PATH_MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            SocketPathTooLong {
                path,
                len,
                max: SUN_PATH_MAX,
            },
        ));
    }
    if std::fs::symlink_metadata(&path).is_ok() {
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            return Err(already_running());
        }
        std::fs::remove_file(&path)?;
    }
    let l = tokio::net::UnixListener::bind(&path)?;
    // The 0700 parent closes the window between bind and chmod.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    Ok(CliListener::Unix(l))
}

/// Pipe `\\.\pipe\pernix-<16 hex of sha256(data dir)>`, name written to `run/pipe`;
/// owner-only DACL, remote clients rejected; a live first instance -> `AddrInUse`.
#[cfg(windows)]
pub fn bind_cli(data: &DataDir) -> io::Result<CliListener> {
    use sha2::{Digest as _, Sha256};

    let run = data.0.join("run");
    owner_only_dir(&run)?;
    let h = Sha256::digest(data.0.as_os_str().as_encoded_bytes());
    let first = u64::from_be_bytes(h[..8].try_into().unwrap_or_default());
    let name = PathBuf::from(format!(r"\\.\pipe\pernix-{first:016x}"));
    let next = win::create_pipe(&name, true).map_err(|e| {
        if e.raw_os_error() == Some(5) {
            already_running() // ERROR_ACCESS_DENIED: another first instance owns the name.
        } else {
            e
        }
    })?;
    std::fs::write(run.join("pipe"), name.as_os_str().as_encoded_bytes())?;
    Ok(CliListener::Pipe { name, next })
}

fn already_running() -> io::Error {
    io::Error::new(io::ErrorKind::AddrInUse, "pernixd already running")
}

/// Retries `bind_ui` every `REBIND_EVERY` while the address is in use.
pub async fn rebind_ui(addr: SocketAddr) -> io::Result<TcpListener> {
    rebind_every(addr, REBIND_EVERY).await
}

async fn rebind_every(addr: SocketAddr, every: Duration) -> io::Result<TcpListener> {
    loop {
        match bind_ui(addr) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                tokio::time::sleep(every).await;
            }
            r => return r,
        }
    }
}

/// Accept loop: one hyper `http1` connection per stream, router state `Conn` per connection.
pub async fn serve_ui(l: TcpListener, router: Router<Conn>, app: Arc<App>) -> io::Result<()> {
    serve_tcp(l, move |info| {
        router.clone().with_state(Conn {
            app: Arc::clone(&app),
            info,
        })
    })
    .await
}

/// Accept loop with peer pid per connection.
pub async fn serve_cli(l: CliListener, router: Router<Conn>, app: Arc<App>) -> io::Result<()> {
    serve_local(l, move |info| {
        router.clone().with_state(Conn {
            app: Arc::clone(&app),
            info,
        })
    })
    .await
}

async fn serve_tcp(l: TcpListener, make: impl Fn(ConnInfo) -> Router) -> io::Result<()> {
    loop {
        let Ok((io, _)) = l.accept().await else {
            tokio::time::sleep(ACCEPT_BACKOFF).await;
            continue;
        };
        let info = ConnInfo {
            listener: Listener::Ui,
            peer: None,
        };
        spawn_conn(io, make(info));
    }
}

#[cfg(unix)]
async fn serve_local(l: CliListener, make: impl Fn(ConnInfo) -> Router) -> io::Result<()> {
    let CliListener::Unix(l) = l;
    loop {
        let Ok((io, _)) = l.accept().await else {
            tokio::time::sleep(ACCEPT_BACKOFF).await;
            continue;
        };
        let peer = io
            .peer_cred()
            .ok()
            .and_then(|c| c.pid())
            .and_then(|p| u32::try_from(p).ok());
        let info = ConnInfo {
            listener: Listener::Cli,
            peer,
        };
        spawn_conn(io, make(info));
    }
}

#[cfg(windows)]
async fn serve_local(l: CliListener, make: impl Fn(ConnInfo) -> Router) -> io::Result<()> {
    let CliListener::Pipe { name, mut next } = l;
    loop {
        next.connect().await?;
        // A new instance before serving, so the next client never sees no listener.
        let io = std::mem::replace(&mut next, win::create_pipe(&name, false)?);
        let info = ConnInfo {
            listener: Listener::Cli,
            peer: win::client_pid(&io),
        };
        spawn_conn(io, make(info));
    }
}

fn spawn_conn<I>(io: I, router: Router)
where
    I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let abort = Arc::new(tokio::sync::Notify::new());
    let a = Arc::clone(&abort);
    let svc = hyper::service::service_fn(move |mut req: Request<Incoming>| {
        req.extensions_mut().insert(Abort(Arc::clone(&a)));
        call(&router, req)
    });
    tokio::spawn(async move {
        let conn =
            hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(io), svc);
        // A client that hangs up mid-request is not a daemon error. Abort drops the socket.
        tokio::select! {
            _ = conn => {}
            () = abort.notified() => {}
        }
    });
}

/// `Router` is always ready; the bound brings `tower::Service::call` into scope.
fn call<S>(s: &S, req: Request<Incoming>) -> S::Future
where
    S: axum::ServiceExt<Request<Incoming>, Response = Response, Error = Infallible> + Clone,
{
    s.clone().call(req)
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "Win32 DACL, SID and pipe client pid FFI (P1 lint table, as peer/windows.rs)"
)]
mod win {
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::AsRawHandle as _;
    use std::path::Path;
    use std::ptr::null_mut;

    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful `OpenProcessToken` and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// A `LocalAlloc`ed security descriptor from SDDL.
    pub(super) struct SecDesc(PSECURITY_DESCRIPTOR);

    impl Drop for SecDesc {
        fn drop(&mut self) {
            // SAFETY: allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`, freed once.
            unsafe { LocalFree(self.0) };
        }
    }

    impl SecDesc {
        fn from_sddl(sddl: &str) -> io::Result<SecDesc> {
            let w = wide(OsStr::new(sddl));
            let mut sd: PSECURITY_DESCRIPTOR = null_mut();
            // SAFETY: `w` is NUL-terminated; `sd` receives a LocalAlloc'ed descriptor.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    w.as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut sd,
                    null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(SecDesc(sd))
        }
    }

    /// The current process user's SID as `S-1-...`.
    pub(super) fn user_sid() -> io::Result<String> {
        let mut tok: HANDLE = null_mut();
        // SAFETY: pseudo handle of the current process; `tok` receives an owned handle.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut tok) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let tok = Handle(tok);
        // `TOKEN_USER` + SID (≤ 68 B): u64 buffer for alignment.
        let mut buf = [0u64; 32];
        let mut len = 0u32;
        // SAFETY: `buf` is writable for the length given and aligned for `TOKEN_USER`.
        let ok = unsafe {
            GetTokenInformation(
                tok.0,
                TokenUser,
                buf.as_mut_ptr().cast(),
                u32::try_from(size_of_val(&buf)).unwrap_or(0),
                &raw mut len,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: on success `buf` starts with a `TOKEN_USER` whose SID points inside `buf`.
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut s: *mut u16 = null_mut();
        // SAFETY: `sid` is valid while `buf` lives; `s` receives a LocalAlloc'ed string.
        if unsafe { ConvertSidToStringSidW(sid, &raw mut s) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `s` is a NUL-terminated wide string from the call above.
        let n = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
        // SAFETY: `n` u16s are readable at `s`.
        let out = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, n) });
        // SAFETY: freed once, not used after.
        unsafe { LocalFree(s.cast()) };
        Ok(out)
    }

    pub(super) fn owner_only_dir(dir: &Path) -> io::Result<()> {
        let sd = SecDesc::from_sddl(&format!("D:P(A;OICI;GA;;;{})", user_sid()?))?;
        let mut present = 0;
        let mut defaulted = 0;
        let mut dacl: *mut ACL = null_mut();
        // SAFETY: `sd.0` is a valid descriptor; `dacl` points inside it.
        let ok = unsafe {
            GetSecurityDescriptorDacl(sd.0, &raw mut present, &raw mut dacl, &raw mut defaulted)
        };
        if ok == 0 || present == 0 {
            return Err(io::Error::last_os_error());
        }
        let w = wide(dir.as_os_str());
        // SAFETY: `w` NUL-terminated; `dacl` valid while `sd` lives.
        let rc = unsafe {
            SetNamedSecurityInfoW(
                w.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                dacl,
                null_mut(),
            )
        };
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(
                i32::try_from(rc).unwrap_or(-1),
            ));
        }
        Ok(())
    }

    /// Owner-only DACL `D:P(A;;GA;;;<user SID>)`, remote clients rejected.
    pub(super) fn create_pipe(name: &Path, first: bool) -> io::Result<NamedPipeServer> {
        let sd = SecDesc::from_sddl(&format!("D:P(A;;GA;;;{})", user_sid()?))?;
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        // SAFETY: `sa` and the descriptor it points to outlive the call.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(name, (&raw mut sa).cast())
        }
    }

    pub(super) fn client_pid(p: &NamedPipeServer) -> Option<u32> {
        let mut pid = 0u32;
        // SAFETY: `p` owns a valid connected pipe handle for the call.
        let ok = unsafe { GetNamedPipeClientProcessId(p.as_raw_handle(), &raw mut pid) };
        (ok != 0 && pid != 0).then_some(pid)
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::Security::Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSidToSidW,
            GetNamedSecurityInfoW,
        };
        use windows_sys::Win32::Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, EqualSid, GetAce, GetSecurityDescriptorControl,
            LookupAccountSidW, PSID, SE_DACL_PRESENT, SE_DACL_PROTECTED,
        };

        use super::*;

        /// The DACL of `path` as SDDL (`D:...`).
        fn dacl_sddl(path: &Path) -> String {
            let w = wide(path.as_os_str());
            let mut sd: PSECURITY_DESCRIPTOR = null_mut();
            // SAFETY: out pointers valid; `sd` LocalAlloc'ed on success.
            let rc = unsafe {
                GetNamedSecurityInfoW(
                    w.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    &raw mut sd,
                )
            };
            assert_eq!(rc, 0);
            let sd = SecDesc(sd);
            let mut s: *mut u16 = null_mut();
            // SAFETY: valid descriptor; `s` LocalAlloc'ed on success.
            let ok = unsafe {
                ConvertSecurityDescriptorToStringSecurityDescriptorW(
                    sd.0,
                    SDDL_REVISION_1,
                    DACL_SECURITY_INFORMATION,
                    &raw mut s,
                    null_mut(),
                )
            };
            assert_ne!(ok, 0);
            // SAFETY: NUL-terminated wide string.
            let n = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
            // SAFETY: `n` u16s readable.
            let out = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, n) });
            // SAFETY: freed once.
            unsafe { LocalFree(s.cast()) };
            out
        }

        /// One ACE of a DACL (design D3).
        struct Ace {
            kind: u8,
            flags: u8,
            mask: u32,
            sid: String,
            is_user: bool,
            account: String,
        }

        struct Dacl {
            present: bool,
            protected: bool,
            aces: Vec<Ace>,
            sddl: String,
        }

        /// `S-1-...` of a binary SID, "?" on failure.
        fn sid_string(sid: PSID) -> String {
            let mut s: *mut u16 = null_mut();
            // SAFETY: `sid` valid for the call; `s` LocalAlloc'ed on success.
            if unsafe { ConvertSidToStringSidW(sid, &raw mut s) } == 0 {
                return "?".into();
            }
            // SAFETY: NUL-terminated wide string.
            let n = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
            // SAFETY: `n` u16s readable.
            let out = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, n) });
            // SAFETY: freed once.
            unsafe { LocalFree(s.cast()) };
            out
        }

        /// `DOMAIN\name` of a SID, "?" on failure.
        fn account(sid: PSID) -> String {
            let mut name = [0u16; 256];
            let mut dom = [0u16; 256];
            let mut nl = 256u32;
            let mut dl = 256u32;
            let mut use_ = 0;
            // SAFETY: buffers writable for the lengths given.
            let ok = unsafe {
                LookupAccountSidW(
                    std::ptr::null(),
                    sid,
                    name.as_mut_ptr(),
                    &raw mut nl,
                    dom.as_mut_ptr(),
                    &raw mut dl,
                    &raw mut use_,
                )
            };
            if ok == 0 {
                return format!("? ({})", io::Error::last_os_error());
            }
            let n = String::from_utf16_lossy(&name[..nl as usize]);
            let d = String::from_utf16_lossy(&dom[..dl as usize]);
            format!(r"{d}\{n}")
        }

        /// Binary token user SID (LocalAlloc'ed, never freed: test only).
        fn user_psid() -> PSID {
            let w = wide(OsStr::new(&user_sid().unwrap()));
            let mut sid: PSID = null_mut();
            // SAFETY: `w` NUL-terminated; `sid` LocalAlloc'ed on success.
            assert_ne!(
                unsafe { ConvertStringSidToSidW(w.as_ptr(), &raw mut sid) },
                0,
                "{}",
                io::Error::last_os_error()
            );
            sid
        }

        /// SDDL (`D:...`) of a descriptor already read.
        fn sddl_of(sd: &SecDesc) -> Result<String, String> {
            let mut s: *mut u16 = null_mut();
            // SAFETY: valid descriptor; `s` LocalAlloc'ed on success.
            let ok = unsafe {
                ConvertSecurityDescriptorToStringSecurityDescriptorW(
                    sd.0,
                    SDDL_REVISION_1,
                    DACL_SECURITY_INFORMATION,
                    &raw mut s,
                    null_mut(),
                )
            };
            if ok == 0 {
                return Err(format!("SDDL: {}", io::Error::last_os_error()));
            }
            // SAFETY: NUL-terminated wide string.
            let n = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
            // SAFETY: `n` u16s readable.
            let out = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, n) });
            // SAFETY: freed once.
            unsafe { LocalFree(s.cast()) };
            Ok(out)
        }

        /// Reads the DACL of `path` ACE by ACE (design D3); `Err` names the failed call and OS error.
        fn dacl_of(path: &Path) -> Result<Dacl, String> {
            let w = wide(path.as_os_str());
            let mut sd: PSECURITY_DESCRIPTOR = null_mut();
            let mut acl: *mut ACL = null_mut();
            // SAFETY: out pointers valid; `sd` LocalAlloc'ed on success, `acl` points inside it.
            let rc = unsafe {
                GetNamedSecurityInfoW(
                    w.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    &raw mut acl,
                    null_mut(),
                    &raw mut sd,
                )
            };
            if rc != 0 {
                return Err(format!(
                    "GetNamedSecurityInfoW: {}",
                    io::Error::from_raw_os_error(i32::try_from(rc).unwrap_or(-1))
                ));
            }
            let sd = SecDesc(sd);
            let (mut ctl, mut rev) = (0u16, 0u32);
            // SAFETY: valid descriptor.
            if unsafe { GetSecurityDescriptorControl(sd.0, &raw mut ctl, &raw mut rev) } == 0 {
                return Err(format!(
                    "GetSecurityDescriptorControl: {}",
                    io::Error::last_os_error()
                ));
            }
            let me = user_psid();
            let mut aces = Vec::new();
            // SAFETY: `acl` null or valid while `sd` lives.
            let count = if acl.is_null() {
                0
            } else {
                unsafe { (*acl).AceCount }
            };
            for i in 0..u32::from(count) {
                let mut p: *mut std::ffi::c_void = null_mut();
                // SAFETY: `i` < AceCount; `p` points inside `acl`.
                if unsafe { GetAce(acl, i, &raw mut p) } == 0 {
                    return Err(format!("GetAce {i}: {}", io::Error::last_os_error()));
                }
                // SAFETY: every ACE starts with an `ACE_HEADER`.
                let h = unsafe { &*p.cast::<ACE_HEADER>() };
                // Types 0-3 (allowed, denied, audit, alarm) share the `ACCESS_ALLOWED_ACE` layout.
                let (mask, sid, is_user, acct) = if h.AceType <= 3 {
                    // SAFETY: layout checked by type above.
                    let a = unsafe { &*p.cast::<ACCESS_ALLOWED_ACE>() };
                    let sid: PSID = (&raw const a.SidStart).cast_mut().cast();
                    // SAFETY: both SIDs valid.
                    let eq = unsafe { EqualSid(sid, me) } != 0;
                    (a.Mask, sid_string(sid), eq, account(sid))
                } else {
                    (0, "?".into(), false, "?".into())
                };
                aces.push(Ace {
                    kind: h.AceType,
                    flags: h.AceFlags,
                    mask,
                    sid,
                    is_user,
                    account: acct,
                });
            }
            Ok(Dacl {
                present: ctl & SE_DACL_PRESENT != 0 && !acl.is_null(),
                protected: ctl & SE_DACL_PROTECTED != 0,
                aces,
                sddl: sddl_of(&sd)?,
            })
        }

        fn flag_names(f: u8) -> String {
            let names = [
                (0x01, "OI"),
                (0x02, "CI"),
                (0x04, "NP"),
                (0x08, "IO"),
                (0x10, "ID"),
            ];
            let v: Vec<&str> = names
                .iter()
                .filter(|(b, _)| f & b != 0)
                .map(|(_, n)| *n)
                .collect();
            if v.is_empty() {
                "-".into()
            } else {
                v.join("|")
            }
        }

        fn print_dacl(object: &str, d: &Dacl) {
            println!(
                "{object} present={} protected={} sddl={}",
                d.present, d.protected, d.sddl
            );
            for (i, a) in d.aces.iter().enumerate() {
                println!(
                    "{object} #{i} type={} flags={} mask=0x{:x} sid={} user={} account={}",
                    a.kind,
                    flag_names(a.flags),
                    a.mask,
                    a.sid,
                    a.is_user,
                    a.account
                );
            }
        }

        struct Fixed;

        impl pernix_engine::Entropy for Fixed {
            fn fill(&self, buf: &mut [u8]) {
                buf.fill(7);
            }
        }

        /// Prints `object`'s DACL, or its error; `false` on error.
        fn dump(object: &str, read: Result<Dacl, String>) -> bool {
            match read {
                Ok(d) => {
                    print_dacl(object, &d);
                    true
                }
                Err(e) => {
                    println!("{object} READ FAILED: {e}");
                    false
                }
            }
        }

        /// Diag only (D): prints every ACE of pipe, data dir and child files; each object
        /// independently, fails at the end if any read failed.
        #[test]
        fn ace_dump() {
            let me = user_psid();
            println!("token user sid={} account={}", sid_string(me), account(me));
            let mut ok = true;
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async {
                let name = std::path::PathBuf::from(format!(
                    r"\\.\pipe\pernix-test-dump-{}",
                    std::process::id()
                ));
                let read = create_pipe(&name, true)
                    .map_err(|e| format!("create_pipe: {e}"))
                    .and_then(|_p| dacl_of(&name));
                ok &= dump("pipe", read);
            });
            let d = std::env::temp_dir().join(format!("pernix-dump-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let made = super::super::owner_only_dir(&d).map_err(|e| format!("owner_only_dir: {e}"));
            ok &= dump("dir", made.clone().and_then(|()| dacl_of(&d)));
            let f = d.join("f");
            let read = made
                .clone()
                .and_then(|()| std::fs::write(&f, b"x").map_err(|e| format!("write: {e}")))
                .and_then(|()| dacl_of(&f));
            ok &= dump("file f", read);
            let t = d.join("cli.token");
            let read = made
                .and_then(|()| {
                    crate::auth::CliToken::load_or_create(&super::super::DataDir(d.clone()), &Fixed)
                        .map(drop)
                        .map_err(|e| format!("load_or_create: {e}"))
                })
                .and_then(|()| dacl_of(&t));
            ok &= dump("file t (cli.token via write_private)", read);
            let _ = std::fs::remove_dir_all(&d);
            assert!(ok, "a DACL read failed; see READ FAILED lines");
        }

        #[test]
        fn dir_dacl_is_owner_only_and_inherited() {
            let d = std::env::temp_dir().join(format!("pernix-dacl-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            super::super::owner_only_dir(&d).unwrap();
            std::fs::write(d.join("f"), b"x").unwrap();
            let sid = user_sid().unwrap();
            for p in [d.clone(), d.join("f")] {
                let s = dacl_sddl(&p);
                assert!(s.starts_with("D:P") || p != d, "{s}");
                assert_eq!(s.matches("(A;").count(), 1, "one ACE: {s}");
                assert!(s.contains(&sid), "{s}");
            }
            let _ = std::fs::remove_dir_all(&d);
        }

        #[test]
        fn pipe_dacl_is_owner_only() {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async {
                let name = std::path::PathBuf::from(format!(
                    r"\\.\pipe\pernix-test-dacl-{}",
                    std::process::id()
                ));
                let _p = create_pipe(&name, true).unwrap();
                let s = dacl_sddl(&name);
                assert_eq!(s.matches("(A;").count(), 1, "one ACE: {s}");
                assert!(s.contains(&user_sid().unwrap()), "{s}");
                assert!(create_pipe(&name, true).is_err(), "second first instance");
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::extract::State;
    use axum::routing::get;
    use bytes::Bytes;
    use http_body_util::{BodyExt as _, Empty};

    use super::*;

    #[cfg(unix)]
    fn scratch(name: &str) -> DataDir {
        let d = std::env::temp_dir().join(format!("pnx-l-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        DataDir(d)
    }

    /// Echoes the connection's facts.
    fn echo(info: ConnInfo) -> Router {
        Router::new()
            .route(
                "/",
                get(|State(i): State<ConnInfo>| async move { format!("{:?} {:?}", i.listener, i.peer) }),
            )
            .with_state(info)
    }

    async fn get_body<I>(io: I) -> String
    where
        I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (mut tx, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io))
            .await
            .unwrap();
        tokio::spawn(conn);
        let req = Request::builder()
            .uri("/")
            .header("host", "127.0.0.1")
            .body(Empty::<Bytes>::new())
            .unwrap();
        let res = tx.send_request(req).await.unwrap();
        let b = res.into_body().collect().await.unwrap().to_bytes();
        String::from_utf8(b.to_vec()).unwrap()
    }

    #[test]
    fn ui_refuses_non_loopback() {
        // Other loopback addresses too: `host_ok` and the open URL accept only 127.0.0.1.
        for a in ["0.0.0.0:0", "[::1]:0", "127.0.0.2:0"] {
            let e = bind_ui(a.parse().unwrap()).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{a}");
        }
    }

    #[tokio::test]
    async fn ui_serves_with_conn_info() {
        let l = bind_ui("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(serve_tcp(l, echo));
        let io = tokio::net::TcpStream::connect(addr).await.unwrap();
        assert_eq!(get_body(io).await, "Ui None");
    }

    #[tokio::test]
    async fn rebind_retries_while_in_use() {
        let held = bind_ui("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = held.local_addr().unwrap();
        assert_eq!(bind_ui(addr).unwrap_err().kind(), io::ErrorKind::AddrInUse);
        let every = Duration::from_millis(20);
        let task = tokio::spawn(rebind_every(addr, every));
        tokio::time::sleep(every * 3).await;
        assert!(!task.is_finished());
        drop(held);
        let l = task.await.unwrap().unwrap();
        assert_eq!(l.local_addr().unwrap(), addr);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cli_socket_modes_peer_pid_and_stale_handling() {
        use std::os::unix::fs::PermissionsExt as _;

        let d = scratch("cli");
        owner_only_dir(&d.0).unwrap();
        let l = bind_cli(&d).unwrap();
        let path = l.path();
        assert_eq!(path, d.0.join("run/pernixd.sock"));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&d.0), 0o700);
        assert_eq!(mode(&d.0.join("run")), 0o700);
        assert_eq!(mode(&path), 0o600);

        // Live socket: refused.
        assert_eq!(bind_cli(&d).unwrap_err().kind(), io::ErrorKind::AddrInUse);
        let serve = tokio::spawn(serve_local(l, echo));
        let io = tokio::net::UnixStream::connect(&path).await.unwrap();
        assert_eq!(
            get_body(io).await,
            format!("Cli Some({})", std::process::id())
        );

        // Dead daemon leaves the file: replaced.
        serve.abort();
        let _ = serve.await;
        assert!(path.exists());
        // A child spawned by a concurrent test can inherit the listener fd (macOS sets CLOEXEC non-atomically) and keep it live for up to ~5 s.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let l = loop {
            match bind_cli(&d) {
                Err(e)
                    if e.kind() == io::ErrorKind::AddrInUse
                        && std::time::Instant::now() < deadline =>
                {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                r => break r.unwrap(),
            }
        };
        assert_eq!(mode(&path), 0o600);
        drop(l);
        let _ = std::fs::remove_dir_all(&d.0);
    }

    #[cfg(unix)]
    #[test]
    fn cli_socket_path_too_long_is_typed() {
        let d = DataDir(std::env::temp_dir().join("p".repeat(SUN_PATH_MAX)));
        let e = bind_cli(&d).unwrap_err();
        let _ = std::fs::remove_dir_all(&d.0);
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        let t = e
            .get_ref()
            .and_then(|r| r.downcast_ref::<SocketPathTooLong>())
            .unwrap();
        assert!(t.len > SUN_PATH_MAX);
        assert_eq!(t.max, SUN_PATH_MAX);
    }
}
