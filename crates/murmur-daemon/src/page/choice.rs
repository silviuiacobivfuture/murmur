//! What the Human wants about the page: whether there is one, on which machine, and where
//! never. It is the same on all of their machines, and the latest choice wins.

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_proto::PageChoice;

use super::{home, seen_as_there};
use crate::{
    DaemonError, PageError,
    house::House,
    hub::{Hub, now},
    own,
    profile::{PAGE, PAGE_OFF},
    shared::{self, MAX_AHEAD, Stamped},
    web,
};

/// As JSON, so that later versions can add to it.
const NAME: &str = "page_choice";
/// Of a choice that nobody made since 0.9. Any real one is later.
const FROM_BEFORE: u64 = 1;

pub(super) fn load(engine: &Engine) -> Result<Option<Stamped<PageChoice>>, DaemonError> {
    let stored = shared::load::<String>(engine, NAME)?;
    let read = |(at, json): Stamped<String>| Some((at, serde_json::from_str(&json).ok()?));
    Ok(stored.and_then(read))
}

fn text(choice: &PageChoice) -> Result<String, DaemonError> {
    Ok(serde_json::to_string(choice).map_err(|_| EngineError::Internal)?)
}

/// The choice of now. The first time after an update it is made from what the log says: the
/// machine that served the page then goes on.
pub(super) fn of(house: &House, hub: &Hub) -> Result<Stamped<PageChoice>, DaemonError> {
    if let Some(stored) = hub.with(|active| load(&active.engine))? {
        return Ok(stored);
    }
    let Some(old) = from_before(house)? else {
        let off = PageChoice {
            on: false,
            ..PageChoice::default()
        };
        return Ok((0, off));
    };
    // Two machines can know different things about it. One that knows which it was wins.
    let at = FROM_BEFORE + u64::from(old.machine.is_some());
    let json = text(&old)?;
    hub.with(|active| shared::save(&active.engine, NAME, &(at, json)))?;
    Ok((at, old))
}

fn from_before(house: &House) -> Result<Option<PageChoice>, DaemonError> {
    let room = web::room(house);
    let first = &house.first().hub.profile;
    if room.hub.is_in_room() {
        let (stored, old) = room.hub.with(|active| {
            let engine = &active.engine;
            Ok::<_, DaemonError>((load(engine)?, engine.old_page()))
        })?;
        // It was made before this machine had a group.
        if let Some((_, stored)) = stored {
            return Ok(Some(PageChoice {
                machine: stored.machine.and_then(|id| own::in_group(house, id)),
                never: Vec::new(),
                ..stored
            }));
        }
        if let Some((on, machine)) = old {
            return Ok(Some(PageChoice {
                on,
                machine: own::in_group(house, machine),
                never: Vec::new(),
            }));
        }
    }
    let on = match (first.load(PAGE_OFF)?, first.load(PAGE)?) {
        (Some(true), _) | (None, Some(false)) => Some(false),
        (_, Some(true)) => Some(true),
        _ => None,
    };
    Ok(on.map(|on| PageChoice {
        on,
        ..PageChoice::default()
    }))
}

/// Takes over what another machine of the Human said, if it is newer.
pub(super) fn adopt(
    hub: &Hub,
    peer: MachineId,
    (at, new): &Stamped<PageChoice>,
) -> Result<(), DaemonError> {
    let new = (*at, text(new)?);
    let is_new = hub.with(|active| {
        let stored = shared::load::<String>(&active.engine, NAME)?;
        Ok::<_, DaemonError>(stored.is_none_or(|stored| stored < new))
    })?;
    if is_new && new.0 <= now().saturating_add(MAX_AHEAD) {
        hub.update_from(peer, |engine| shared::adopt(engine, NAME, &new, now()))?;
    }
    Ok(())
}

fn change(
    house: &House,
    action: impl FnOnce(&mut PageChoice) -> Result<(), DaemonError>,
) -> Result<(), DaemonError> {
    let hub = home(house);
    let (_, mut choice) = of(house, &hub)?;
    action(&mut choice)?;
    shared::change_here(&hub, NAME, text(&choice)?)
}

pub(super) fn set_on(house: &House, on: bool) -> Result<(), DaemonError> {
    change(house, |choice| {
        choice.on = on;
        Ok(())
    })
}

fn find(hub: &Hub, name: &Label) -> Result<MachineId, DaemonError> {
    hub.with(|active| Ok::<_, DaemonError>(active.engine.own_machine(name)?))
}

/// The page goes to this machine, or murmur picks one from now on.
pub(super) fn move_to(house: &House, to: Option<&Label>) -> Result<(), DaemonError> {
    let hub = home(house);
    let machine = to.map(|name| find(&hub, name)).transpose()?;
    if let (Some(name), Some(id)) = (to, machine) {
        seen_as_there(&hub, id, name)?;
    }
    change(house, |choice| {
        choice.on = true;
        choice.machine = machine;
        choice.never.retain(|id| Some(*id) != machine);
        Ok(())
    })
}

pub(super) fn never(house: &House, name: &Label, never: bool) -> Result<(), DaemonError> {
    let hub = home(house);
    let machine = find(&hub, name)?;
    let all = hub.with(|active| Ok::<_, DaemonError>(crate::seen::machines(active)))?;
    change(house, |choice| {
        choice
            .never
            .retain(|id| *id != machine && all.contains_key(id));
        if never {
            choice.never.push(machine);
            choice.never.sort();
            if choice.never.len() >= all.len() {
                return Err(PageError::LastOne.into());
            }
            choice.machine = choice.machine.filter(|id| *id != machine);
        }
        Ok(())
    })
}

/// What the Human chose after `began`, while this machine was between both groups. Which
/// machine they chose has another ID there, so only whether there is a page goes along.
pub(crate) fn carry_late(before: &Hub, after: &Hub, began: u64) -> Result<(), DaemonError> {
    let late = before.with(|active| load(&active.engine))?;
    let Some((_, late)) = late.filter(|(at, _)| *at >= began) else {
        return Ok(());
    };
    let known = after.with(|active| load(&active.engine))?;
    let mut choice = known.map_or_else(PageChoice::default, |(_, choice)| choice);
    if choice.on == late.on {
        return Ok(());
    }
    choice.on = late.on;
    shared::change_here(after, NAME, text(&choice)?)
}

/// This machine goes to another group. Whatever that one wants wins.
pub(crate) fn carry_over(before: &Hub, after: &Hub) -> Result<(), DaemonError> {
    let Some((_, choice)) = before.with(|active| load(&active.engine))? else {
        return Ok(());
    };
    let choice = PageChoice {
        on: choice.on,
        ..PageChoice::default()
    };
    let json = text(&choice)?;
    after.with(|active| match load(&active.engine)? {
        Some(_) => Ok(()),
        None => shared::save(&active.engine, NAME, &(FROM_BEFORE, json)),
    })
}
