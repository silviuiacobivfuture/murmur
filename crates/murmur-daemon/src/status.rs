//! Describes everything a screen can show.

use murmur_core::Popups;
use murmur_net::NetError;
use murmur_proto::{AgentStatus, Failure, MachineInfo, Status};

use crate::{
    DaemonError, guard,
    hub::{Active, Hub, is_removed, lock},
    nets,
    shared::{self, MAX_AHEAD, POPUPS},
    upkeep,
};

pub(crate) fn status(hub: &Hub) -> Result<Status, DaemonError> {
    let mut status = Status {
        version: env!("CARGO_PKG_VERSION").into(),
        session: None,
        machines: Vec::new(),
        teams: Vec::new(),
        approvals: Vec::new(),
        questions: Vec::new(),
        orchestrator: None,
        transfers: lock(&hub.transfers).values().cloned().collect(),
        web: hub.web.address(),
        phones: hub.web.phones(),
        pin_set: false,
        problems: Vec::new(),
        popups: Popups::default(),
        fast_sending: false,
        net: None,
        visits: hub.web.visits(),
    };
    if !hub.has_session() {
        return Ok(status);
    }
    hub.with(|active| {
        let engine = &active.engine;
        let links = lock(&hub.links);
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
            MachineInfo {
                id,
                is_this,
                online,
                round_trip_micros: link.map(|link| link.rtt().as_micros() as u64),
                queued: engine.queued_for(id),
                name,
                agents,
                facts: if is_this {
                    Some(hub.fleet.own(engine))
                } else {
                    hub.fleet.of(id)
                },
            }
        };
        status.session = Some(active.enrolment.name.clone());
        status.machines = engine.machines().into_iter().map(machine).collect();
        status
            .machines
            .sort_by(|a, b| (!a.is_this, &a.name).cmp(&(!b.is_this, &b.name)));
        status.pin_set = guard::stored_pin(engine)?.1.is_some();
        // Damage here must not hide everything else.
        let popups = shared::load(engine, POPUPS).ok().flatten();
        status.popups = popups.map_or_else(Popups::default, |(_, popups)| popups);
        status.net = engine.session_net().and_then(|id| engine.net_name(id));
        status.fast_sending = upkeep::fast_sending(engine);
        drop(links);
        status.teams = engine.teams();
        status.approvals = engine.approvals();
        status.questions = engine.questions();
        status.orchestrator = engine.orchestrator();
        status.problems = problems(hub, active).iter().map(Failure::from).collect();
        Ok::<_, DaemonError>(status)
    })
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
    failed.chain(clocks).collect()
}
