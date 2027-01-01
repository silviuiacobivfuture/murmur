//! Builds responses. Every one gets the same protective headers.

use std::{convert::Infallible, io};

use http_body_util::{BodyExt, Empty, Full, combinators::UnsyncBoxBody};
use hyper::{
    HeaderMap, StatusCode,
    body::Bytes,
    header::{
        CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderName, HeaderValue,
        REFERRER_POLICY, RETRY_AFTER, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
    },
};
use murmur_client::ClientError;
use murmur_view::ViewError;
use serde::Serialize;

use crate::{WebError, assets, squeeze::Whole};

pub(crate) type Body = UnsyncBoxBody<Bytes, io::Error>;
pub(crate) type Response = hyper::Response<Body>;

/// Only this server's own files, and no way to turn text into code or markup. The
/// page may also ask other machines whether they serve it now (`passes::here`),
/// on murmur's port. Which ones those are is not known here for long: a browser
/// keeps the page.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
    img-src 'self'; media-src 'self'; font-src 'self'; connect-src 'self' http://*:47801 https://*:47801; manifest-src 'self'; base-uri 'none'; \
    form-action 'none'; frame-ancestors 'none'; \
    require-trusted-types-for 'script'; trusted-types 'none'";

pub(crate) fn protect(headers: &mut HeaderMap) {
    const RESOURCE_POLICY: HeaderName = HeaderName::from_static("cross-origin-resource-policy");
    for (name, value) in [
        (CONTENT_SECURITY_POLICY, POLICY),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (REFERRER_POLICY, "no-referrer"),
        (X_FRAME_OPTIONS, "DENY"),
        (RESOURCE_POLICY, "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    // Only the page's own files may be kept, and they say so themselves.
    headers
        .entry(CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
}

/// Names the version of the page. One that a browser kept knows from it that it
/// is old.
pub(crate) fn name_version(headers: &mut HeaderMap) {
    const VERSION: HeaderName = HeaderName::from_static("x-murmur-page");
    if let Ok(version) = HeaderValue::from_str(assets::version()) {
        headers.insert(VERSION, version);
    }
}

/// Lets the browser keep a file that is the same for everybody.
pub(crate) fn cached(mut response: Response) -> Response {
    let week = HeaderValue::from_static("private, max-age=604800");
    response.headers_mut().insert(CACHE_CONTROL, week);
    response
}

pub(crate) fn bytes(kind: &'static str, content: impl Into<Bytes>) -> Response {
    with_body(
        kind,
        Full::new(content.into()).map_err(never).boxed_unsync(),
    )
}

pub(crate) fn with_body(kind: &'static str, body: Body) -> Response {
    let mut response = Response::new(body);
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(kind));
    response
}

pub(crate) fn json(value: &impl Serialize) -> Result<Response, WebError> {
    let text = serde_json::to_vec(value).map_err(|error| WebError::Io(error.to_string()))?;
    let text = Bytes::from(text);
    let mut response = bytes("application/json", text.clone());
    response.extensions_mut().insert(Whole(text));
    Ok(response)
}

pub(crate) fn done() -> Response {
    let mut response = Response::new(Empty::new().map_err(never).boxed_unsync());
    *response.status_mut() = StatusCode::NO_CONTENT;
    response
}

/// A failure in the same form the daemon uses.
pub(crate) fn error(error: &WebError) -> Response {
    let mut response = json(&error.failure()).unwrap_or_else(|_| done());
    *response.status_mut() = status(error);
    if let WebError::Throttled { retry_after_secs } = error {
        response
            .headers_mut()
            .insert(RETRY_AFTER, HeaderValue::from(*retry_after_secs));
    }
    response
}

pub(crate) fn status(error: &WebError) -> StatusCode {
    match error {
        WebError::NotPaired => StatusCode::UNAUTHORIZED,
        WebError::BadCode
        | WebError::BadPass
        | WebError::Unsigned
        | WebError::WrongHost
        | WebError::WrongOrigin => StatusCode::FORBIDDEN,
        WebError::NotOffered | WebError::UnknownItem => StatusCode::NOT_FOUND,
        WebError::View(ViewError::NoPage) => StatusCode::NOT_FOUND,
        WebError::View(ViewError::Io(_)) => StatusCode::INTERNAL_SERVER_ERROR,
        WebError::View(_) => StatusCode::UNPROCESSABLE_ENTITY,
        WebError::Invalid(_) => StatusCode::BAD_REQUEST,
        WebError::TooLarge(_) => StatusCode::PAYLOAD_TOO_LARGE,
        WebError::Throttled { .. } | WebError::Busy => StatusCode::TOO_MANY_REQUESTS,
        WebError::TooManyPhones
        | WebError::UnknownUpload
        | WebError::KeyKnown
        | WebError::Locked
        | WebError::Elsewhere(_)
        | WebError::Moved(_)
        | WebError::FirstPin
        | WebError::OnlyHere(_)
        | WebError::Daemon(ClientError::Refused(_)) => StatusCode::CONFLICT,
        WebError::NoSpace => StatusCode::INSUFFICIENT_STORAGE,
        WebError::Daemon(_) | WebError::TooSlow => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub(crate) fn never(error: Infallible) -> io::Error {
    match error {}
}
