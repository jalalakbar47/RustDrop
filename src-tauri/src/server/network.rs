use std::net::{IpAddr, Ipv4Addr};

use local_ip_address::list_afinet_netifas;
use serde::{Deserialize, Serialize};

/// A private IPv4 address discovered on a local virtual network interface.
///
/// Used by Wi-Fi Direct Group Owner discovery to identify the newly assigned
/// virtual adapter IPv4 address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAddress {
    pub interface_name: String,
    pub ip: String,
}

/// Returns `true` when `ip` is a routable RFC 1918 private IPv4 address.
pub fn is_private_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_unspecified()
        && !ip.is_multicast()
        && !ip.is_broadcast()
}

/// Builds an HTTP URL for the active Wi-Fi Direct Group Owner IP and port.
pub fn build_server_url(ip: &str, port: u16) -> String {
    format!("http://{ip}:{port}")
}

/// Filters interface `(name, ip)` pairs, keeping only private IPv4 addresses.
pub fn filter_private_ipv4_interfaces(interfaces: Vec<(String, IpAddr)>) -> Vec<NetworkAddress> {
    let mut results: Vec<NetworkAddress> = interfaces
        .into_iter()
        .filter_map(|(name, addr)| match addr {
            IpAddr::V4(v4) if is_private_ipv4(v4) => Some(NetworkAddress {
                interface_name: name,
                ip: v4.to_string(),
            }),
            _ => None,
        })
        .collect();

    results.sort_by(|a, b| {
        a.interface_name
            .cmp(&b.interface_name)
            .then_with(|| a.ip.cmp(&b.ip))
    });

    results.dedup_by(|a, b| a.ip == b.ip);
    results
}

/// Enumerates private IPv4 addresses on the current machine (used by Wi-Fi Direct discovery).
pub fn discover_private_ipv4_addresses() -> Vec<NetworkAddress> {
    let interfaces = list_afinet_netifas().unwrap_or_default();
    filter_private_ipv4_interfaces(interfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ipv4_accepts_rfc1918_ranges() {
        assert!(is_private_ipv4(Ipv4Addr::new(192, 168, 137, 1)));
        assert!(is_private_ipv4(Ipv4Addr::new(10, 0, 0, 42)));
        assert!(is_private_ipv4(Ipv4Addr::new(172, 16, 0, 1)));
        assert!(is_private_ipv4(Ipv4Addr::new(172, 31, 255, 254)));
    }

    #[test]
    fn private_ipv4_rejects_non_private_addresses() {
        assert!(!is_private_ipv4(Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!is_private_ipv4(Ipv4Addr::new(169, 254, 1, 2)));
        assert!(!is_private_ipv4(Ipv4Addr::new(0, 0, 0, 0)));
        assert!(!is_private_ipv4(Ipv4Addr::new(8, 8, 8, 8)));
        assert!(!is_private_ipv4(Ipv4Addr::new(224, 0, 0, 1)));
    }

    #[test]
    fn filters_ipv6_and_deduplicates_ips() {
        let raw = vec![
            (
                "Loopback".to_string(),
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            ),
            ("IPv6".to_string(), "::1".parse::<IpAddr>().unwrap()),
            (
                "Local Area Connection* 9".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 137, 1)),
            ),
            (
                "Local Area Connection* 9".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 137, 1)),
            ),
        ];
        let filtered = filter_private_ipv4_interfaces(raw);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].ip, "192.168.137.1");
    }

    #[test]
    fn builds_expected_server_url() {
        assert_eq!(
            build_server_url("192.168.137.1", 38471),
            "http://192.168.137.1:38471"
        );
    }
}
