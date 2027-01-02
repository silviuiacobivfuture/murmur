//! What the Claude Code of an agent has beside its conversation. Its files say what is
//! there, and its Claude says how that stands now. Only its own machine reads them, and
//! what leaves here has no key in it.
//!
//! murmur writes no file of Claude Code itself where `claude` has a command for it. Keys
//! go to that command through its input, so no other program sees them.

mod change;
mod files;
mod servers;

use std::path::PathBuf;

use murmur_core::Label;
use murmur_proto::{ClaudeParts, DriveWay};

pub(crate) use self::change::{Yes, change};
use self::files::Places;
use super::{Here, find, mark};
use crate::{DaemonError, guard::blocking, house::House, hub::Hub};

/// The folder of an agent, as the files of Claude Code know it.
fn places(house: &House, hub: &Hub, agent: &Label) -> Result<(Places, String), DaemonError> {
    let folder = hub.with(|active| {
        let mut all = active.engine.agents().into_iter();
        let found = all.find(|one| one.name == *agent);
        Ok::<_, DaemonError>(found.map(|one| one.folder).unwrap_or_default())
    })?;
    Ok((Places::of(house, &folder)?, folder))
}

pub(super) async fn look(
    house: &House,
    hub: &Hub,
    agent: &Label,
) -> Result<ClaudeParts, DaemonError> {
    let Here { session, way, .. } = find(hub, agent)?;
    let (places, folder) = places(house, hub, agent)?;
    let known = hub.fleet.drive.known(&session).parts;
    let live = known.filter(|_| way == DriveWay::Live);
    let found = blocking(move || {
        let mut unread = Vec::new();
        let found = servers::found(&places, &mut unread);
        unread.sort();
        unread.dedup();
        Ok((servers::with_live(found, live.as_ref()), unread, live))
    });
    let (servers, unread, live) = found.await?;
    let is_live = live.is_some();
    let live = live.unwrap_or_default();
    Ok(ClaudeParts {
        conversation: mark(&session),
        folder,
        way,
        version: live.version,
        mode: live.mode,
        is_live,
        servers,
        unread,
        ..ClaudeParts::default()
    })
}

/// Only for a folder that is there, since `claude` runs in it.
fn is_folder(folder: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(folder);
    (folder.is_absolute() && folder.is_dir()).then_some(folder)
}
