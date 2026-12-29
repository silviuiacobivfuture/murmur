//! Who serves the page. The Human chose a main machine, or a rule names one.
//! When it is away, the first machine in the order that can stands in, and
//! gives the page back only when the Human accepts that (`takeover`).
//!
//! - `place`: the same for whoever decides about a request to move a role.
//! - `rule`: who serves, as a function of what is known.
//! - `around`: what is known about the other machines.
//! - `claim`: that nobody else gives away what this machine has.
//! - `mind`: what this machine keeps in mind between two looks.
//! - `picture`: how all that is told to screens.
//! - `stands`: who would serve, whether there is a page or not.

mod around;
mod claim;
mod mind;
mod picture;
mod place;
mod rule;
mod stands;

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_engine::{EngineError, MainChoice};
use murmur_proto::{Role, RoleFacts, Roles};

use self::{
    around::Around,
    mind::Mind,
    picture::Picture,
    rule::{Part, Seen, View},
};
pub(crate) use self::{
    around::{Reach, reach},
    claim::{Debt, report},
    picture::lead_place,
    place::{is_chosen_there, met_others, nobody, place, serves_page},
    stands::keepers,
};
use crate::{
    DaemonError, RoleError,
    house::House,
    hub::{Active, Hub, lock, now},
    profile::{PAGE, PAGE_OFF},
    shared, takeover, versions, web,
};

/// Several things often change at once.
const TOGETHER: Duration = Duration::from_millis(100);
/// The page is tried again after this long, since the tailnet can come up after
/// the daemon does.
const RETRY: Duration = Duration::from_secs(10);
/// Kept in the room with the page: the choice for which this machine stands
/// in, so that a restart does not end that.
const STANDS_IN: &str = "page_stands_in";
/// Kept there as well: the page was here once, so a signpost belongs here.
const WAS_HERE: &str = "page_was_here";

/// Since when each machine is seen or missing. It belongs to this machine only.
#[derive(Default)]
pub(crate) struct State {
    mind: tokio::sync::Mutex<Mind>,
    /// What the last look found.
    picture: Mutex<Picture>,
}

/// Looks every `Timing::look`, and at once when a machine comes or goes:
/// compares who should serve the page with who does, turns the page here on or
/// into a signpost, and keeps `Fleet::roles` up to date.
///
/// A machine that is not on the network judges nobody.
pub(crate) async fn run(house: Arc<House>) {
    let look_every = house.timing.look;
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        let looked = look(&house, &mut *house.main_role.mind.lock().await).await;
        let pause = match looked {
            Ok(()) => look_every,
            Err(_) => look_every.min(RETRY),
        };
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            _ = changes.changed() => tokio::time::sleep(TOGETHER.min(look_every)).await,
        }
    }
}

/// An error if the page should be here and could not start.
async fn look(house: &House, mind: &mut Mind) -> Result<(), DaemonError> {
    let room = web::room(house);
    let hub = &*room.hub;
    if hub.is_in_room() {
        web::note(house, &room)?;
    }
    for other in house.rooms() {
        if !Arc::ptr_eq(&other.hub, &room.hub) {
            web::stop(&other.hub).await;
        }
    }
    if !hub.is_in_room() {
        *mind = Mind::default();
        tell(house, RoleFacts::default(), Picture::default());
        return Ok(());
    }
    let instant = Instant::now();
    mind.enter(house, &room, instant)?;
    mind.wake(&house.timing, instant);
    if !room.is_first && !web::has_pin(hub)? {
        hub.web.adopt(&house.first().hub.web)?;
    }

    let timing = &house.timing;
    let mut facts = RoleFacts {
        wanted: mind.wanted,
        phones: hub.web.phones().len(),
        rooms: house.rooms().iter().filter(|r| r.hub.is_in_room()).count(),
        ..RoleFacts::default()
    };
    let mut around = Around::look(hub)?;
    mind.connect(house, &around, instant).await;
    mind.hear(&around, timing, instant);
    // Long enough after the start to have heard of the others.
    if around.is_first_main(&facts) && mind.up(instant) >= timing.missing {
        let choice = MainChoice {
            page: true,
            main: around.own,
            order: Vec::new(),
        };
        hub.update(|engine| engine.choose_main(choice, now()))?;
        around = Around::look(hub)?;
    }
    mind.defend(hub, &mut around, timing, instant)?;
    mind.learn(&around);
    if let Some((_, choice)) = &around.choice {
        facts.wanted = false;
        note_off(house, !choice.page)?;
    }

    let mut order = around.order(&facts);
    // Whoever has another version stands in last. The main machine is first,
    // whatever it has: only the Human moves the role.
    if let Some((_, others)) = order.split_first_mut() {
        let behind = hub.with(|active| versions::behind(&active.engine))?;
        others.sort_by_key(|id| behind.contains(id));
    }
    let others: BTreeMap<MachineId, Seen> = mind.seen(instant);
    let view = View {
        timing,
        own: around.own,
        order: &order,
        choice: around.choice_id(),
        same: &mind.same,
        page: around.choice.as_ref().is_none_or(|(_, choice)| choice.page),
        wanted: facts.wanted,
        others: &others,
        own_net: mind.own_net(instant),
        is_settled: mind.is_settled(&around, timing, instant),
        serves: mind.serves,
    };
    let part = view.part();
    let asks = view.may_ask(mind.up(instant)) && around.chosen() == Some(around.own);
    let mut picture = Picture::new(&around, &view, part);
    let shown = mind.show(hub, part, picture.signpost()).await;
    mind.hold(&around, part, shown.is_ok(), timing, instant);
    mind.remember(house, hub, part, order.first() == Some(&around.own))?;

    if let Part::Serve { under, is_sure } = part {
        facts.serving = is_sure && shown.is_ok();
        facts.under = under.filter(|_| facts.serving);
    }
    facts.able = mind.is_able;
    facts.page_url = mind.url.clone();
    picture.settle(&around, &facts, shown.is_ok());
    picture.places = mind.places(house, &picture, instant);
    picture.met = mind.met();
    tell(house, facts, picture);

    if asks && !mind.asked {
        let own = around.names.get(&around.own).cloned();
        let own = own.ok_or(EngineError::Internal)?;
        // Refused for example while another request is open. Then later.
        mind.asked = takeover::ask(house, hub, Role::Main, &own).is_ok();
    }
    shown
}

/// Tells other machines and screens, if something is new.
fn tell(house: &House, new: RoleFacts, picture: Picture) {
    let fleet = &house.first().hub.fleet;
    let is_new = {
        let mut roles = lock(&fleet.roles);
        let new = RoleFacts {
            // Those belong to `start`.
            start_allowed: roles.start_allowed,
            start: roles.start.clone(),
            asks_permission: roles.asks_permission,
            ..new
        };
        let is_new = *roles != new;
        *roles = new;
        is_new
    };
    let mut before = lock(&house.main_role.picture);
    let is_new = is_new || *before != picture;
    *before = picture;
    drop(before);
    if is_new {
        for room in house.rooms() {
            room.hub.changed();
        }
    }
}

/// Whether a machine could serve the page, by what it says about itself.
pub(crate) fn may_serve(facts: &RoleFacts) -> bool {
    facts.able
}

/// Who serves the page now, as seen from here: the main machine or the one that
/// stands in, by its key in the room of `web::room`.
pub(crate) fn holder(house: &House) -> Option<MachineId> {
    lock(&house.main_role.picture).holder
}

/// Whether this machine serves the page with the rooms now. An answer given
/// on the page counts for both sides only then.
pub(crate) fn is_serving(house: &House) -> bool {
    lock(&house.first().hub.fleet.roles).serving
}

/// Takes the role back that this machine gave away, since the new one does not
/// report in. It goes on with what it did before.
pub(crate) async fn take_back(
    house: &House,
    before: Option<MainChoice>,
) -> Result<(), DaemonError> {
    let room = web::room(house);
    let mut mind = house.main_role.mind.lock().await;
    let mut around = Around::look(&room.hub)?;
    let before = before.unwrap_or_else(|| MainChoice {
        page: true,
        main: around.own,
        order: Vec::new(),
    });
    let written = room.hub.update(|engine| {
        engine.choose_main(before, now())?;
        Ok::<_, EngineError>(engine.main_chosen().zip(engine.main_choice()))
    })?;
    if let Some(written) = written {
        mind.go_on(&mut around, written);
    }
    look(house, &mut mind).await
}

/// For screens: the main machine, the order, and where new leads start, with how
/// each of them is doing.
/// The main machine is the same in all rooms, and may not be in this one.
pub(crate) fn roles(house: &House, _: &Hub, active: &Active) -> Roles {
    lock(&house.main_role.picture).roles(&active.enrolment.room)
}

/// Why something that needs the page cannot be done here.
pub(crate) fn page_elsewhere(house: &House) -> DaemonError {
    let picture = lock(&house.main_role.picture);
    match &picture.elsewhere {
        Some(machine) => RoleError::MainElsewhere(machine.clone()).into(),
        None => DaemonError::PageOff,
    }
}

/// Turns the page on or off for all of the Human's machines. If there was none
/// and no machine was chosen, the one where it is turned on becomes the main one.
/// It can move to another room once it was turned off with the PIN of its own.
pub(crate) async fn set_page(house: &House, hub: &Hub, enabled: bool) -> Result<(), DaemonError> {
    // First, or a look that began before could note the room it found then.
    let mut mind = house.main_role.mind.lock().await;
    if enabled && web::home(house, hub).is_err() && is_off(&web::room(house).hub)? {
        web::claim(house, hub)?;
    }
    let home = web::home(house, hub)?;
    let main = {
        let picture = lock(&house.main_role.picture);
        picture
            .main
            .filter(|_| !enabled || picture.holder.is_some())
    };
    home.update(|engine| {
        let before = engine.main_choice();
        let before = before.filter(|choice| engine.is_member(choice.main));
        let choice = before.unwrap_or_else(|| MainChoice {
            page: enabled,
            main: main.unwrap_or_else(|| engine.id()),
            order: engine.main_choice().map_or_else(Vec::new, |c| c.order),
        });
        let choice = MainChoice {
            page: enabled,
            ..choice
        };
        engine.choose_main(choice, now())
    })?;
    look(house, &mut mind).await
}

fn is_off(hub: &Hub) -> Result<bool, DaemonError> {
    let choice = hub.with(|active| Ok::<_, DaemonError>(active.engine.main_choice()))?;
    Ok(choice.is_some_and(|choice| !choice.page))
}

/// The first machine of a new room is the main one and serves the page at once.
/// Not if the Human ever decided about a page on this machine, nor if it is in
/// another room: that one would be seen on the page as well, and its PIN would
/// not protect it.
pub(crate) async fn begin(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    let rooms = house.rooms();
    let rooms = rooms.iter().filter(|room| room.hub.is_in_room()).count();
    let first = &house.first().hub.profile;
    let is_decided = first.load::<bool>(PAGE)?.is_some() || first.load(PAGE_OFF)? == Some(true);
    if rooms != 1 || is_decided {
        return Ok(());
    }
    let mut mind = house.main_role.mind.lock().await;
    hub.update(|engine| {
        let choice = MainChoice {
            page: true,
            main: engine.id(),
            order: Vec::new(),
        };
        engine.choose_main(choice, now())
    })?;
    look(house, &mut mind).await
}

/// Keeps on this machine whether the Human turned the page off, wherever that
/// was. So it stays off for good, until they turn it on.
fn note_off(house: &House, is_off: bool) -> Result<(), DaemonError> {
    let first = &house.first().hub.profile;
    if first.load(PAGE_OFF)?.unwrap_or(false) != is_off {
        tokio::task::block_in_place(|| first.save(PAGE_OFF, &is_off))?;
    }
    Ok(())
}

/// Chooses who stands in, by name, for `Request::SetMainOrder`.
pub(crate) fn set_order(house: &House, hub: &Hub, order: &[Label]) -> Result<(), DaemonError> {
    let home = web::home(house, hub)?;
    let main = lock(&house.main_role.picture).main;
    let page = holder(house).is_some();
    home.update(|engine| {
        let machines = engine.machines();
        let find = |name: &Label| {
            let found = machines.iter().find(|(_, known)| known == name);
            let (id, _) = found.ok_or_else(|| EngineError::UnknownMachine(name.clone()))?;
            match engine.is_same_human(*id) {
                true => Ok(*id),
                false => Err(DaemonError::from(RoleError::NotYours)),
            }
        };
        let order = order.iter().map(find).collect::<Result<_, _>>()?;
        let choice = match engine.main_choice() {
            Some(before) => MainChoice { order, ..before },
            None => MainChoice {
                page,
                main: main.unwrap_or_else(|| engine.id()),
                order,
            },
        };
        Ok::<_, DaemonError>(engine.choose_main(choice, now())?)
    })
}

/// A setting of this machine in a room.
fn setting<T: serde::de::DeserializeOwned>(
    hub: &Hub,
    name: &str,
) -> Result<Option<T>, DaemonError> {
    let stored = hub.with(|active| shared::load(&active.engine, name))?;
    Ok(stored.map(|(_, value)| value))
}

fn keep<T: serde::Serialize>(hub: &Hub, name: &str, value: &T) -> Result<(), DaemonError> {
    hub.with(|active| shared::save_here(&active.engine, name, value))
}

/// Whether the page was on here when an older version ran, or is on.
fn is_page_on(first: &Hub) -> bool {
    matches!(first.profile.load(PAGE), Ok(Some(true)))
}
