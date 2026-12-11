//! Listen-address validation (listen-addresses C1, R1.11): the one function add and remove use.

use std::net::IpAddr;

use pernix_model::wire::{ListenAddr, ListenRefusal};

/// Most configured addresses (R1.9).
pub const MAX: usize = 16;

/// Tailscale ranges: `100.64.0.0/10`, `fd7a:115c:a1e0::/48`.
pub fn is_tailscale(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            a == 100 && b & 0xc0 == 64
        }
        IpAddr::V6(v) => v.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// An interface name Tailscale uses: macOS `utun*`, Linux `tailscale*`, the Windows adapter
/// `Tailscale` (RL14 ruling: the range alone is also ISP and hotspot CGNAT).
pub fn tailscale_iface(name: &str) -> bool {
    name.starts_with("utun")
        || name
            .get(..9)
            .is_some_and(|p| p.eq_ignore_ascii_case("tailscale"))
}

/// Why `ip` can never be a listen address: loopback is `already-on`; unspecified, multicast,
/// broadcast, IPv6 link-local and v4-mapped or v4-compatible IPv6 are `address-not-allowed`.
pub fn refused(ip: IpAddr) -> Option<ListenRefusal> {
    if ip.is_loopback() {
        return Some(ListenRefusal::AlreadyOn);
    }
    let bad = ip.is_unspecified()
        || ip.is_multicast()
        || match ip {
            IpAddr::V4(v) => v.is_broadcast(),
            // `to_ipv4` covers both v4-mapped and v4-compatible forms.
            IpAddr::V6(v) => v.is_unicast_link_local() || v.to_ipv4().is_some(),
        };
    bad.then_some(ListenRefusal::AddressNotAllowed)
}

/// Validates an add, in the design's order. `on_tailscale`: a Tailscale-named interface holds
/// the address now (`tailscale_iface`); only then is a Tailscale-range address exempt from the
/// permission. Stored `allow_unencrypted` is `allow && !tailscale`.
pub fn check_add(
    text: &str,
    allow_unencrypted: bool,
    on_tailscale: bool,
    have: &[ListenAddr],
) -> Result<ListenAddr, ListenRefusal> {
    if text.eq_ignore_ascii_case("localhost") {
        return Err(ListenRefusal::AlreadyOn);
    }
    let addr: IpAddr = text.parse().map_err(|_| ListenRefusal::InvalidAddress)?;
    if let Some(r) = refused(addr) {
        return Err(r);
    }
    if have.iter().any(|h| h.addr == addr) {
        return Err(ListenRefusal::Duplicate);
    }
    if have.len() >= MAX {
        return Err(ListenRefusal::TooMany);
    }
    let tailscale = on_tailscale && is_tailscale(addr);
    if !tailscale && !allow_unencrypted {
        return Err(ListenRefusal::UnencryptedNotAllowed);
    }
    Ok(ListenAddr {
        addr,
        allow_unencrypted: allow_unencrypted && !tailscale,
    })
}

/// Validates a remove: parse, loopback (`localhost` too, R1.3) `loopback-fixed`, then
/// `not-configured`.
pub fn check_remove(text: &str, have: &[ListenAddr]) -> Result<IpAddr, ListenRefusal> {
    if text.eq_ignore_ascii_case("localhost") {
        return Err(ListenRefusal::LoopbackFixed);
    }
    let addr: IpAddr = text.parse().map_err(|_| ListenRefusal::InvalidAddress)?;
    if addr.is_loopback() {
        return Err(ListenRefusal::LoopbackFixed);
    }
    if !have.iter().any(|h| h.addr == addr) {
        return Err(ListenRefusal::NotConfigured);
    }
    Ok(addr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ListenRefusal as R;

    fn at(s: &str, allow: bool) -> ListenAddr {
        ListenAddr {
            addr: s.parse().unwrap(),
            allow_unencrypted: allow,
        }
    }

    #[test]
    fn tailscale_edges() {
        for (s, want) in [
            ("100.63.255.255", false),
            ("100.64.0.0", true),
            ("100.101.102.103", true),
            ("100.127.255.255", true),
            ("100.128.0.0", false),
            ("fd7a:115c:a1e0::", true),
            ("fd7a:115c:a1e0:ffff:ffff:ffff:ffff:ffff", true),
            ("fd7a:115c:a1e1::", false),
            ("fd7a:115c:a1df:ffff::", false),
            ("192.168.1.20", false),
        ] {
            assert_eq!(is_tailscale(s.parse().unwrap()), want, "{s}");
        }
    }

    #[test]
    fn add_table() {
        let one = [at("100.101.102.103", false)];
        for (text, allow, have, want) in [
            // already-on
            ("localhost", true, &[][..], Err(R::AlreadyOn)),
            ("LocalHost", true, &[], Err(R::AlreadyOn)),
            ("127.0.0.1", true, &[], Err(R::AlreadyOn)),
            ("127.1.2.3", true, &[], Err(R::AlreadyOn)),
            ("::1", true, &[], Err(R::AlreadyOn)),
            // invalid-address: hostnames, zone ids, ports, brackets, empty
            ("pernix.local", true, &[], Err(R::InvalidAddress)),
            ("fe80::1%en0", true, &[], Err(R::InvalidAddress)),
            ("192.168.1.20:4417", true, &[], Err(R::InvalidAddress)),
            ("[fd7a:115c:a1e0::1]", true, &[], Err(R::InvalidAddress)),
            ("", true, &[], Err(R::InvalidAddress)),
            (" 192.168.1.20", true, &[], Err(R::InvalidAddress)),
            // address-not-allowed
            ("0.0.0.0", true, &[], Err(R::AddressNotAllowed)),
            ("::", true, &[], Err(R::AddressNotAllowed)),
            ("224.0.0.1", true, &[], Err(R::AddressNotAllowed)),
            ("ff02::1", true, &[], Err(R::AddressNotAllowed)),
            ("255.255.255.255", true, &[], Err(R::AddressNotAllowed)),
            ("fe80::1", true, &[], Err(R::AddressNotAllowed)),
            ("::ffff:192.168.1.20", true, &[], Err(R::AddressNotAllowed)),
            (
                "::ffff:100.101.102.103",
                true,
                &[],
                Err(R::AddressNotAllowed),
            ),
            ("::192.168.1.20", true, &[], Err(R::AddressNotAllowed)),
            // duplicate: canonical IPv6 compare
            ("100.101.102.103", false, &one, Err(R::Duplicate)),
            // unencrypted-not-allowed
            ("192.168.1.20", false, &[], Err(R::UnencryptedNotAllowed)),
            ("2001:db8::5", false, &[], Err(R::UnencryptedNotAllowed)),
            ("100.128.0.1", false, &[], Err(R::UnencryptedNotAllowed)),
            // accepted; Tailscale never stores the permission
            ("192.168.1.20", true, &[], Ok(at("192.168.1.20", true))),
            ("100.64.0.0", false, &[], Ok(at("100.64.0.0", false))),
            (
                "100.127.255.255",
                true,
                &[],
                Ok(at("100.127.255.255", false)),
            ),
            (
                "fd7a:115c:a1e0::",
                false,
                &[],
                Ok(at("fd7a:115c:a1e0::", false)),
            ),
            (
                "FD7A:115C:A1E0::9",
                false,
                &one,
                Ok(at("fd7a:115c:a1e0::9", false)),
            ),
        ] {
            assert_eq!(check_add(text, allow, true, have), want, "{text:?} {allow}");
        }
        let v6 = [at("fd7a:115c:a1e0::1", false)];
        assert_eq!(
            check_add("fd7a:115c:a1e0:0:0:0:0:1", false, true, &v6),
            Err(R::Duplicate)
        );
    }

    #[test]
    fn add_order() {
        let full: Vec<_> = (1..=16)
            .map(|i| at(&format!("100.64.0.{i}"), false))
            .collect();
        // The 17th is too-many; a duplicate is refused before it, unencrypted after it.
        assert_eq!(
            check_add("100.64.0.17", false, true, &full),
            Err(R::TooMany)
        );
        assert_eq!(
            check_add("100.64.0.1", false, true, &full),
            Err(R::Duplicate)
        );
        assert_eq!(
            check_add("192.168.1.20", false, true, &full),
            Err(R::TooMany)
        );
        assert_eq!(
            check_add("0.0.0.0", false, true, &full),
            Err(R::AddressNotAllowed)
        );
        assert_eq!(
            check_add("localhost", false, true, &full),
            Err(R::AlreadyOn)
        );
        assert_eq!(
            check_add("nope", false, true, &full),
            Err(R::InvalidAddress)
        );
        assert!(check_add("100.64.0.17", false, true, &full[..15]).is_ok());
    }

    #[test]
    fn tailscale_iface_names() {
        for (name, want) in [
            ("utun4", true),
            ("tailscale0", true),
            ("Tailscale", true),
            ("en0", false),
            ("wg0", false),
            ("eth0", false),
            ("", false),
        ] {
            assert_eq!(tailscale_iface(name), want, "{name}");
        }
    }

    /// A Tailscale-range address off a Tailscale interface (CGNAT on `en0`, or held by none)
    /// needs the permission and stores it.
    #[test]
    fn tailscale_range_off_tailscale_iface_needs_permission() {
        for text in ["100.101.102.103", "fd7a:115c:a1e0::1"] {
            assert_eq!(
                check_add(text, false, false, &[]),
                Err(R::UnencryptedNotAllowed),
                "{text}"
            );
            assert_eq!(check_add(text, true, false, &[]), Ok(at(text, true)));
            assert_eq!(check_add(text, true, true, &[]), Ok(at(text, false)));
        }
    }

    #[test]
    fn remove_table() {
        let have = [at("fd7a:115c:a1e0::1", false), at("192.168.1.20", true)];
        for (text, want) in [
            ("127.0.0.1", Err(R::LoopbackFixed)),
            ("::1", Err(R::LoopbackFixed)),
            ("localhost", Err(R::LoopbackFixed)),
            ("pernix.local", Err(R::InvalidAddress)),
            ("fe80::1%en0", Err(R::InvalidAddress)),
            ("192.168.1.21", Err(R::NotConfigured)),
            ("192.168.1.20", Ok("192.168.1.20".parse().unwrap())),
            (
                "fd7a:115c:a1e0:0:0:0:0:1",
                Ok("fd7a:115c:a1e0::1".parse().unwrap()),
            ),
        ] {
            assert_eq!(check_remove(text, &have), want, "{text}");
        }
    }
}
