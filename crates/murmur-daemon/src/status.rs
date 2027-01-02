//! Describes everything a screen can show.

use murmur_core::Popups;
use murmur_net::NetError;
use murmur_proto::{
    AgentStatus, Facts, Failure, HumanInfo, MachineInfo, PersonChat, Refused, Roles, RoomSettings,
    Status, Task,
};

use crate::{
    DaemonError, around, changes, clipboard, control, guard, guide,
    house::House,
    hub::{Active, Hub, is_removed, lock, now},
    human, invite, log, nets, news, own, page, phones, plane, reach, router,
    shared::{self, MAX_AHEAD, POPUPS},
    sounds, start, tasks, upkeep, versions,
};

pub(crate) fn status(house: &House, hub: &Hub) -> Result<Status, DaemonError> {
    // Shared by all rooms.
    let home = page::home(house);
    let web = &home.web;
    let mut status = Status {
        version: hub.fleet.version().into(),
        room: None,
        machines: Vec::new(),
        teams: [],
        settings: RoomSettings::default(),
        approvals: Vec::new(),
        questions: Vec::new(),
        lead: None,
        transfers: lock(&hub.transfers).values().cloned().collect(),
        web: web.address(),
        phones: phones::names(&home),
        devices: phones::devices(house, &home),
        pin_set: false,
        problems: Vec::new(),
        popups: Popups::default(),
        hidden: sounds::settings(house).hidden.into_iter().collect(),
        fast_sending: upkeep::is_fast(house),
        net: None,
        visits: web.visits(),
        rooms: house.room_infos(hub),
        humans: Vec::new(),
        invitations: Vec::new(),
        paste: clipboard::info(house),
        roles: Roles::default(),
        role_requests: Vec::new(),
        dialogs: Vec::new(),
        update_check_off: hub.fleet.news.is_off(),
        plane: plane::info(hub),
        waiting: control::waiting(hub),
        login: Some(own::info(house)),
        no_answers: hub.fleet.no_answers.of(hub),
        log_closed: log::is_closed(house),
        start_windows: start::windows::now_here(house, hub),
        router: router::info(hub),
        // What else is new in 0.4.0 is not there yet.
        ..Status::default()
    };
    if !hub.is_in_room() {
        status.guide = Some(guide::alone(house));
        return Ok(status);
    }
    // Before this room is locked, so that two never wait for each other.
    let (served, page_url) = page::info(house);
    let elsewhere = changes::projects_elsewhere(house, hub);
    let mut status = hub.with(|active| {
        note_freed(active, now());
        let engine = &active.engine;
        let links = lock(&hub.links);
        let has_guests = engine.has_guests();
        let queued = engine.queued();
        let machine = |(id, name): (_, murmur_core::Label)| {
            let is_this = id == engine.id();
            let link = links.get(&id).map(|link| &link.peer.connection);
            let online = is_this || link.is_some();
            let mut agents = if is_this {
                engine.agents()
            } else {
                engine.agents_on(id)
            };
            if !online {
                for agent in &mut agents {
                    agent.status = AgentStatus::Offline;
                }
            }
            let facts = match is_this {
                true => Some(hub.fleet.own(engine)),
                false => hub.fleet.of(id),
            };
            MachineInfo {
                id,
                is_this,
                online,
                round_trip_micros: link.map(|link| link.rtt().as_micros() as u64),
                queued: queued.get(&id).copied().unwrap_or(0),
                human: has_guests
                    .then(|| engine.human_name(engine.human_of(id)))
                    .flatten(),
                is_foreign: !engine.is_same_human(id),
                name,
                agents,
                // Which answers were read is long, and only for machines.
                facts: facts.map(|facts| Facts {
                    read: Vec::new(),
                    own: None,
                    ..facts
                }),
            }
        };
        status.room = Some(active.room_name());
        status.machines = engine.machines().into_iter().map(machine).collect();
        murmur_proto::give_hues(&mut status.machines);
        status
            .machines
            .sort_by(|a, b| (!a.is_this, &a.name).cmp(&(!b.is_this, &b.name)));
        status.offers_permits = control::offers_permits(hub, active)?;
        status.pin_set = guard::stored_pin(engine)?.1.is_some();
        // Damage here must not hide everything else.
        let popups = shared::load(engine, POPUPS).ok().flatten();
        status.popups = popups.map_or_else(Popups::default, |(_, popups)| popups);
        status.net = engine.room_net().and_then(|id| engine.net_name(id));
        drop(links);
        let known = tasks::all(hub, active);
        status.settings = settings_with(active, &known);
        status.approvals = engine.approvals();
        status.questions = engine.questions();
        status.dialogs = engine.dialogs();
        status.roles = Roles {
            page: Some(served),
            page_url,
            leading: start::leading(house, hub, active),
            lead_change: engine.lead_change(),
            lead_place: engine.lead_place(),
            lead_asks: start::lead_asks(hub, engine),
            tells_starts: hub.fleet.starts.is_untold(engine),
            ..Roles::default()
        };
        let own = engine.human_of(engine.id());
        let humans = engine.humans().into_iter();
        let mut chats = engine.person_chats(now());
        status.humans = humans
            .map(|(human, machines)| HumanInfo {
                name: engine.human_name(human),
                is_owner: human.is_none(),
                is_you: human == own,
                machines,
                chat: chats.remove(&human).map(|chat| PersonChat {
                    is_outdated: human::is_outdated(hub, engine, human),
                    ..chat
                }),
            })
            .collect();
        status.invitations = invite::list(active);
        status.near = around::times(house, active);
        status.lead = engine.lead();
        status.versions = versions::table(hub, engine);
        status.update = news::notice(hub, engine);
        status.changes = changes::list(hub, engine)?;
        status.removed_talks = engine.removed_conversations();
        status.tasks = tasks::listed(known);
        status.proposals = tasks::proposals(active, false);
        status.guide = Some(guide::facts(house, engine));
        status.problems = problems(hub, active).iter().map(Failure::from).collect();
        let altered = engine.altered_requests(now());
        status.problems.extend(altered.iter().map(Failure::from));
        // Another machine can say yes that is not in the other room, or join it later.
        for (project, room) in elsewhere {
            let mut own = status.settings.projects.iter();
            if own.any(|one| one.id == project.id) {
                let (project, room) = (project.key, room.to_string());
                let clash = Refused::ProjectElsewhere { project, room };
                status.problems.push(Failure::from(&clash));
            }
        }
        Ok::<_, DaemonError>(status)
    })?;
    status.reach = reach::read(&home, &status);
    Ok(status)
}

/// Long enough for somebody who looks at murmur once a day.
const TELL_FREED_MILLIS: u64 = 24 * 60 * 60 * 1000;

/// An agent that was called lead without leading got another name, for example after
/// the update from 0.3. The Human typed the old one, so they are told.
fn note_freed(active: &mut Active, now: u64) {
    let new = active.engine.take_freed_names().into_iter();
    active.freed.extend(new.map(|(old, new)| (now, old, new)));
    let is_recent = |at: u64| now.saturating_sub(at) < TELL_FREED_MILLIS;
    active.freed.retain(|(at, ..)| is_recent(*at));
}

/// What only the Human can solve.
fn problems(hub: &Hub, active: &Active) -> Vec<DaemonError> {
    if is_removed(&active.engine) {
        return vec![DaemonError::Removed];
    }
    let other = lock(&hub.active_net).clone();
    if let Some(problem) = nets::problem(&active.engine, other.as_ref()) {
        return vec![problem];
    }
    let machines = active.engine.machines();
    let name = |id| {
        let found = machines.iter().find(|(machine, _)| *machine == id);
        found.map(|(_, name)| name.clone())
    };
    let links = lock(&hub.links);
    let accepted = links.values().any(|link| link.greeted);
    let holds = lock(&hub.holds);
    let failed = holds.iter().filter_map(|(id, hold)| {
        let problem = hold.problem.clone()?;
        // A machine that refuses this one while others accept it is behind.
        let explained = accepted && problem == DaemonError::Net(NetError::NotMember);
        let shown = !explained && !links.contains_key(id);
        shown.then(|| Some(problem.about(Some(name(*id)?))))?
    });
    let clocks = links.iter().filter_map(|(id, link)| {
        let apart = link.skew()? > MAX_AHEAD;
        apart.then(|| DaemonError::Clock(name(*id)))
    });
    let freed = active.freed.iter().map(|(_, old, new)| {
        let (old, new) = (old.to_string(), new.to_string());
        Refused::NameFreed { old, new }.into()
    });
    let old = active
        .engine
        .called_murmur()
        .into_iter()
        .map(|(what, name)| {
            let what = what.word();
            Refused::CalledMurmur { what, name }.into()
        });
    failed.chain(clocks).chain(freed).chain(old).collect()
}

/// How the room works, with how much there is to do in each project.
pub(crate) fn settings(hub: &Hub, active: &Active) -> RoomSettings {
    settings_with(active, &tasks::all(hub, active))
}

/// As `settings`, for somebody who has all tasks already. To put them together takes
/// longer than all else that a screen shows.
fn settings_with(active: &Active, tasks: &[Task]) -> RoomSettings {
    let mut settings = active.engine.room_settings();
    if settings.tasks {
        for project in &mut settings.projects {
            let is_open =
                |task: &&Task| task.info.project == project.key && tasks::is_listed(&task.info);
            project.open = tasks.iter().filter(is_open).count();
        }
        tasks::fill_paces(&mut settings, tasks);
    }
    settings
}
