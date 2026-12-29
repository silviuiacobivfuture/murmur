//! The address of a machine, as somebody types it.

use std::net::{IpAddr, SocketAddr};

/// Where murmur listens if an address has no port.
const PORT: u16 = 47800;

/// An address with or without its port.
pub fn through(typed: &str) -> Option<SocketAddr> {
    let typed = typed.trim();
    let plain = typed.trim_start_matches('[').trim_end_matches(']');
    let alone = || plain.parse::<IpAddr>().ok();
    let alone = || alone().map(|address| SocketAddr::new(address, PORT));
    typed.parse().ok().or_else(alone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_needs_no_port() {
        let usual = "100.64.0.7:47800".parse().ok();
        assert_eq!(through(" 100.64.0.7 "), usual);
        assert_eq!(through("100.64.0.7:47800"), usual);
        let six: Option<SocketAddr> = "[fd7a::7]:47800".parse().ok();
        assert_eq!(through("fd7a::7"), six);
        assert_eq!(through("[fd7a::7]"), six);
        assert_eq!(through("desk"), None);
    }
}
