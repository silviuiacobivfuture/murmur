//! What the Claude Code of an agent has beside its conversation. Its files say what is
//! there, and its Claude says how that stands now. Only its own machine reads them, and
//! what leaves here has no key in it.
//!
//! murmur writes no file of Claude Code itself where `claude` has a command for it. Keys
//! go to that command through its input, so no other program sees them.

mod change;
mod files;
mod memory;
mod servers;

use std::path::PathBuf;

use murmur_core::Label;
use murmur_proto::{ClaudeParts, DriveReply, DriveWay, MemoryFile};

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
        let memory = memory::infos(&places);
        let servers = servers::with_live(found, live.as_ref());
        Ok((servers, memory, unread, live))
    });
    let (servers, memory, unread, live) = found.await?;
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
        memory,
        unread,
        ..ClaudeParts::default()
    })
}

/// One of the files with instructions.
pub(super) async fn read(
    house: &House,
    hub: &Hub,
    agent: &Label,
    file: MemoryFile,
) -> Result<DriveReply, DaemonError> {
    find(hub, agent)?;
    let (places, _) = places(house, hub, agent)?;
    let (text, mark, path) = blocking(move || Ok(memory::open(&places, file))).await??;
    Ok(DriveReply::Memory { text, mark, path })
}

/// Only for a folder that is there, since `claude` runs in it.
fn is_folder(folder: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(folder);
    (folder.is_absolute() && folder.is_dir()).then_some(folder)
}
