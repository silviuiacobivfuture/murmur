//! What a machine shows at its old address after the page moved to another one:
//! where it is now, and nothing of any session.

use std::sync::{Arc, Mutex, PoisonError};

use hyper::{Request, http::request::Parts};
use murmur_core::{Diagnostic, Label};
use serde::Serialize;

use crate::{
    Config, Phones, Server, WebError, assets,
    gate::Gate,
    respond::{self, Response},
    server::{Site, accept, bind},
    squeeze::squeeze,
    visits::Visits,
};

/// Long enough to read where it leads.
const LEAD_AFTER_SECS: u32 = 3;

/// Where the page is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signpost {
    pub machine: Label,
    /// Its address, if somebody can be reached there.
    pub url: Option<String>,
}

pub(crate) struct Post {
    gate: Gate,
    pub(crate) phones: Arc<Phones>,
    pub(crate) visits: Visits,
    to: Mutex<Signpost>,
}

/// For a page that is still open from before.
#[derive(Serialize)]
struct Moved {
    code: &'static str,
    message: String,
    why: String,
    fix: String,
    machine: Label,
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
            to: Mutex::new(to.checked()),
        });
        let site = Site::Post(post);
        Ok(Self {
            address,
            tasks: vec![tokio::spawn(accept(listener, site.clone()))],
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
        let is_address = |url: &String| {
            let host = url.strip_prefix("http://");
            let known = |c: char| c.is_ascii_alphanumeric() || ".:-[]".contains(c);
            host.map(|host| host.strip_suffix('/').unwrap_or(host))
                .is_some_and(|host| !host.is_empty() && host.chars().all(known))
        };
        self.url = self.url.filter(is_address);
        self
    }
}

impl Post {
    pub(crate) fn to(&self) -> Signpost {
        self.lock().clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Signpost> {
        self.to.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The body plays no part here.
    pub(crate) fn answer<B>(&self, request: Request<B>) -> Response {
        let (parts, _) = request.into_parts();
        let mut response = self.route(&parts).unwrap_or_else(|error| match error {
            WebError::Moved(_) => self.moved(&error),
            error => respond::error(&error),
        });
        squeeze(&parts.headers, &mut response);
        respond::protect(response.headers_mut());
        response
    }

    fn route(&self, parts: &Parts) -> Result<Response, WebError> {
        self.gate.check(parts)?;
        match parts.uri.path() {
            "/" | "/herdr" => Ok(respond::bytes(
                "text/html; charset=utf-8",
                self.to().page().into_bytes(),
            )),
            // Its script would only ask for what is not here.
            path @ ("/page.css" | "/sans.woff" | "/icon.svg" | "/icon.png") => {
                assets::find(path, &parts.headers).ok_or(WebError::NotOffered)
            }
            path if path.starts_with("/api/") => Err(WebError::Moved(self.to().machine)),
            _ => Err(WebError::NotOffered),
        }
    }

    fn moved(&self, error: &WebError) -> Response {
        let Signpost { machine, url } = self.to();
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
        let machine = &self.machine;
        let (lead, link) = match &self.url {
            Some(url) => (
                format!("<meta http-equiv=\"refresh\" content=\"{LEAD_AFTER_SECS};url={url}\">\n"),
                format!(
                    "<p class=\"note\">It opens by itself in a moment. A device that was never \
                     paired there needs a new code.</p>\n\
                     <a class=\"button primary\" href=\"{url}\">Open it on {machine}</a>"
                ),
            ),
            None => (
                String::new(),
                format!(
                    "<p class=\"note\">{machine} cannot be reached at the moment. Reload this \
                     page to try again.</p>"
                ),
            ),
        };
        format!(
            "<!DOCTYPE html>\n<html lang=\"en\" data-theme=\"dark\">\n<head>\n\
             <meta charset=\"utf-8\">\n<title>murmur</title>\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{lead}\
             <link rel=\"icon\" href=\"/icon.svg\" type=\"image/svg+xml\">\n\
             <link rel=\"stylesheet\" href=\"/page.css\">\n</head>\n<body class=\"outside\">\n\
             <main class=\"welcome\"><div class=\"card\">\n\
             <h1 class=\"title\">The page is on {machine} now</h1>\n{link}\n\
             </div></main>\n</body>\n</html>\n"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(url: &str) -> Signpost {
        let machine = "laptop".parse().unwrap();
        let url = Some(url.into());
        Signpost { machine, url }.checked()
    }

    #[test]
    fn it_leads_only_to_addresses() {
        for good in ["http://100.64.0.2:47801/", "http://[fd7a::1]:47801"] {
            assert_eq!(to(good).url.as_deref(), Some(good));
            assert!(to(good).page().contains(&format!("href=\"{good}\"")));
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
        }
        let page = to("").page();
        assert!(page.contains("The page is on laptop now"));
        assert!(!page.contains("refresh") && !page.contains("href=\"http"));
    }
}
