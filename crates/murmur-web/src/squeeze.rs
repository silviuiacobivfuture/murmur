//! Makes answers smaller, for phones on slow links.

use std::io::Write;

use flate2::{Compression, write::GzEncoder};
use http_body_util::{BodyExt, Empty, Full};
use hyper::{
    HeaderMap, StatusCode,
    body::Bytes,
    header::{
        ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, ETAG, HeaderName, HeaderValue,
        IF_NONE_MATCH, VARY,
    },
};

use crate::respond::{Response, never};

/// Smaller answers fit in one packet anyway.
const WORTHWHILE: usize = 1_000;

/// The complete body of an answer that may be compressed.
#[derive(Clone)]
pub(crate) struct Whole(pub Bytes);

pub(crate) fn gzip(content: &[u8], level: Compression) -> Option<Bytes> {
    let mut encoder = GzEncoder::new(Vec::new(), level);
    encoder.write_all(content).ok()?;
    Some(encoder.finish().ok()?.into())
}

/// Whether a list such as `gzip, deflate` or `"a", "b"` has an item.
fn lists(headers: &HeaderMap, name: HeaderName, wanted: &[u8]) -> bool {
    let values = headers.get_all(name).into_iter();
    let mut items = values.flat_map(|value| value.as_bytes().split(|byte| *byte == b','));
    items.any(|item| item.trim_ascii() == wanted)
}

/// Compresses an answer if it is worth it and the browser can read it.
pub(crate) fn squeeze(asked: &HeaderMap, response: &mut Response) {
    let Some(Whole(content)) = response.extensions_mut().remove() else {
        return;
    };
    if content.len() >= WORTHWHILE
        && lists(asked, ACCEPT_ENCODING, b"gzip")
        && let Some(small) = gzip(&content, Compression::fast())
    {
        replace(response, small);
    }
}

fn replace(response: &mut Response, small: Bytes) {
    *response.body_mut() = Full::new(small).map_err(never).boxed_unsync();
    let headers = response.headers_mut();
    headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    headers.insert(VARY, HeaderValue::from_static("accept-encoding"));
}

/// A part of the page, which stays the same until murmur is updated.
pub(crate) struct Lasting {
    small: Option<Bytes>,
    /// Names exactly this content.
    tag: Option<HeaderValue>,
}

impl Lasting {
    pub(crate) fn new(content: &[u8]) -> Self {
        let small = gzip(content, Compression::best());
        Self {
            small: small.filter(|small| small.len() < content.len()),
            ..Self::packed(content)
        }
    }

    /// For content that is compressed already.
    pub(crate) fn packed(content: &[u8]) -> Self {
        let tag = format!("\"{}\"", &blake3::hash(content).to_hex()[..16]);
        Self {
            small: None,
            tag: HeaderValue::from_str(&tag).ok(),
        }
    }

    /// Sends it only if the browser does not have it. The browser always asks,
    /// so an update of murmur shows at once.
    pub(crate) fn prepare(&self, asked: &HeaderMap, mut response: Response) -> Response {
        let Some(tag) = &self.tag else {
            return response;
        };
        let headers = response.headers_mut();
        headers.insert(ETAG, tag.clone());
        headers
            .entry(CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("private, no-cache"));
        if lists(asked, IF_NONE_MATCH, tag.as_bytes()) {
            *response.status_mut() = StatusCode::NOT_MODIFIED;
            *response.body_mut() = Empty::new().map_err(never).boxed_unsync();
        } else if let Some(small) = &self.small
            && lists(asked, ACCEPT_ENCODING, b"gzip")
        {
            replace(&mut response, small.clone());
        }
        response
    }
}
