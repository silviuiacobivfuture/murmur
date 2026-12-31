//! Starts a Claude, and makes it the lead once it reports in.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use murmur_core::Recipient;
use murmur_engine::{Draft, Engine, EngineError};
use murmur_proto::Sender;
use tokio::time::{Instant, sleep_until};

use super::{
    claude::{self, Runner},
    is_allowed,
    known::{self, Started},
    state::{Attempt, Stage, State, Wanted},
    summary,
};
use crate::{
    DaemonError, RoleError,
    contexts::prompt,
    guard,
    handover::Handed,
    house::House,
    hub::{Active, Hub, lock, now},
};

/// Claude Code moves longer text from hooks to a file. The hook adds who the new
/// one is and whom it can work with.
const HANDOVER: usize = 7_000;

/// Without a PIN, any program here could allow what the new one asks for.
pub(crate) fn require_pin(engine: &Engine) -> Result<(), DaemonError> {
    match guard::stored_pin(engine)?.1 {
        Some(_) => Ok(()),
        None => Err(RoleError::StartNeedsPin.into()),
    }
}

/// Whether to start it here, and in which folder. An order can come from any
/// machine of the Human, so nothing in it is believed.
pub(super) fn check(house: &House, hub: &Hub, wanted: &Wanted) -> Result<PathBuf, DaemonError> {
    if house.starter.is_none() {
        return Err(RoleError::StartUnsupported.into());
    }
    let is_allowed = is_allowed(house);
    let own = claude::own_folder(&house.folder)?;
    hub.with(|active| {
        let engine = &active.engine;
        if !is_allowed {
            let name = engine.last_name(engine.id()).ok_or(EngineError::Internal)?;
            return Err(RoleError::StartNotAllowed(name).into());
        }
        if !engine.is_owners() {
            return Err(EngineError::OwnerOnly.into());
        }
        require_pin(engine)?;
        if engine.last_lead().map(|lead| lead.chosen) != wanted.replaces {
            return Err(RoleError::StartOutdated.into());
        }
        let Some(folder) = &wanted.folder else {
            return Ok(own);
        };
        let is_known = *folder == *own.to_string_lossy()
            || engine.agents().iter().any(|agent| agent.folder == *folder);
        let folder = PathBuf::from(folder);
        match is_known && folder.is_absolute() && folder.is_dir() {
            true => Ok(folder),
            false => Err(DaemonError::from(RoleError::Folder)),
        }
    })
}

pub(super) fn begin(house: &Arc<House>, wanted: &Wanted) {
    let mut rooms = house.rooms().into_iter();
    let Some(room) = rooms.find(|room| room.hub.key.id() == wanted.machine) else {
        return;
    };
    let hub = room.hub.clone();
    let starts = &hub.fleet.starts;
    let claimed = check(house, &hub, wanted)
        .and_then(|folder| Ok(starts.claim(wanted, &folder)?.map(|key| (folder, key))));
    match claimed {
        Ok(Some((folder, key))) => {
            hub.changed();
            let house = house.clone();
            house.clone().spawn(async move {
                if let Err(error) = attempt(&house, &hub, &folder, &key).await
                    && hub.fleet.starts.fail(&key, &error)
                {
                    hub.problem(&error);
                }
                hub.changed();
            });
        }
        // Ordered twice.
        Ok(None) => {}
        Err(error) => {
            starts.refuse(wanted, &error);
            hub.problem(&error);
            hub.changed();
        }
    }
}

/// Starts a Claude and waits until it reports in. If it stays silent, it ends.
async fn attempt(house: &House, hub: &Hub, folder: &Path, key: &str) -> Result<(), DaemonError> {
    let starter = house.starter.as_ref().ok_or(RoleError::StartUnsupported)?;
    let until = Instant::now() + house.timing.start_silent;
    let mut changes = hub.changes.subscribe();
    let runner = Runner::prepare(starter, &house.folder, &house.socket).await?;
    let has_plugin = starter.has_plugin.clone();
    if !tokio::task::spawn_blocking(move || has_plugin())
        .await
        .unwrap_or(false)
    {
        return Err(RoleError::PluginMissing.into());
    }
    if !runner.is_logged_in().await {
        return Err(RoleError::NotLoggedIn.into());
    }
    let prompt = prompt::write(hub)?;
    let id = runner.begin(folder, key, prompt.as_ref()).await?;
    let starts = &hub.fleet.starts;
    loop {
        changes.borrow_and_update();
        if starts.has_reported(key) {
            return Ok(());
        }
        if !starts.waits_for(key) {
            break;
        }
        tokio::select! {
            _ = changes.changed() => {}
            () = sleep_until(until) => break,
        }
    }
    let error = RoleError::Silent.into();
    // From here on its key is worth nothing. It may have failed before that.
    if starts.fail(key, &error) {
        hub.problem(&error);
    } else if starts.has_reported(key) {
        return Ok(());
    }
    runner.stop(&id).await
}

/// What a Claude that starts has to know. Empty unless murmur started it here
/// to lead, which its key shows. It becomes the lead with this. Until it confirms
/// that it has it, it can ask again, also without the key, but only while it leads.
pub(crate) fn handover(
    house: &House,
    claude_session: &str,
    key: &str,
) -> Result<(String, Option<Handed>), DaemonError> {
    if let Some(room) = house.room_with(claude_session)
        && !room.hub.is_removed()
    {
        let unread = |active: &mut Active| summary::unread(&mut active.engine, claude_session);
        if let Some(text) = room.hub.with(unread)? {
            return Ok((text, Some(Handed::summary(&room.hub, claude_session))));
        }
    }
    let starts = &house.first().hub.fleet.starts;
    let machine = match &*lock(&starts.attempt) {
        Some(Attempt {
            machine,
            stage: Stage::Running { key: expected, .. },
            ..
        }) if expected == key => *machine,
        _ => return Ok(Default::default()),
    };
    let mut rooms = house.rooms().into_iter();
    let room = rooms.find(|room| room.hub.key.id() == machine);
    let Some(room) = room.filter(|_| claude::is_id(claude_session)) else {
        return Ok(Default::default());
    };
    let taken = room
        .hub
        .update(|engine| take_over(engine, starts, claude_session, key));
    if let Err(error) = &taken {
        starts.fail(key, error);
        room.hub.changed();
    }
    taken.map(|text| match text.is_empty() {
        true => (text, None),
        false => (text, Some(Handed::summary(&room.hub, claude_session))),
    })
}

/// Without a handover nobody becomes the lead.
fn take_over(
    engine: &mut Engine,
    starts: &State,
    claude_session: &str,
    key: &str,
) -> Result<String, DaemonError> {
    // Held to the end, so that it cannot be given up meanwhile.
    let mut attempt = lock(&starts.attempt);
    let Some(Attempt {
        replaces, stage, ..
    }) = attempt.as_mut()
    else {
        return Ok(String::new());
    };
    let folder = match stage {
        Stage::Running {
            key: expected,
            folder,
            ..
        } if expected == key => folder.clone(),
        _ => return Ok(String::new()),
    };
    if engine.last_lead().map(|lead| lead.chosen) != *replaces {
        return Err(RoleError::StartOutdated.into());
    }
    let text = engine.handover(HANDOVER)?;
    summary::save(engine, claude_session, &text)?;
    let old = engine.lead();
    let new = engine.enable_lead(claude_session, claude::NAME, &folder, now())?;
    let one = Started {
        claude_session: claude_session.to_owned(),
        folder: folder.to_string_lossy().into_owned(),
        ended: false,
    };
    if let Err(error) = known::add(engine, one) {
        let _ = engine.disable_agent(claude_session, now());
        return Err(error);
    }
    *stage = Stage::Reported(key.to_owned());
    if let Some(old) = old {
        let draft = Draft {
            text: format!(
                "{new} is the lead now, since you were away. Stop coordinating the \
                 others. If you know something about open work that is not in murmur's history, \
                 send it to {new}."
            ),
            ..Draft::default()
        };
        // If it is gone for good, there is nobody to tell.
        let _ = engine.send(Sender::User, &Recipient::Agent(old), draft, now());
    }
    Ok(text)
}
