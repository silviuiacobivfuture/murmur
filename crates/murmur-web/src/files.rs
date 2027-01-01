//! The four ways to get a file: to save it, as a small picture, for the viewer, and to
//! play it.

use hyper::http::request::Parts;

use crate::{
    WebError, daemon::Daemon, phones::Paired, pictures, respond::Response, routes::Context,
};

pub(crate) async fn send(
    context: &Context,
    daemon: &Daemon,
    path: &str,
    parts: &Parts,
    paired: Paired,
) -> Result<Response, WebError> {
    let files = (&context.downloads, &context.uploads);
    if let Some(hash) = path.strip_prefix("/api/file/") {
        return context.downloads.send(daemon, hash, paired).await;
    }
    if let Some(wanted) = path.strip_prefix("/api/picture/") {
        return pictures::send(daemon, wanted).await;
    }
    if let Some(wanted) = path.strip_prefix("/api/view/") {
        let wanted = (wanted, parts.uri.query());
        return context.views.send(daemon, files, wanted, paired).await;
    }
    if let Some(wanted) = path.strip_prefix("/api/media/") {
        let wanted = (wanted, &parts.headers);
        return context.media.send(daemon, files, wanted, paired).await;
    }
    Err(WebError::NotOffered)
}
