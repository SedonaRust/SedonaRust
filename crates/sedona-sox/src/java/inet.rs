//! `java.net.InetAddress` behaviour the client code prints or relies on.  Owner: track (a).
//!
//! Addresses are `std::net::IpAddr`; the JDK's host-name half of an `InetAddress` is not
//! kept, because every address the ported code prints comes from a received packet or a
//! literal (`/1.2.3.4`, no host name).

use crate::error::{Error, Result};
use sedona::util::Exception;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};

/// `InetAddress.toString()` of an address without a host name: `"/" + getHostAddress()`.
/// IPv6 is printed the JDK way: eight groups of lower-case hex, no `::` compression
/// (`/ff02:0:0:0:0:0:0:1`).  `None` (a Java `null`) prints `null`.
pub fn to_string(addr: Option<IpAddr>) -> String {
    match addr {
        None => "null".to_string(),
        Some(a) => format!("/{}", host_address(a)),
    }
}

/// `InetAddress.getHostAddress()`.
pub fn host_address(addr: IpAddr) -> String {
    match addr {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            // the JDK turns IPv4-mapped addresses into Inet4Address
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4.to_string();
            }
            let groups: Vec<String> = v6.segments().iter().map(|g| format!("{:x}", g)).collect();
            groups.join(":")
        }
    }
}

/// `InetAddress.getByName(host)`: a literal, or the first address of the resolver's answer
/// in the JDK's order.  With the default `java.net.preferIPv6Addresses=false` the JDK sorts
/// the IPv4 addresses before the IPv6 ones (keeping the resolver order within each family),
/// so `localhost` is `127.0.0.1` even where `getaddrinfo` lists `::1` first.  There are no
/// JVM system properties here, so the default is the only order.  Fails with `java.net.UnknownHostException: <host>: <reason>`.
pub fn get_by_name(host: &str) -> Result<IpAddr> {
    // the JDK treats null/empty as the loopback address
    if host.is_empty() {
        return Ok(get_loopback_address());
    }
    let literal = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    if let Ok(a) = literal.parse::<IpAddr>() {
        return Ok(a);
    }
    match (host, 0u16).to_socket_addrs() {
        Ok(it) => {
            let addrs: Vec<IpAddr> = it.map(|sa| sa.ip()).collect();
            match prefer_ipv4(&addrs) {
                Some(a) => Ok(a),
                None => Err(unknown_host(host, "no address")),
            }
        }
        Err(e) => {
            let msg = e.to_string();
            let reason = msg.strip_prefix("failed to lookup address information: ").unwrap_or(&msg).to_string();
            Err(unknown_host(host, &reason))
        }
    }
}

/// The first address of `addrs` in the JDK's default order (IPv4 first).
fn prefer_ipv4(addrs: &[IpAddr]) -> Option<IpAddr> {
    addrs.iter().find(|a| a.is_ipv4()).or_else(|| addrs.first()).copied()
}

fn unknown_host(host: &str, reason: &str) -> Error {
    Error::Java(Exception::new("java.net.UnknownHostException", format!("{}: {}", host, reason)))
}

/// `InetAddress.getLoopbackAddress()`: `127.0.0.1`.
pub fn get_loopback_address() -> IpAddr {
    IpAddr::V4(Ipv4Addr::LOCALHOST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_like_jdk() {
        assert_eq!(to_string(None), "null");
        assert_eq!(to_string(Some("239.255.18.76".parse().unwrap())), "/239.255.18.76");
        assert_eq!(to_string(Some("FF02::1".parse().unwrap())), "/ff02:0:0:0:0:0:0:1");
        assert_eq!(get_by_name("127.0.0.1").unwrap(), get_loopback_address());
    }

    /// The JDK (`preferIPv6Addresses=false`) answers `127.0.0.1` for `localhost`, even where
    /// the resolver lists `::1` first (macOS).
    #[test]
    fn get_by_name_prefers_ipv4() {
        assert_eq!(get_by_name("localhost").unwrap(), get_loopback_address());
        let v6: IpAddr = "::1".parse().unwrap();
        let v4: IpAddr = "10.0.0.1".parse().unwrap();
        assert_eq!(prefer_ipv4(&[v6, v4]), Some(v4));
        assert_eq!(prefer_ipv4(&[v6]), Some(v6));
        assert_eq!(prefer_ipv4(&[]), None);
    }
}
