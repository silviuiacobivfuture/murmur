//! What browsers say in a request, and what goes back to them.

use http_body_util::Full;
use hyper::{Response, StatusCode, body::Bytes, header};

pub type Answer = Response<Full<Bytes>>;

pub fn device(agent: &str) -> &'static str {
    let kinds = ["iPhone", "iPad", "Android", "Macintosh", "Windows", "Linux"];
    let found = kinds.iter().find(|kind| agent.contains(**kind));
    found.copied().unwrap_or("Another device")
}

pub fn field<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    let mut parts = query.split('&').filter_map(|part| part.split_once('='));
    parts.find(|(key, _)| *key == name).map(|(_, value)| value)
}

pub fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn with(kind: &'static str, body: impl Into<Bytes>) -> Answer {
    let mut answer = Response::new(Full::new(body.into()));
    let headers = answer.headers_mut();
    let fixed = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    for (name, value) in fixed {
        headers.insert(name, header::HeaderValue::from_static(value));
    }
    answer
}

pub fn script(text: &'static str) -> Answer {
    with("text/javascript; charset=utf-8", text)
}

pub fn png(bytes: &'static [u8]) -> Answer {
    with("image/png", bytes)
}

/// `other` is the one place besides its own that the page may ask.
pub fn page(html: String, other: &str) -> Answer {
    let mut answer = with("text/html; charset=utf-8", html);
    let policy = format!("default-src 'self'; connect-src 'self' {other}; frame-ancestors 'none'");
    if let Ok(policy) = policy.parse() {
        let name = header::CONTENT_SECURITY_POLICY;
        answer.headers_mut().insert(name, policy);
    }
    answer
}

pub fn plain(status: StatusCode, text: &str) -> Answer {
    let mut answer = with("text/plain; charset=utf-8", text.to_owned());
    *answer.status_mut() = status;
    answer
}
