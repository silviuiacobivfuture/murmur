//! Tells the daemon where Claude Code keeps the transcript of this instance.

use std::path::PathBuf;

use murmur_proto::Request;

use crate::hook::Input;

/// `None` if Claude Code did not say. Whether the path can be right is checked
/// by the daemon, which reads the file.
#[allow(dead_code, reason = "sent once the daemon can read transcripts")]
pub(crate) fn request(input: &Input) -> Option<Request> {
    let path = input.transcript_path.as_deref()?;
    (!path.is_empty()).then(|| Request::Transcript {
        claude_session: input.session_id.clone(),
        path: PathBuf::from(path),
    })
}
