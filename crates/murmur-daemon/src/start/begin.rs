//! Starts a Claude, in a window or in the background, and makes it an agent once
//! it reports in.

use std::{path::Path, sync::Arc};

use murmur_engine::{Engine, EngineError};
use murmur_proto::{Failure, StartStep, Tune};
use tokio::time::{Instant, sleep_until};

use super::{
    claude::Runner,
    known,
    open::Listed,
    places,
    state::{Wanted, What},
};
use crate::{
    DaemonError, RoleError, StartError,
    contexts::prompt::{self, Prompt},
    drive, guard,
    house::{House, Room},
    hub::Hub,
    own, route, router,
};

/// Without a PIN, any program here could allow what the new one asks for.
pub(crate) fn require_pin(engine: &Engine) -> Result<(), DaemonError> {
    match guard::stored_pin(engine)?.1 {
        Some(_) => Ok(()),
        None => Err(RoleError::StartNeedsPin.into()),
    }
}

/// Whether this machine starts agents at all.
pub(crate) fn check_open(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    if house.starter.is_none() {
        return Err(RoleError::StartUnsupported.into());
    }
    router::require_start(hub)
}

/// Whether to start it here. An order can come from any machine of the Human, so
/// nothing in it is believed.
pub(super) fn check(house: &House, hub: &Hub, wanted: &Wanted) -> Result<(), DaemonError> {
    check_open(house, hub)?;
    hub.with(|active| {
        let engine = &active.engine;
        if matches!(wanted.what, What::Lead { .. }) && !engine.is_owners() {
            return Err(EngineError::OwnerOnly.into());
        }
        match wanted.what {
            What::Lead { replaces, .. }
                if engine.last_lead().map(|lead| lead.chosen) != replaces =>
            {
                Err(RoleError::StartOutdated.into())
            }
            _ => Ok::<_, DaemonError>(()),
        }
    })
}

/// Begins what was checked. Returns its number, which `Facts::starts` has too.
/// `None` if the same is under way.
pub(super) fn begin(
    house: &Arc<House>,
    room: &Room,
    wanted: Wanted,
    folder: &Path,
) -> Result<Option<String>, DaemonError> {
    let hub = room.hub.clone();
    let Some(id) = hub.fleet.starts.claim(wanted, folder)? else {
        return Ok(None);
    };
    hub.changed();
    let (house, started) = (house.clone(), id.clone());
    house.clone().spawn(async move {
        if let Err(error) = attempt(&house, &hub, &started).await
            && hub.fleet.starts.fail(&started, Failure::from(&error))
        {
            hub.problem(&error);
        }
        hub.changed();
    });
    Ok(Some(id))
}

/// Does what was ordered in the log, or what follows from something else.
pub(super) fn begin_wanted(house: &Arc<House>, wanted: Wanted) {
    let mut rooms = house.rooms_and_group().into_iter();
    let Some(room) = rooms.find(|room| room.hub.key.id() == wanted.machine) else {
        return;
    };
    let hub = &room.hub;
    let lead = match wanted.what {
        What::Lead { replaces, .. } => Some(replaces),
        _ => None,
    };
    let begun = check(house, hub, &wanted)
        .and_then(|()| places::usable(house, hub, wanted.folder.as_deref(), false))
        .and_then(|folder| begin(house, &room, wanted, &folder));
    // Without an error it began, or was ordered twice.
    if let Err(error) = begun {
        if let Some(replaces) = lead {
            let starts = &hub.fleet.starts;
            starts.refuse(hub.key.id(), replaces, Failure::from(&error));
        }
        hub.problem(&error);
        hub.changed();
    }
}

/// Starts a Claude and waits until it reports in.
async fn attempt(house: &House, hub: &Hub, id: &str) -> Result<(), DaemonError> {
    let starter = house.starter.as_ref().ok_or(RoleError::StartUnsupported)?;
    let starts = &hub.fleet.starts;
    let job = |one: &mut super::state::Attempt| {
        (
            one.what.clone(),
            one.folder.clone(),
            one.key.clone(),
            one.window,
        )
    };
    let Some((mut what, folder, key, window)) = starts.with(id, job) else {
        return Ok(());
    };
    let runner = Runner::prepare(starter, &house.folder, &house.socket).await?;
    let has_plugin = starter.has_plugin.clone();
    let has_plugin = tokio::task::spawn_blocking(move || has_plugin()).await;
    if !has_plugin.unwrap_or(false) {
        return Err(RoleError::PluginMissing.into());
    }
    let is_logged_in = runner.is_logged_in().await;
    let note = |error: &DaemonError| starts.with(id, |one| one.note(Failure::from(error)));

    // One conversation can be open only once.
    let shown = match &what.clone() {
        What::Again {
            claude_session,
            name,
        } => {
            let found = runner.find(claude_session).await?;
            if found.is_some_and(|one| one.is_running()) {
                return Err(StartError::Online(address(hub, name)?).into());
            }
            None
        }
        What::Show {
            claude_session,
            name,
        } => {
            let found = runner.find(claude_session).await?;
            let short = found.filter(Listed::is_running).and_then(Listed::short);
            if short.is_none() {
                // It sleeps. In the window it wakes up, and stays there.
                what = What::Again {
                    claude_session: claude_session.clone(),
                    name: name.clone(),
                };
                starts.with(id, |one| one.what = what.clone());
            }
            short
        }
        What::Lead { .. } | What::New(_) => None,
    };

    let texts = match &what {
        What::Lead { .. } if own::is_group(hub) => router::write(hub, &starter.murmur)?,
        What::Lead { .. } | What::New(_) => prompt::write(hub)?,
        What::Again { claude_session, .. } => Prompt {
            file: None,
            router: None,
            marks: hub.with(|active| {
                Ok::<_, DaemonError>(known::marks_of(&active.engine, claude_session))
            })?,
        },
        What::Show { .. } => Prompt::default(),
    };
    starts.with(id, |one| one.marks = texts.marks.clone());
    let tune = match &what {
        What::Lead { .. } if texts.router.is_some() => {
            let (_, tune) = route::settings(house)?;
            tune.or(&Tune {
                model: Some(router::MODEL.into()),
                effort: None,
            })
        }
        What::Lead { tune, .. } => drive::with_defaults(hub, tune)?,
        What::New(agent) => drive::with_defaults(hub, &agent.tune())?,
        What::Again { claude_session, .. } => {
            hub.with(|active| Ok::<_, DaemonError>(drive::flags(&active.engine, claude_session)))?
        }
        What::Show { .. } => Tune::default(),
    };
    let mut in_window = false;
    if window {
        // What it asks in the window comes before a lock, which only hides it.
        let is_trusted = shown.is_some() || places::is_trusted(starter, &folder);
        if !is_logged_in {
            note(&StartError::LoginThere.into());
        } else if !is_trusted {
            note(&StartError::TrustThere.into());
        }
        let run = runner.in_window((&what, &tune), &folder, &key, shown.as_deref(), &texts)?;
        starts.offer(id, Some(run));
        match starts.desk.open(id).await {
            Ok(locked) => {
                in_window = true;
                starts.step(id, StartStep::Opened);
                if locked && is_logged_in && is_trusted {
                    note(&StartError::LockedScreen.into());
                }
                hub.changed();
            }
            Err(error) if starter.background && shown.is_none() => {
                // The window may still come, and must find nothing.
                starts.offer(id, None);
                starts.with(id, |one| one.window = false);
                let why = StartError::InBackground(error.to_string());
                note(&why.into());
            }
            Err(error) => return Err(error),
        }
    }
    let mut short = None;
    if !in_window {
        if !starter.background {
            return Err(StartError::NoBackground.into());
        }
        if !is_logged_in {
            return Err(RoleError::NotLoggedIn.into());
        }
        short = Some(runner.begin((&what, &tune), &folder, &key, &texts).await?);
        starts.step(id, StartStep::Running);
        hub.changed();
    }
    match (wait(house, hub, id, in_window).await, short) {
        (Some(error), Some(short)) => {
            // From here on its key is worth nothing. It may have failed before that.
            if starts.fail(id, Failure::from(&error)) {
                hub.problem(&error);
            } else if starts.has_joined(id) {
                return Ok(());
            }
            runner.stop(&short).await
        }
        // A window stays as it is: somebody may sit there.
        (Some(error), None) => Err(error),
        (None, _) => Ok(()),
    }
}

/// Waits until the new one joined. Returns why it did not. It can also have ended
/// for another reason, which is known then.
async fn wait(house: &House, hub: &Hub, id: &str, in_window: bool) -> Option<DaemonError> {
    let starts = &hub.fleet.starts;
    let began = Instant::now();
    let mut changes = hub.changes.subscribe();
    loop {
        changes.borrow_and_update();
        if starts.has_joined(id) {
            return None;
        }
        let silent = || DaemonError::from(RoleError::Silent);
        let Some(step) = starts.with(id, |one| one.step) else {
            return Some(silent());
        };
        let (until, error) = match (in_window, step) {
            (true, StartStep::Running) => {
                (house.timing.window_silent, StartError::WindowSilent.into())
            }
            (true, _) => (
                house.timing.window_opens,
                StartError::Window("nothing ran in it".into()).into(),
            ),
            (false, _) => (house.timing.start_silent, silent()),
        };
        tokio::select! {
            _ = changes.changed() => {}
            () = sleep_until(began + until) => return Some(error),
        }
    }
}

pub(super) fn address(
    hub: &Hub,
    agent: &murmur_core::Label,
) -> Result<murmur_core::Address, DaemonError> {
    let machine = hub
        .machine_name(hub.key.id())
        .ok_or(EngineError::Internal)?;
    Ok(murmur_core::Address {
        agent: agent.clone(),
        machine,
    })
}

/// The Claude in a window runs, or never will.
pub(super) fn ran(house: &House, id: &str, failure: Option<Failure>) {
    let starts = &house.first().hub.fleet.starts;
    match failure {
        Some(failure) => _ = starts.fail(id, failure),
        None => {
            starts.with(id, |one| {
                one.step = StartStep::Running;
                // Nothing reports in from there, and the agent is one already.
                if matches!(one.what, What::Show { .. }) {
                    one.joined();
                }
            });
        }
    }
    for room in house.rooms() {
        room.hub.changed();
    }
}
