//! What follows once the Human accepted: this machine writes the choice, waits
//! until the new one has the role, and takes it back if that does not happen.

use std::time::{Duration, Instant};

use murmur_core::MachineId;
use murmur_engine::{Asked, Engine, EngineError, MainChoice};
use murmur_proto::{EntryId, Role, RoleEnd};

use super::close;
use crate::{
    DaemonError, RoleError,
    house::House,
    hub::{Hub, lock, now},
    main_role::{self, Reach, reach},
};

/// A role on its way.
#[derive(Clone)]
pub(super) struct Moving {
    pub(super) request: EntryId,
    pub(super) to: MachineId,
    pub(super) since: Instant,
    before: Before,
}

/// What to go back to.
#[derive(Clone)]
enum Before {
    Main(Option<MainChoice>),
    Home(MachineId),
}

/// Gives the role to the receiver. Under one lock with the log, so that no
/// refusal can come in between.
pub(super) fn begin(house: &House, hub: &Hub, asked: &Asked) -> Result<(), DaemonError> {
    let moving = hub.update(|engine| {
        let now_open = engine.roles_asked().into_iter();
        let mut same = now_open.filter(|open| open.id == asked.id);
        let Some(open) = same.next() else {
            return Err(EngineError::RequestEnded);
        };
        // Something was said since. It is looked at again at once.
        if open != *asked {
            return Err(EngineError::RequestEnded);
        }
        let before = match asked.role {
            Role::Main => {
                let before = engine.main_choice();
                engine.give_main(asked.to, now())?;
                Before::Main(before)
            }
            Role::Home => {
                engine.choose_home(asked.to, now())?;
                Before::Home(asked.holder)
            }
        };
        Ok(Moving {
            request: asked.id,
            to: asked.to,
            since: Instant::now(),
            before,
        })
    })?;
    let mut state = lock(&house.takeover.0);
    state.moving.insert((hub.key.id(), asked.role), moving);
    Ok(())
}

/// Whom the log names now.
fn named(engine: &Engine, role: Role) -> Option<MachineId> {
    match role {
        Role::Main => engine.main_choice().map(|choice| choice.main),
        Role::Home => engine.home_choice(),
    }
}

/// Whether the new one says that it has the role.
fn has_it(hub: &Hub, role: Role, to: MachineId, chosen: Option<EntryId>) -> bool {
    let is_own = to == hub.key.id();
    let facts = match is_own {
        true => Some(lock(&hub.fleet.roles).clone()),
        false => match reach(hub, to, Duration::MAX) {
            Reach::Direct(facts) | Reach::Through(facts) => facts,
            Reach::Gone | Reach::Silent => None,
        },
    };
    facts.is_some_and(|facts| match role {
        Role::Main => facts.serving && facts.under == chosen,
        Role::Home => is_own || facts.home == Some(to),
    })
}

/// Looks at a role that this machine gave away.
pub(super) async fn look(house: &House, hub: &Hub, role: Role) -> Result<(), DaemonError> {
    let key = (hub.key.id(), role);
    let Some(moving) = lock(&house.takeover.0).moving.get(&key).cloned() else {
        return Ok(());
    };
    let (now_named, chosen) = hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((named(engine, role), engine.main_chosen()))
    })?;
    let end = if now_named != Some(moving.to) {
        RoleEnd::Overtaken
    } else if has_it(hub, role, moving.to, chosen) {
        RoleEnd::Done
    } else if moving.since.elapsed() >= house.timing.report_in {
        RoleEnd::Failed
    } else {
        return Ok(());
    };
    if end == RoleEnd::Failed {
        // It stays noted if this fails, and is tried again.
        match moving.before {
            Before::Main(before) => main_role::take_back(house, before).await?,
            Before::Home(home) => hub.update(|engine| engine.choose_home(home, now()))?,
        }
        hub.problem(&RoleError::Failed.into());
    }
    lock(&house.takeover.0).moving.remove(&key);
    close(hub, moving.request, end);
    Ok(())
}
