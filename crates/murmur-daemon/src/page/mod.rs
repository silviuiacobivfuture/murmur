//! The page on all machines of the Human. Each of them answers at its own address: one
//! serves the page, and the others send the browser there. No machine is the main one.
//! They find out by themselves which one serves (`rule`), or the Human picks it
//! (`choice`), and when it is gone another one goes on within seconds.
//!
//! All of it is in the group of the Human's machines, so the rooms they are in do not
//! matter. A machine of a guest is in no such group: it never serves the page, and gets
//! neither the devices nor a key.
//!
//! - `around`: what this machine knows of the others.
//! - `rule`: what this machine does, as a function of what is known.
//! - `mind`: what this machine keeps in mind between two looks.
//! - `choice`: what the Human wants.
//! - `sign`, `pause`: signing in with the password of murmur.

mod around;
mod choice;
mod mind;
mod pause;
mod rule;
mod sign;

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_proto::{PageAsk, PageInfo, PageMachine, PageRank, PhoneId, RoleFacts, SignIn};
use murmur_web::Signpost;
use tokio::task::block_in_place;

use self::{
    around::{Other, Picture},
    mind::Mind,
    rule::{Part, Seat, View},
};
pub(crate) use self::{
    choice::carry_over,
    sign::{facts, heard, signed_in},
};
use crate::{
    DaemonError, PageError,
    clients::By,
    house::House,
    hub::{Hub, lock},
    log::events,
    phones,
    profile::{PAGE, PAGE_OFF},
    seen::machines,
    web::{self, Show},
};

/// Several things often change at once.
const TOGETHER: Duration = Duration::from_millis(100);
/// The page is tried again after this long, since the tailnet can come up after
/// the daemon does.
const RETRY: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct State {
    mind: tokio::sync::Mutex<Mind>,
    /// What the last look found.
    picture: Mutex<Picture>,
    /// Whether it has a battery. Nobody waits for that: Windows needs many seconds.
    portable: Arc<OnceLock<bool>>,
    /// Held while a password from the page is compared.
    checking: tokio::sync::Mutex<()>,
}

/// Where the page is kept: who may open it, and which machine serves it. That is the group
/// of the Human's machines, or a room as long as there is no password.
pub(crate) fn home(house: &House) -> Arc<Hub> {
    let group = house.own.group();
    group.unwrap_or_else(|| web::room(house).hub.clone())
}

/// Looks at once when a machine comes or goes, often while the page is on its way, and
/// else every `Timing::look`.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    let portable = house.page_state.portable.clone();
    std::thread::spawn(move || portable.set(murmur_machine::has_battery()));
    loop {
        changes.borrow_and_update();
        let looked = look(&house, &mut *house.page_state.mind.lock().await).await;
        let every = house.timing.look;
        let pause = match looked {
            Ok(true) => every.min(house.timing.page_gone / 10),
            Ok(false) => every,
            Err(_) => every.min(RETRY),
        };
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            changed = changes.changed() => match changed {
                Ok(()) => tokio::time::sleep(TOGETHER.min(pause)).await,
                Err(_) => return,
            },
        }
    }
}

/// Whether something is about to change, so the next look is soon. An error if the page
/// should be here and could not start.
async fn look(house: &House, mind: &mut Mind) -> Result<bool, DaemonError> {
    let hub = home(house);
    let places = house.rooms().into_iter().chain(house.own.places());
    for other in places.filter(|other| !Arc::ptr_eq(&other.hub, &hub)) {
        web::stop(&other.hub).await;
    }
    if !hub.is_in_room() || hub.is_removed() {
        web::stop(&hub).await;
        // Another machine of the Human sent this one away, so no device opens anything here.
        if hub.is_removed() {
            block_in_place(|| hub.web.phones.shut_out(|_| true))?;
        }
        *mind = Mind::default();
        tell(house, RoleFacts::default(), Picture::default(), "");
        return Ok(false);
    }
    let instant = Instant::now();
    mind.enter(house, &hub)?;
    mind.portable = house.page_state.portable.get().is_some_and(|it| *it);
    mind.wake(&house.timing, instant);
    phones::bring(house, &hub)?;
    let (chosen, choice) = choice::of(house, &hub)?;
    note_off(house, !choice.on)?;
    if choice.on {
        web::claim(house, &web::room(house).hub)?;
    }

    let names = hub.with(|active| Ok::<_, DaemonError>(machines(active)))?;
    let own = hub.key.id();
    let others = names.keys().filter(|id| **id != own);
    let others: BTreeMap<_, _> = others.map(|id| (*id, Other::look(&hub, *id))).collect();
    mind.meet(&others, &house.timing, instant);
    let rank = PageRank {
        since: mind.since.unwrap_or(0),
        portable: mind.portable,
        reaches: others.values().filter(|other| other.is_there).count(),
        up: mind.up_at,
    };
    let seats: Vec<_> = others.iter().map(|(id, other)| other.seat(*id)).collect();
    let mut view = View {
        choice: &choice,
        own: Seat {
            id: own,
            good: true,
            serves: mind.since,
            rank,
        },
        others: &seats,
        is_steady: mind.up(instant) >= house.timing.page_steady || chosen > mind.up_at,
        quiet: Duration::ZERO,
        gone: house.timing.page_gone,
    };
    view.quiet = mind.quiet(view.holder().is_some(), instant);
    let part = view.part();
    let holder = view.holder().map(|seat| seat.id).filter(|id| *id != own);
    let why = mind.why(&choice, own, &names);

    let mut picture = Picture {
        on: choice.on,
        holder,
        since: None,
        url: None,
        picked: choice.machine.filter(|id| names.contains_key(id)),
        machines: Vec::new(),
    };
    let machine = |(id, name): (&MachineId, &Label)| {
        let other = others.get(id);
        let machine = PageMachine {
            name: name.clone(),
            is_this: *id == own,
            online: *id == own || other.is_some_and(|other| other.is_there),
            url: match other {
                Some(other) => other.url.clone(),
                None => mind.url.clone(),
            },
            able: match other {
                Some(other) => other.facts.able,
                None => mind.able,
            },
            never: choice.never.contains(id),
        };
        (*id, machine)
    };
    picture.machines = names.iter().map(machine).collect();
    picture
        .machines
        .sort_by(|(_, a), (_, b)| (!a.is_this, &a.name).cmp(&(!b.is_this, &b.name)));
    let to = holder.and_then(|id| others.get(&id));
    let signpost = Signpost {
        machine: holder.and_then(|id| names.get(&id).cloned()),
        url: to.and_then(|to| to.url.clone()),
        secure_url: to.and_then(|to| to.facts.secure_url.clone()),
        waits: picture.info(own).nobody().unwrap_or_default(),
    };
    let what = match part {
        Part::Off => Show::Nothing,
        Part::Lead => Show::Signpost(signpost),
        Part::Serve => Show::Page,
    };
    let shown = mind.show(house, &hub, what).await;
    mind.remember(&hub)?;

    let facts = RoleFacts {
        page_url: mind.url.clone(),
        serving: mind.since.is_some(),
        able: mind.able,
        phones: hub.web.phones().len(),
        rooms: house.rooms().iter().filter(|r| r.hub.is_in_room()).count(),
        page: Some(PageRank {
            since: mind.since.unwrap_or(0),
            ..rank
        }),
        ..RoleFacts::default()
    };
    for (id, machine) in &mut picture.machines {
        if *id == own {
            (machine.url, machine.able) = (mind.url.clone(), mind.able);
        }
    }
    (picture.since, picture.url) = match (part, to) {
        (Part::Serve, _) if mind.since.is_some() => {
            picture.holder = Some(own);
            (mind.since, mind.url.clone())
        }
        (Part::Lead, Some(to)) => (to.since(), to.url.clone()),
        _ => {
            picture.holder = None;
            (None, None)
        }
    };
    let is_moving = choice.on && (picture.holder.is_none() || picture.picked != choice.machine)
        || choice.machine.is_some() && choice.machine != picture.holder;
    tell(house, facts, picture, &why);
    shown.map(|()| is_moving)
}

/// For screens.
pub(crate) fn info(house: &House) -> (PageInfo, Option<String>) {
    let hub = home(house);
    let picture = lock(&house.page_state.picture).clone();
    let info = PageInfo {
        new: sign::new(&hub),
        ..picture.info(hub.key.id())
    };
    (info, picture.url)
}

/// Devices that signed in, of which the Human said nothing yet.
pub(crate) fn sign_ins(house: &House) -> Vec<SignIn> {
    sign::new(&home(house))
}

/// Who serves the page now, as seen from here, by its key in the group.
pub(crate) fn holder(house: &House) -> Option<MachineId> {
    lock(&house.page_state.picture).holder
}

/// Tells other machines and screens, if something is new.
fn tell(house: &House, new: RoleFacts, picture: Picture, why: &str) {
    let fleet = &house.first().hub.fleet;
    let is_new = {
        let mut roles = lock(&fleet.roles);
        let new = RoleFacts {
            // Those belong to `start` and `trust`.
            start_allowed: roles.start_allowed,
            start: roles.start.clone(),
            asks_permission: roles.asks_permission,
            secure_url: roles.secure_url.clone(),
            trust: roles.trust.clone(),
            ..new
        };
        let is_new = *roles != new;
        if roles.serving != new.serving {
            events::page(house, new.serving, why);
        }
        *roles = new;
        is_new
    };
    let is_new = {
        let mut before = lock(&house.page_state.picture);
        let is_new = is_new || *before != picture;
        *before = picture;
        is_new
    };
    if is_new {
        house.changed();
    }
}

/// Turns the page on or off for all machines of the Human. The protection by a PIN can
/// move to another room once the page was turned off with the PIN of its own.
pub(crate) async fn set_page(house: &House, hub: &Hub, enabled: bool) -> Result<(), DaemonError> {
    // First, or a look that began before could note the room it found then.
    let mut mind = house.page_state.mind.lock().await;
    let is_on = choice::of(house, &home(house))?.1.on;
    // Without a PIN there is no protection that somebody could take away.
    if enabled && (!is_on || web::home(house, hub).is_ok()) {
        web::claim(house, hub)?;
    }
    web::home(house, hub)?;
    choice::set_on(house, enabled)?;
    look(house, &mut mind).await.map(|_| ())
}

/// The first machine of a new room serves the page at once. Not if the Human ever decided
/// about a page on this machine, nor if it is in another room: that one would be seen on
/// the page as well, and its PIN would not protect it.
pub(crate) async fn begin(house: &House) -> Result<(), DaemonError> {
    let rooms = house.rooms();
    let rooms = rooms.iter().filter(|room| room.hub.is_in_room()).count();
    let first = &house.first().hub.profile;
    let is_decided = first.load::<bool>(PAGE)?.is_some() || first.load(PAGE_OFF)? == Some(true);
    if rooms != 1 || is_decided {
        return Ok(());
    }
    let mut mind = house.page_state.mind.lock().await;
    let (at, _) = choice::of(house, &home(house))?;
    if at == 0 {
        choice::set_on(house, true)?;
    }
    look(house, &mut mind).await.map(|_| ())
}

/// Keeps on this machine whether the Human turned the page off, wherever that
/// was. So it stays off for good, until they turn it on.
fn note_off(house: &House, is_off: bool) -> Result<(), DaemonError> {
    let first = &house.first().hub.profile;
    let before = first.load::<bool>(PAGE_OFF)?;
    // Nobody decided anything yet.
    if before.is_none() && first.load::<bool>(PAGE)?.is_none() && is_off {
        return Ok(());
    }
    if before.unwrap_or(false) != is_off {
        block_in_place(|| first.save(PAGE_OFF, &is_off))?;
    }
    Ok(())
}

/// Whether the page can go to a machine now.
fn seen_as_there(hub: &Hub, id: MachineId, name: &Label) -> Result<(), DaemonError> {
    if id == hub.key.id() {
        return Ok(());
    }
    let other = Other::look(hub, id);
    match (other.is_there, other.facts.able) {
        (false, _) => Err(PageError::Away(name.clone()).into()),
        (true, false) => Err(PageError::Unable(name.clone()).into()),
        (true, true) => Ok(()),
    }
}

pub(crate) async fn handle(
    house: &House,
    hub: &Hub,
    ask: PageAsk,
    by: &By,
) -> Result<(), DaemonError> {
    match ask {
        // The page alone tells where somebody is, and lets them in.
        PageAsk::SignIn { .. } if !by.is_page => return Err(DaemonError::Locked),
        PageAsk::SignIn {
            password,
            name,
            from,
        } => return sign::check(house, password, &name, from).await,
        PageAsk::Known { device } => return sign::know(house, device),
        PageAsk::EndAll { keep } => {
            web::home(house, hub)?;
            return end_all(house, keep);
        }
        PageAsk::Move { to } => {
            web::home(house, hub)?;
            choice::move_to(house, to.as_ref())?;
        }
        PageAsk::Never { machine, never } => {
            web::home(house, hub)?;
            choice::never(house, &machine, never)?;
        }
    }
    let mut mind = house.page_state.mind.lock().await;
    look(house, &mut mind).await.map(|_| ())
}

fn end_all(house: &House, keep: Option<PhoneId>) -> Result<(), DaemonError> {
    let hub = home(house);
    // A device without an ID could not be kept.
    block_in_place(|| hub.web.phones.identify())?;
    let here = hub.web.phones.list().into_iter().filter_map(|one| one.id);
    let known = hub.with(|active| Ok::<_, DaemonError>(active.engine.phones()))?;
    let mut all: Vec<_> = here.chain(known.into_iter().map(|(id, _)| id)).collect();
    all.retain(|id| Some(*id) != keep);
    phones::end(house, &all)?;
    events::ended_all(&hub, all.len());
    Ok(())
}
