//! Tells the daemon where Claude Code keeps the transcript of this instance.

use std::{path::PathBuf, time::Duration};

use murmur_client::Client;
use murmur_proto::Request;

use crate::{context::within, hook::Input};

/// The daemon only notes it. An old one that does not know this request must not
/// hold up Claude.
const LIMIT: Duration = Duration::from_millis(500);

/// Whether the path can be right is checked by the daemon, which reads the file.
/// Goes last on a connection, since a daemon that does not know the request ends
/// that. Nothing depends on it, so errors are ignored.
pub(crate) async fn tell(client: &mut Client, input: &Input) {
    let Some(request) = request(input) else {
        return;
    };
    let told = async { Ok(client.request(&request).await?) };
    let _ = within(LIMIT, told).await;
}

/// `None` if Claude Code did not say.
fn request(input: &Input) -> Option<Request> {
    let path = input.transcript_path.as_deref()?;
    (!path.is_empty()).then(|| Request::Transcript {
        claude_session: input.session_id.clone(),
        path: PathBuf::from(path),
    })
}
