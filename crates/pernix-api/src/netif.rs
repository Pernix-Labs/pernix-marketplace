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
    /// Nonblocking listener for a configured address.
    fn bind(&self, addr: SocketAddr) -> io::Result<std::net::TcpListener>;
}

/// The OS: `getifaddrs` on unix, `GetAdaptersAddresses` on Windows.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsNet;

impl Net for OsNet {
    fn addrs(&self, out: &mut Vec<Iface>) -> io::Result<()> {
        os::addrs(out)
    }

    fn bind(&self, addr: SocketAddr) -> io::Result<std::net::TcpListener> {
        let l = std::net::TcpListener::bind(addr)?;
        l.set_nonblocking(true)?;
        Ok(l)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(unsafe_code, reason = "libc FFI: getifaddrs, freeifaddrs")]
mod os {
    use std::ffi::CStr;
    use std::io;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::Iface;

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
}

/// Test net: scripted interfaces; `bind` binds `127.0.0.1:0` and records `ip -> local_addr`,
/// so no test binds a non-loopback address (D6).
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct FakeNet {
    ifaces: Mutex<Vec<Iface>>,
    bound: Mutex<HashMap<IpAddr, SocketAddr>>,
    fail: Mutex<HashMap<IpAddr, io::ErrorKind>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeNet {
    /// Interfaces the next enumeration returns.
    pub fn set_ifaces(&self, v: Vec<Iface>) {
        *lock(&self.ifaces) = v;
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
        lock(&self.bound).get(&ip).copied()
    }
}

impl Net for FakeNet {
    fn addrs(&self, out: &mut Vec<Iface>) -> io::Result<()> {
        out.extend(lock(&self.ifaces).iter().cloned());
        Ok(())
    }

    fn bind(&self, addr: SocketAddr) -> io::Result<std::net::TcpListener> {
        if let Some(&k) = lock(&self.fail).get(&addr.ip()) {
            return Err(k.into());
        }
        let l = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        l.set_nonblocking(true)?;
        lock(&self.bound).insert(addr.ip(), l.local_addr()?);
        Ok(l)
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

    #[test]
    fn fake_binds_loopback_and_records() {
        let f = FakeNet::default();
        let ip: IpAddr = "100.101.102.103".parse().unwrap();
        let l = f.bind(SocketAddr::new(ip, 4417)).unwrap();
        let at = f.bound(ip).unwrap();
        assert_eq!(l.local_addr().unwrap(), at);
        assert!(at.ip().is_loopback());
        f.fail_bind(ip, Some(io::ErrorKind::AddrInUse));
        let e = f.bind(SocketAddr::new(ip, 4417)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AddrInUse);
        f.fail_bind(ip, None);
        assert!(f.bind(SocketAddr::new(ip, 4417)).is_ok());
    }
}
