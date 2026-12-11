//! Interface addresses and binds for added listeners (listen-addresses C4, D6): `OsNet` reads
//! the OS, `FakeNet` scripts interfaces and binds loopback ephemeral ports for tests.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// One interface address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Iface {
    pub name: Box<str>,
    pub ip: IpAddr,
}

pub trait Net: Send + Sync {
    /// Every interface address now, appended to `out`. Err = enumeration failed.
    fn addrs(&self, out: &mut Vec<Iface>) -> io::Result<()>;
    /// Nonblocking listener for a configured address; `iface`: bound to that interface only, so
    /// a peer routing the address through another interface cannot reach it (review 3 F2).
    fn bind(&self, addr: SocketAddr, iface: Option<&str>) -> io::Result<std::net::TcpListener>;
    /// Interface index of `name`, 0 = unknown; a change means the interface was recreated.
    fn index(&self, name: &str) -> u32;
}

/// The OS: `getifaddrs` on unix, `GetAdaptersAddresses` on Windows.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsNet;

impl Net for OsNet {
    fn addrs(&self, out: &mut Vec<Iface>) -> io::Result<()> {
        os::addrs(out)
    }

    fn bind(&self, addr: SocketAddr, iface: Option<&str>) -> io::Result<std::net::TcpListener> {
        let l = match iface {
            Some(name) => os::bind_iface(addr, name)?,
            None => std::net::TcpListener::bind(addr)?,
        };
        l.set_nonblocking(true)?;
        Ok(l)
    }

    fn index(&self, name: &str) -> u32 {
        os::index(name)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(
    unsafe_code,
    reason = "libc FFI: getifaddrs, freeifaddrs, listen, if_nametoindex, setsockopt"
)]
mod os {
    use std::ffi::CStr;
    use std::io;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
    use std::os::fd::{AsRawFd as _, FromRawFd as _, IntoRawFd as _, OwnedFd};

    use tokio::net::TcpSocket;

    use super::Iface;

    pub(super) fn index(name: &str) -> u32 {
        let Ok(c) = std::ffi::CString::new(name) else {
            return 0;
        };
        // SAFETY: `c` is NUL-terminated.
        unsafe { libc::if_nametoindex(c.as_ptr()) }
    }

    /// Listener on `addr` that takes packets only from interface `name` (review 3 F2).
    pub(super) fn bind_iface(addr: SocketAddr, name: &str) -> io::Result<std::net::TcpListener> {
        let s = if addr.is_ipv4() {
            TcpSocket::new_v4()?
        } else {
            TcpSocket::new_v6()?
        };
        s.set_reuseaddr(true)?;
        bind_device(&s, addr, name)?;
        s.bind(addr)?;
        // SAFETY: `into_raw_fd` hands over sole ownership of an open socket.
        let fd = unsafe { OwnedFd::from_raw_fd(s.into_raw_fd()) };
        // SAFETY: `fd` is a bound TCP socket.
        if unsafe { libc::listen(fd.as_raw_fd(), 128) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(fd.into())
    }

    /// macOS: `IP_BOUND_IF` / `IPV6_BOUND_IF` to the interface index.
    #[cfg(target_os = "macos")]
    fn bind_device(s: &TcpSocket, addr: SocketAddr, name: &str) -> io::Result<()> {
        let c = std::ffi::CString::new(name).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: `c` is NUL-terminated.
        let ix: libc::c_uint = unsafe { libc::if_nametoindex(c.as_ptr()) };
        if ix == 0 {
            return Err(io::Error::last_os_error());
        }
        let (level, opt) = if addr.is_ipv4() {
            (libc::IPPROTO_IP, libc::IP_BOUND_IF)
        } else {
            (libc::IPPROTO_IPV6, libc::IPV6_BOUND_IF)
        };
        #[allow(clippy::cast_possible_truncation, reason = "size of a c_uint")]
        let len = size_of::<libc::c_uint>() as libc::socklen_t;
        // SAFETY: `ix` is a readable `c_uint` of `len` bytes, as both options take.
        if unsafe { libc::setsockopt(s.as_raw_fd(), level, opt, (&raw const ix).cast(), len) } != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Linux: `SO_BINDTODEVICE`, unprivileged on a socket not yet bound to a device since 5.7;
    /// an older kernel refuses it and the address shows `permission-denied`.
    #[cfg(target_os = "linux")]
    fn bind_device(s: &TcpSocket, _addr: SocketAddr, name: &str) -> io::Result<()> {
        s.bind_device(Some(name.as_bytes()))
    }

    pub(super) fn addrs(out: &mut Vec<Iface>) -> io::Result<()> {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        // SAFETY: `head` receives a list freed below with `freeifaddrs`.
        if unsafe { libc::getifaddrs(&raw mut head) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut p = head;
        while !p.is_null() {
            // SAFETY: `p` is a node of the list `getifaddrs` returned, valid until it is freed.
            let ifa = unsafe { &*p };
            p = ifa.ifa_next;
            let sa = ifa.ifa_addr;
            if sa.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            // SAFETY: `sa` points at a sockaddr whose family says its real layout.
            let ip = match i32::from(unsafe { (*sa).sa_family }) {
                libc::AF_INET => {
                    // SAFETY: AF_INET: a `sockaddr_in`.
                    let s = unsafe { sa.cast::<libc::sockaddr_in>().read_unaligned() };
                    IpAddr::V4(Ipv4Addr::from(u32::from_be(s.sin_addr.s_addr)))
                }
                libc::AF_INET6 => {
                    // SAFETY: AF_INET6: a `sockaddr_in6`.
                    let s = unsafe { sa.cast::<libc::sockaddr_in6>().read_unaligned() };
                    IpAddr::V6(Ipv6Addr::from(s.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            // SAFETY: `ifa_name` is a NUL-terminated string owned by the list.
            let name = unsafe { CStr::from_ptr(ifa.ifa_name) }.to_string_lossy();
            out.push(Iface {
                name: name.into(),
                ip,
            });
        }
        // SAFETY: `head` came from `getifaddrs` and is freed once.
        unsafe { libc::freeifaddrs(head) };
        Ok(())
    }
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "Win32 FFI: GetAdaptersAddresses (listen-addresses DR2)"
)]
mod os {
    use std::io;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC};

    use super::Iface;

    /// shortcut: Windows does not bind to the interface (review 3 F2); IP_UNICAST_IF covers
    /// only sends, so a listener has no cheap equivalent.
    pub(super) fn bind_iface(
        addr: std::net::SocketAddr,
        _name: &str,
    ) -> io::Result<std::net::TcpListener> {
        std::net::TcpListener::bind(addr)
    }

    /// No interface bind on Windows, so no index to follow.
    pub(super) fn index(_name: &str) -> u32 {
        0
    }

    pub(super) fn addrs(out: &mut Vec<Iface>) -> io::Result<()> {
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut len: u32 = 16 << 10;
        // u64 buffer: aligned for `IP_ADAPTER_ADDRESSES_LH`.
        let mut buf: Vec<u64>;
        loop {
            buf = vec![0; (len as usize).div_ceil(8)];
            // SAFETY: `buf` is writable for `len` bytes; `len` receives the size needed.
            let rc = unsafe {
                GetAdaptersAddresses(
                    u32::from(AF_UNSPEC),
                    flags,
                    std::ptr::null(),
                    buf.as_mut_ptr().cast(),
                    &raw mut len,
                )
            };
            match rc {
                NO_ERROR => break,
                ERROR_BUFFER_OVERFLOW => {}
                e => return Err(io::Error::from_raw_os_error(i32::try_from(e).unwrap_or(-1))),
            }
        }
        let mut a = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !a.is_null() {
            // SAFETY: `a` is a node of the adapter list inside `buf`.
            let ad = unsafe { &*a };
            a = ad.Next;
            let name = wide(ad.FriendlyName);
            let mut u = ad.FirstUnicastAddress;
            while !u.is_null() {
                // SAFETY: `u` is a node of this adapter's unicast list inside `buf`.
                let ua = unsafe { &*u };
                u = ua.Next;
                let sa = ua.Address.lpSockaddr;
                let n = usize::try_from(ua.Address.iSockaddrLength).unwrap_or(0);
                if sa.is_null() || n < 8 {
                    continue;
                }
                // SAFETY: `sa` points at `n` readable bytes of a sockaddr.
                let b = unsafe { std::slice::from_raw_parts(sa.cast::<u8>(), n) };
                // SAFETY: as above; `sa_family` is the first field.
                let fam = unsafe { (*sa).sa_family };
                // sockaddr_in: addr at 4..8; sockaddr_in6: addr at 8..24.
                let ip = if fam == AF_INET {
                    let o: [u8; 4] = b[4..8].try_into().unwrap_or_default();
                    IpAddr::V4(Ipv4Addr::from(o))
                } else if fam == AF_INET6 && n >= 24 {
                    let o: [u8; 16] = b[8..24].try_into().unwrap_or_default();
                    IpAddr::V6(Ipv6Addr::from(o))
                } else {
                    continue;
                };
                out.push(Iface {
                    name: name.clone(),
                    ip,
                });
            }
        }
        Ok(())
    }

    fn wide(p: *const u16) -> Box<str> {
        if p.is_null() {
            return "".into();
        }
        // SAFETY: `p` is a NUL-terminated wide string inside the adapter buffer.
        let n = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        // SAFETY: `n` u16s are readable at `p`.
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) }).into()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod os {
    use std::io;

    use super::Iface;

    pub(super) fn addrs(_out: &mut Vec<Iface>) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn bind_iface(
        _addr: std::net::SocketAddr,
        _name: &str,
    ) -> io::Result<std::net::TcpListener> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn index(_name: &str) -> u32 {
        0
    }
}

/// Test net: scripted interfaces; `bind` binds `127.0.0.1:0` and records `ip -> local_addr`,
/// so no test binds a non-loopback address (D6).
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct FakeNet {
    ifaces: Mutex<Vec<Iface>>,
    bound: Mutex<HashMap<IpAddr, Bound>>,
    fail: Mutex<HashMap<IpAddr, io::ErrorKind>>,
    index: Mutex<HashMap<Box<str>, u32>>,
}

/// A fake bind: the real loopback address and the interface asked for.
type Bound = (SocketAddr, Option<Box<str>>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeNet {
    /// Interfaces the next enumeration returns.
    pub fn set_ifaces(&self, v: Vec<Iface>) {
        *lock(&self.ifaces) = v;
    }

    /// Interface index `index` reports for `name` (default 0).
    pub fn set_index(&self, name: &str, ix: u32) {
        lock(&self.index).insert(name.into(), ix);
    }

    /// `Some(kind)`: binds of `ip` fail with `kind`; `None` clears.
    pub fn fail_bind(&self, ip: IpAddr, k: Option<io::ErrorKind>) {
        let mut f = lock(&self.fail);
        match k {
            Some(k) => f.insert(ip, k),
            None => f.remove(&ip),
        };
    }

    /// The real `127.0.0.1:<eph>` of the last bind for `ip`.
    pub fn bound(&self, ip: IpAddr) -> Option<SocketAddr> {
        lock(&self.bound).get(&ip).map(|b| b.0)
    }

    /// The interface the last bind for `ip` was asked to bind to.
    pub fn bound_iface(&self, ip: IpAddr) -> Option<Box<str>> {
        lock(&self.bound).get(&ip).and_then(|b| b.1.clone())
    }
}

impl Net for FakeNet {
    fn addrs(&self, out: &mut Vec<Iface>) -> io::Result<()> {
        out.extend(lock(&self.ifaces).iter().cloned());
        Ok(())
    }

    fn bind(&self, addr: SocketAddr, iface: Option<&str>) -> io::Result<std::net::TcpListener> {
        if let Some(&k) = lock(&self.fail).get(&addr.ip()) {
            return Err(k.into());
        }
        let l = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        l.set_nonblocking(true)?;
        lock(&self.bound).insert(addr.ip(), (l.local_addr()?, iface.map(Into::into)));
        Ok(l)
    }

    fn index(&self, name: &str) -> u32 {
        lock(&self.index).get(name).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads only: the OS list holds a loopback address; nothing is bound.
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    #[test]
    fn os_addrs_has_loopback() {
        let mut v = Vec::new();
        OsNet.addrs(&mut v).expect("enumerate");
        assert!(v.iter().any(|i| i.ip.is_loopback()), "{v:?}");
        assert!(v.iter().all(|i| !i.name.is_empty()), "{v:?}");
    }

    /// Review 3 F2: `IP_BOUND_IF` set before bind, on loopback only; an unknown name fails.
    #[cfg(target_os = "macos")]
    #[allow(unsafe_code, reason = "getsockopt to read IP_BOUND_IF back")]
    #[test]
    fn os_bind_iface_sets_ip_bound_if() {
        use std::os::fd::AsRawFd as _;
        let l = OsNet
            .bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), Some("lo0"))
            .expect("bind lo0");
        // SAFETY: a NUL-terminated name.
        let want = unsafe { libc::if_nametoindex(c"lo0".as_ptr()) };
        let (mut got, mut len): (libc::c_uint, libc::socklen_t) = (0, 4);
        // SAFETY: `got` is a writable `c_uint` of `len` bytes.
        let rc = unsafe {
            libc::getsockopt(
                l.as_raw_fd(),
                libc::IPPROTO_IP,
                libc::IP_BOUND_IF,
                (&raw mut got).cast(),
                &raw mut len,
            )
        };
        assert_eq!(rc, 0, "{}", io::Error::last_os_error());
        assert_ne!(want, 0);
        assert_eq!(got, want);
        assert!(
            OsNet
                .bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), Some("nope9"))
                .is_err()
        );
    }

    /// Foreman #139 F2: `SO_BINDTODEVICE` set before bind, on loopback only; skipped where the
    /// kernel refuses it unprivileged (EPERM, before 5.7). An unknown name fails.
    #[cfg(target_os = "linux")]
    #[allow(unsafe_code, reason = "getsockopt to read SO_BINDTODEVICE back")]
    #[test]
    fn os_bind_iface_sets_so_bindtodevice() {
        use std::os::fd::AsRawFd as _;
        let l = match OsNet.bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), Some("lo")) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                eprintln!("skipped: SO_BINDTODEVICE refused: {e}");
                return;
            }
            r => r.expect("bind lo"),
        };
        let (mut got, mut len): ([u8; 16], libc::socklen_t) = ([0; 16], 16);
        // SAFETY: `got` is writable for `len` bytes.
        let rc = unsafe {
            libc::getsockopt(
                l.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_BINDTODEVICE,
                got.as_mut_ptr().cast(),
                &raw mut len,
            )
        };
        assert_eq!(rc, 0, "{}", io::Error::last_os_error());
        let name = std::ffi::CStr::from_bytes_until_nul(&got).expect("NUL");
        assert_eq!(name.to_bytes(), b"lo");
        assert!(
            OsNet
                .bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), Some("nope9"))
                .is_err()
        );
    }

    #[test]
    fn fake_binds_loopback_and_records() {
        let f = FakeNet::default();
        let ip: IpAddr = "100.101.102.103".parse().unwrap();
        let l = f.bind(SocketAddr::new(ip, 4417), None).unwrap();
        let at = f.bound(ip).unwrap();
        assert_eq!(f.bound_iface(ip), None);
        assert_eq!(l.local_addr().unwrap(), at);
        assert!(at.ip().is_loopback());
        f.fail_bind(ip, Some(io::ErrorKind::AddrInUse));
        let e = f.bind(SocketAddr::new(ip, 4417), None).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AddrInUse);
        f.fail_bind(ip, None);
        assert!(f.bind(SocketAddr::new(ip, 4417), None).is_ok());
    }
}
