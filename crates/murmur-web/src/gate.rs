//! Checks made before any request is answered.

use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use hyper::{
    HeaderMap, Method,
    header::{CONTENT_TYPE, COOKIE, HOST, HeaderName, ORIGIN},
    http::request::Parts,
};

use crate::{WebError, https::Scheme};

/// The longest lifetime browsers allow a cookie.
const COOKIE_LIFETIME: Duration = Duration::from_secs(400 * 24 * 60 * 60);

pub(crate) struct Gate {
    /// Every value of the Host header that means this server.
    hosts: Vec<String>,
    address: IpAddr,
    cookie: String,
}

impl Gate {
    pub fn new(address: SocketAddr, names: &[String]) -> Self {
        let port = address.port();
        let mut hosts = vec![address.to_string()];
        let mut plain = vec![match address {
            SocketAddr::V4(v4) => v4.ip().to_string(),
            SocketAddr::V6(v6) => format!("[{}]", v6.ip()),
        }];
        for name in names {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            hosts.push(format!("{name}:{port}"));
            plain.push(name);
        }
        // Browsers leave out the default ports.
        if port == 80 || port == 443 {
            hosts.append(&mut plain);
        }
        Self {
            address: address.ip().to_canonical(),
            hosts,
            // Browsers share cookies between all ports of a host, so another
            // murmur on the same address needs its own name.
            cookie: format!("murmur-{port}"),
        }
    }

    /// Whether a request comes from this machine itself. A connection to an own
    /// address has that address on both ends, and nobody else on the tailnet can
    /// send from it.
    pub fn is_here(&self, from: IpAddr) -> bool {
        from.to_canonical() == self.address
    }

    /// Refuses unknown hosts, which stops DNS rebinding. Returns the host.
    pub fn check_host(&self, request: &Parts) -> Result<String, WebError> {
        let host = single(&request.headers, &HOST)
            .map(str::to_ascii_lowercase)
            .filter(|host| self.hosts.contains(host))
            .ok_or(WebError::WrongHost)?;
        // Only requests to a proxy name the host in the request line.
        if request.uri.authority().is_some() {
            return Err(WebError::WrongHost);
        }
        Ok(host)
    }

    /// Refuses unknown hosts, and requests made by other sites.
    pub fn check(&self, request: &Parts) -> Result<(), WebError> {
        let host = self.check_host(request)?;
        let reads = request.method == Method::GET;
        if !request.headers.contains_key(ORIGIN) {
            return if reads {
                Ok(())
            } else {
                Err(WebError::WrongOrigin)
            };
        }
        let expected = format!("{}{host}", Scheme::of(&request.extensions).prefix());
        match single(&request.headers, &ORIGIN) {
            Some(origin) if origin.eq_ignore_ascii_case(&expected) => Ok(()),
            _ => Err(WebError::WrongOrigin),
        }
    }

    /// Over https a browser can have two cookies, since it also sends that of http.
    /// So a phone that was paired there is known here as well.
    pub fn token<'a>(&self, request: &'a Parts) -> Option<&'a str> {
        let find = |wanted: &str| {
            let cookies = request.headers.get_all(COOKIE).iter();
            let mut pairs = cookies
                .filter_map(|value| value.to_str().ok())
                .flat_map(|value| value.split(';'))
                .filter_map(|pair| pair.trim().split_once('='));
            pairs.find(|(name, _)| *name == wanted).map(|(_, t)| t)
        };
        let secure = Scheme::is_secure(request).then(|| self.name(Scheme::Https));
        let secure = secure.and_then(|name| find(&name));
        secure.or_else(|| find(&self.cookie))
    }

    pub fn set_cookie(&self, scheme: Scheme, token: &str) -> String {
        self.cookie(scheme, token, COOKIE_LIFETIME)
    }

    /// One for each cookie that can come with a request.
    pub fn clear_cookies(&self, scheme: Scheme) -> Vec<String> {
        let schemes = match scheme {
            Scheme::Http => &[Scheme::Http][..],
            Scheme::Https => &[Scheme::Https, Scheme::Http],
        };
        let clear = |scheme: &Scheme| self.cookie(*scheme, "", Duration::ZERO);
        schemes.iter().map(clear).collect()
    }

    /// They must differ: over http a browser neither sends a `Secure` cookie nor lets
    /// one of the same name be set. With this prefix it takes the cookie only
    /// over https, and only from this host.
    fn name(&self, scheme: Scheme) -> String {
        match scheme {
            Scheme::Http => self.cookie.clone(),
            Scheme::Https => format!("__Host-{}", self.cookie),
        }
    }

    /// Over http `Secure` is left out, because browsers would then drop the cookie.
    /// The tailnet encrypts that connection.
    fn cookie(&self, scheme: Scheme, value: &str, lifetime: Duration) -> String {
        let secure = match scheme {
            Scheme::Http => "",
            Scheme::Https => "; Secure",
        };
        format!(
            "{}={value}; Path=/; Max-Age={}; HttpOnly; SameSite=Strict{secure}",
            self.name(scheme),
            lifetime.as_secs()
        )
    }
}

/// Both kinds in use are ones that a form on another site cannot send.
pub(crate) fn require(headers: &HeaderMap, kind: &str) -> Result<(), WebError> {
    let is_right = single(headers, &CONTENT_TYPE)
        .and_then(|value| value.split(';').next())
        .is_some_and(|given| given.trim().eq_ignore_ascii_case(kind));
    if is_right {
        Ok(())
    } else {
        Err(WebError::Invalid(format!("the body must be {kind}")))
    }
}

/// `None` if the header is missing, repeated or not plain text.
fn single<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    values
        .next()
        .is_none()
        .then_some(value)
        .and_then(|value| value.to_str().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::Request;

    fn check(gate: &Gate, method: &str, headers: &[(&str, &str)]) -> Result<(), WebError> {
        let mut request = Request::builder().method(method).uri("/");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        gate.check(&request.body(()).unwrap().into_parts().0)
    }

    #[test]
    fn only_known_hosts_and_the_same_origin_pass() {
        let address = "100.64.0.1:8787".parse().unwrap();
        let gate = Gate::new(address, &["Station.example.ts.net.".into()]);
        for host in ["100.64.0.1:8787", "station.example.ts.net:8787"] {
            assert_eq!(check(&gate, "GET", &[("host", host)]), Ok(()));
            let origin = format!("http://{host}");
            let same = [("host", host), ("origin", origin.as_str())];
            assert_eq!(check(&gate, "POST", &same), Ok(()));
        }
        let good = ("host", "100.64.0.1:8787");
        for bad in [
            &[][..],
            &[("host", "evil.example:8787")],
            &[("host", "100.64.0.1")],
            &[good, good],
        ] {
            assert_eq!(check(&gate, "GET", bad), Err(WebError::WrongHost));
        }
        for origin in ["null", "https://100.64.0.1:8787", "http://100.64.0.1:9000"] {
            let headers = [good, ("origin", origin)];
            for method in ["GET", "POST"] {
                let result = check(&gate, method, &headers);
                assert_eq!(result, Err(WebError::WrongOrigin), "{origin}");
            }
        }
        assert_eq!(check(&gate, "POST", &[good]), Err(WebError::WrongOrigin));
    }

    #[test]
    fn https_has_its_own_origin_and_cookie() {
        let gate = Gate::new("100.64.0.1:8787".parse().unwrap(), &[]);
        let request = |scheme: Scheme, origin: &str, cookie: &str| {
            let request = Request::post("/").header("host", "100.64.0.1:8787");
            let request = request.header("origin", origin).header("cookie", cookie);
            let request = request.extension(scheme).body(()).unwrap();
            request.into_parts().0
        };
        for (scheme, origin, is_good) in [
            (Scheme::Https, "https://100.64.0.1:8787", true),
            (Scheme::Https, "http://100.64.0.1:8787", false),
            (Scheme::Http, "https://100.64.0.1:8787", false),
            (Scheme::Https, "https://100.64.0.1:47801", false),
            (Scheme::Https, "https://100.64.0.2:8787", false),
        ] {
            let checked = gate.check(&request(scheme, origin, ""));
            assert_eq!(checked.is_ok(), is_good, "{scheme:?} {origin}");
        }
        let both = "murmur-8787=a; __Host-murmur-8787=b";
        for (scheme, cookie, token) in [
            (Scheme::Http, both, Some("a")),
            (Scheme::Https, both, Some("b")),
            (Scheme::Https, "murmur-8787=a", Some("a")),
            // Nobody else could have set it, and no browser sends it.
            (Scheme::Http, "__Host-murmur-8787=b", None),
        ] {
            assert_eq!(gate.token(&request(scheme, "", cookie)), token);
        }
        let set = gate.set_cookie(Scheme::Https, "b");
        assert!(set.starts_with("__Host-murmur-8787=b; Path=/; ") && set.ends_with("; Secure"));
        assert!(!gate.set_cookie(Scheme::Http, "a").contains("Secure"));
        assert_eq!(gate.clear_cookies(Scheme::Http).len(), 1);
        assert_eq!(gate.clear_cookies(Scheme::Https).len(), 2);
    }

    #[test]
    fn only_this_machine_is_here() {
        let gate = Gate::new("100.64.0.1:8787".parse().unwrap(), &[]);
        for (from, is_here) in [
            ("100.64.0.1", true),
            ("::ffff:100.64.0.1", true),
            ("100.64.0.2", false),
            ("127.0.0.1", false),
        ] {
            assert_eq!(gate.is_here(from.parse().unwrap()), is_here, "{from}");
        }
    }

    #[test]
    fn default_ports_and_ipv6_are_understood() {
        let gate = Gate::new("[fd7a::1]:80".parse().unwrap(), &[]);
        assert_eq!(check(&gate, "GET", &[("host", "[fd7a::1]")]), Ok(()));
        assert_eq!(check(&gate, "GET", &[("host", "[fd7a::1]:80")]), Ok(()));
    }
}
