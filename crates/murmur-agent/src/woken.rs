//! Whether murmur began the turn that runs. Claude Code says `stop_hook_active` at the
//! end of such a turn too, as if the agent had been held back, and most tasks reach
//! their agent in this way. Without this note nobody would ever be reminded of one.
//!
//! The note is taken away when it is read. So each waking leads to at most one more
//! reminder, and where there is no place for it, to none.

use std::{fs, path::PathBuf};

use murmur_client::instances::folder;

use crate::Context;

fn path(context: &Context) -> Option<PathBuf> {
    let folder = folder(&context.socket)?;
    Some(folder.join(format!("{}.woken", context.claude_pid?)))
}

pub(crate) fn note(context: &Context, session: &str) {
    let Some(path) = path(context) else { return };
    if let Some(folder) = path.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let _ = fs::write(path, session);
}

/// Whether murmur woke this session for the turn that ends now.
pub(crate) fn take(context: &Context, session: &str) -> bool {
    let Some(path) = path(context) else {
        return false;
    };
    let is_noted = fs::read_to_string(&path).is_ok_and(|noted| noted == session);
    // If it stayed, it would hold the agent back again and again.
    fs::remove_file(path).is_ok() && is_noted
}
