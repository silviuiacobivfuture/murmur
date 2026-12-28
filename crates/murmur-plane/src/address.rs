//! Where a Plane server is, and which addresses may be used without encryption.

use std::{
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use ureq::http::Uri;

use crate::{PlaneError, text::line};

/// The address that the Human sees in the browser is not the one of the API.
const CLOUD: &str = "https://api.plane.so";
const CLOUD_PAGE: &str = "app.plane.so";

/// The address of a Plane server, such as `https://plane.example.com`,
/// `https://box.example.com:8443/plane` or `http://100.64.0.7:8080`.
#[derive(Clone, PartialEq, Eq)]
pub struct Address {
    /// Scheme, host, port and path, without a slash at the end.
    base: String,
    secure: bool,
}

impl Address {
    /// Reads what the Human typed. `https://` is assumed if it is left out. An
    /// address without encryption is accepted for names too; whether a name leads
    /// to a private address is checked at every connection.
    pub fn parse(typed: &str) -> Result<Self, PlaneError> {
        let shown = without_login(&line(typed, 200));
        let wrong = |reason: &'static str| PlaneError::Address {
            address: shown.clone(),
            reason,
        };
        let typed = typed.trim();
        let full = if typed.contains("://") {
            typed.to_owned()
        } else {
            format!("https://{typed}")
        };
        if full.contains(['?', '#']) {
            return Err(wrong("it has a part after ? or #"));
        }
        let uri: Uri = full.parse().map_err(|_| wrong("it is not a web address"))?;
        let secure = match uri.scheme_str() {
            Some("https") => true,
            Some("http") => false,
            _ => return Err(wrong("it starts with neither https:// nor http://")),
        };
        let host = uri.host().unwrap_or_default();
        let authority = uri.authority().map_or("", |all| all.as_str());
        if host.is_empty() {
            return Err(wrong("it has no server name"));
        }
        // A name before the host only serves to disguise where the key goes.
        if authority.contains('@') {
            return Err(wrong("it contains a user name"));
        }
        if authority.ends_with(':') || (authority != host && uri.port_u16().is_none()) {
            return Err(wrong("its port is not a number up to 65535"));
        }
        if !secure && literal(host).is_some_and(|ip| !is_private(ip)) {
            return Err(PlaneError::Insecure(shown));
        }
        if host.eq_ignore_ascii_case(CLOUD_PAGE) {
            return Ok(Self {
                base: CLOUD.into(),
                secure: true,
            });
        }
        // People copy the address of the API from its documentation.
        let mut path = uri.path().trim_end_matches('/');
        for end in ["/api/v1", "/api/v2", "/api"] {
            path = path.strip_suffix(end).unwrap_or(path);
        }
        let scheme = if secure { "https" } else { "http" };
        Ok(Self {
            base: format!("{scheme}://{authority}{}", path.trim_end_matches('/')),
            secure,
        })
    }

    /// Whether the connection is encrypted.
    pub fn is_secure(&self) -> bool {
        self.secure
    }

    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.base)
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// An address can carry a password before the `@`, which is not repeated.
pub(crate) fn without_login(address: &str) -> String {
    let start = address.find("://").map_or(0, |at| at + 3);
    let (scheme, rest) = address.split_at(start);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    match rest.split_at(end).0.rfind('@') {
        Some(at) => format!("{scheme}{}", rest.split_at(at + 1).1),
        None => address.to_owned(),
    }
}

fn literal(host: &str) -> Option<IpAddr> {
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .ok()
}

/// This machine, a private network, or a tailnet: there nobody on the internet
/// can listen.
pub(crate) fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_private_v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(ip) => is_private_v4(ip),
            None => is_private_v6(ip),
        },
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    // 100.64.0.0/10 is what Tailscale and Headscale give out.
    let [first, second, ..] = ip.octets();
    ip.is_loopback() || ip.is_private() || (first == 100 && second & 0xc0 == 64)
}

fn is_private_v6(ip: Ipv6Addr) -> bool {
    ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(typed: &str) -> String {
        Address::parse(typed).unwrap().to_string()
    }

    #[test]
    fn addresses_are_brought_into_one_form() {
        for (typed, wanted) in [
            ("https://api.plane.so", "https://api.plane.so"),
            ("https://app.plane.so/my-team/", "https://api.plane.so"),
            (" plane.example.com/ ", "https://plane.example.com"),
            (
                "https://a.example:8443/plane/",
                "https://a.example:8443/plane",
            ),
            ("https://a.example/plane/api/v1/", "https://a.example/plane"),
            ("http://100.64.0.7:8080", "http://100.64.0.7:8080"),
            ("http://[fd7a:115c::7]:80/x", "http://[fd7a:115c::7]:80/x"),
            ("http://plane.tail.example", "http://plane.tail.example"),
        ] {
            assert_eq!(base(typed), wanted, "{typed}");
        }
    }

    #[test]
    fn wrong_addresses_are_refused() {
        for bad in [
            "",
            "ftp://a.example",
            "https://",
            "https://me:pw@a.example",
            "https://a.example/?x=1",
            "https://a.example/#x",
            "https://a.example:99999",
            "https://a b",
        ] {
            let error = Address::parse(bad).unwrap_err();
            assert!(matches!(error, PlaneError::Address { .. }), "{bad}");
            assert!(!format!("{error:?}").contains("pw"), "{error:?}");
        }
        for open in [
            "http://8.8.8.8",
            "http://[2001:db8::1]",
            "http://100.128.0.1",
        ] {
            assert!(matches!(Address::parse(open), Err(PlaneError::Insecure(_))));
        }
    }

    #[test]
    fn private_addresses_are_known() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "100.64.0.1",
            "100.127.255.255",
            "::1",
            "fd7a:115c:a1e0::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "1.1.1.1",
            "100.63.0.1",
            "172.32.0.1",
            "::ffff:1.1.1.1",
            "0.0.0.0",
        ] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }
}
