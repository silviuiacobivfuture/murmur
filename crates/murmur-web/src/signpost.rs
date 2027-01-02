//! What a machine shows at its address while another one serves the page: it sends the
//! browser there, and shows nothing of any room. A device that is signed in here gets
//! a pass and is taken along. While no machine serves the page, it says so and looks again.

use std::{
    net::IpAddr,
    sync::{Arc, Mutex, PoisonError},
};

use hyper::{Method, Request, body::Incoming, http::request::Parts};
use murmur_core::{Diagnostic, Label};
use serde::Serialize;

use crate::{
    Config, Phones, Server, WebError, assets,
    daemon::Daemon,
    gate::{Gate, require},
    https::Scheme,
    limits::Attempts,
    passes,
    respond::{self, Response},
    routes::{JSON, MAX_BODY, read},
    server::{Site, accept, bind},
    signature::Signatures,
    squeeze::squeeze,
    visits::Visits,
};

/// How often a browser looks again while no machine serves the page.
const AGAIN_SECS: u32 = 3;

/// Where the page is now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signpost {
    /// `None` while no machine serves it.
    pub machine: Option<Label>,
    /// Its address, if somebody can be reached there.
    pub url: Option<String>,
    /// The same over https, if that machine has it.
    pub secure_url: Option<String>,
    /// Why no machine serves it, and what to do.
    pub waits: &'static str,
}

pub(crate) struct Post {
    gate: Gate,
    pub(crate) phones: Arc<Phones>,
    pub(crate) visits: Visits,
    attempts: Attempts,
    signatures: Signatures,
    daemon: Daemon,
    to: Mutex<Signpost>,
}

/// For a page that is still open from before.
#[derive(Serialize)]
struct Moved {
    code: &'static str,
    message: String,
    why: String,
    fix: String,
    machine: Option<Label>,
    url: Option<String>,
}

impl Server {
    /// Serves a signpost in place of the page. `config` is that of the page.
    pub async fn start_signpost(
        config: Config,
        phones: Arc<Phones>,
        to: Signpost,
    ) -> Result<Self, WebError> {
        let (listener, address) = bind(config.listen).await?;
        let post = Arc::new(Post {
            gate: Gate::new(address, &config.names),
            phones,
            visits: Visits::default(),
            attempts: Attempts::default(),
            signatures: Signatures::default(),
            daemon: Daemon {
                socket: config.daemon,
                pass: config.pass,
                room: None,
                open: None,
            },
            to: Mutex::new(to.checked()),
        });
        let site = Site::Post(post);
        Ok(Self {
            address,
            tasks: vec![tokio::spawn(accept(listener, site.clone(), config.https))],
            site,
        })
    }

    /// Lets a signpost lead somewhere else. The page itself ignores it.
    pub fn point(&self, to: Signpost) {
        if let Site::Post(post) = &self.site {
            *post.lock() = to.checked();
        }
    }
}

impl Signpost {
    /// The address comes from another machine and becomes a link.
    fn checked(mut self) -> Self {
        let is_address = |scheme: Scheme, url: &String| {
            let host = url.strip_prefix(scheme.prefix());
            let known = |c: char| c.is_ascii_alphanumeric() || ".:-[]".contains(c);
            host.map(|host| host.strip_suffix('/').unwrap_or(host))
                .is_some_and(|host| !host.is_empty() && host.chars().all(known))
        };
        self.url = self.url.filter(|url| is_address(Scheme::Http, url));
        let secure = self.secure_url;
        self.secure_url = secure.filter(|url| is_address(Scheme::Https, url));
        self
    }
}

impl Post {
    pub(crate) fn to(&self) -> Signpost {
        self.lock().clone()
    }

    /// Who came over https is sent there over https as well, if that is possible.
    fn to_over(&self, scheme: Scheme) -> Signpost {
        let to = self.to();
        let secure = to.secure_url.clone().filter(|_| scheme == Scheme::Https);
        Signpost {
            url: secure.or(to.url),
            ..to
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Signpost> {
        self.to.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) async fn answer(&self, from: IpAddr, request: Request<Incoming>) -> Response {
        let (mut parts, body) = request.into_parts();
        let scheme = Scheme::of(&parts.extensions);
        let routed = self.route(from, &mut parts, body).await;
        let mut response = routed.unwrap_or_else(|error| match error {
            WebError::Moved(_) => self.moved(&error, scheme),
            error => respond::error(&error),
        });
        squeeze(&parts.headers, &mut response);
        respond::name_version(response.headers_mut());
        respond::protect(response.headers_mut());
        response
    }

    async fn route(
        &self,
        from: IpAddr,
        parts: &mut Parts,
        body: Incoming,
    ) -> Result<Response, WebError> {
        self.gate.check(parts)?;
        let scheme = Scheme::of(&parts.extensions);
        let token = self.gate.token(parts).map(str::to_owned);
        let phones = &self.phones;
        let is_known = |token: &String| phones.authenticate(token).is_some();
        let is_signed_in = token.as_ref().is_some_and(is_known);
        match parts.uri.path() {
            // The page itself knows how to use a pass.
            "/" | "/herdr" if is_signed_in => assets::answer(parts).ok_or(WebError::NotOffered),
            "/" | "/herdr" => Ok(respond::bytes(
                "text/html; charset=utf-8",
                self.to_over(scheme).page().into_bytes(),
            )),
            "/api/nonce" if parts.method == Method::GET && is_signed_in => self.signatures.fresh(),
            "/api/passes" if parts.method == Method::POST && token.is_some() => {
                self.attempts.check(from)?;
                let token = token.unwrap_or_default();
                let Some(paired) = self.signatures.admit(phones, parts, &token)? else {
                    self.attempts.failed(from);
                    return Err(WebError::Moved(self.to().machine));
                };
                require(&parts.headers, JSON)?;
                let body = read(body, MAX_BODY).await?;
                paired.vouch(&body)?;
                passes::give(&self.daemon, &body, &paired, scheme).await
            }
            path if path.starts_with("/api/") => Err(WebError::Moved(self.to().machine)),
            _ => assets::answer(parts).ok_or(WebError::NotOffered),
        }
    }

    fn moved(&self, error: &WebError, scheme: Scheme) -> Response {
        let Signpost { machine, url, .. } = self.to_over(scheme);
        let moved = Moved {
            code: error.code(),
            message: error.to_string(),
            why: error.why(),
            fix: error.fix(),
            machine,
            url,
        };
        let mut response = respond::json(&moved).unwrap_or_else(|error| respond::error(&error));
        *response.status_mut() = respond::status(error);
        response
    }
}

impl Signpost {
    /// Labels and checked addresses contain nothing that means something in HTML.
    fn page(&self) -> String {
        let (again, title, text) = match (&self.machine, &self.url) {
            (Some(machine), Some(url)) => (
                format!("0;url={url}"),
                format!("{machine} serves the page"),
                format!(
                    "<p class=\"note\">It opens by itself.</p>\n\
                     <a class=\"button primary\" href=\"{url}\">Open it on {machine}</a>"
                ),
            ),
            _ => (
                AGAIN_SECS.to_string(),
                "No machine serves the page at the moment".into(),
                format!(
                    "<p class=\"note\">{}</p>\n<p class=\"note\">This page looks again every \
                     {AGAIN_SECS} seconds.</p>",
                    self.waits
                ),
            ),
        };
        format!(
            "<!DOCTYPE html>\n<html lang=\"en\" data-theme=\"dark\">\n<head>\n\
             <meta charset=\"utf-8\">\n<title>murmur</title>\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <meta http-equiv=\"refresh\" content=\"{again}\">\n\
             <link rel=\"icon\" href=\"/icon.svg\" type=\"image/svg+xml\">\n\
             <link rel=\"stylesheet\" href=\"/page.css\">\n</head>\n<body class=\"outside\">\n\
             <main class=\"welcome\"><div class=\"card\">\n\
             <h1 class=\"title\">{title}</h1>\n{text}\n\
             </div></main>\n</body>\n</html>\n"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(url: &str) -> Signpost {
        let machine = Some("laptop".parse().unwrap());
        let url = Some(url.into());
        let secure_url = url.clone();
        Signpost {
            machine,
            url,
            secure_url,
            waits: "Wait a moment.",
        }
        .checked()
    }

    #[test]
    fn it_leads_only_to_addresses() {
        for good in ["http://100.64.0.2:47801/", "http://[fd7a::1]:47801"] {
            assert_eq!(to(good).url.as_deref(), Some(good));
            assert_eq!(to(good).secure_url, None);
            let secure = good.replace("http", "https");
            assert_eq!(to(&secure).secure_url, Some(secure));
            let page = to(good).page();
            assert!(page.contains(&format!("href=\"{good}\"")), "{page}");
            assert!(
                page.contains(&format!("content=\"0;url={good}\"")),
                "{page}"
            );
        }
        for bad in [
            "javascript:alert(1)",
            "https://100.64.0.2/",
            "http://a/\"><script>",
            "http://100.64.0.2/x",
            "http://",
            "",
        ] {
            assert_eq!(to(bad).url, None, "{bad}");
            let secure = to(&bad.replace("http:", "https:")).secure_url;
            assert!(secure.is_none() || bad.starts_with("https:"), "{bad}");
        }
        let page = to("").page();
        assert!(page.contains("No machine serves the page") && page.contains("Wait a moment."));
        assert!(page.contains("content=\"3\"") && !page.contains("href=\"http"));
    }
}
