//! What screens, other agents of the group and a new router hear about the router.

use std::{sync::Arc, time::Duration};

use murmur_core::{Address, quote};
use murmur_engine::Engine;
use murmur_proto::{
    Activity, AgentStatus, Delivery, EntryId, Event, LeadGone, LeadLack, Leading, RouterInfo,
    RouterState, RouterStep,
};
use tokio::{task::block_in_place, time::sleep};

use crate::{
    DaemonError,
    house::{House, Room, hex},
    hub::{Active, Hub, lock, now},
    start, tasks,
};

/// Several things often change at once.
const CALM: Duration = Duration::from_millis(100);
/// How much of the chat a new router hears, in entries, and of each text, in characters.
const PAST: usize = 16;
const MAX_TEXT: usize = 600;
/// Of a message that waits for it.
const MAX_WAITING: usize = 2_000;
/// Of the whole text, as `start::joined` has it for a lead.
const MOST: usize = 7_000;
/// Entries of the chat whose state screens show.
const SHOWN: usize = 30;

/// Keeps what screens show in step, and ends the Claude of a router that was turned off.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    let mut seen = Vec::new();
    loop {
        changes.borrow_and_update();
        refresh(&house);
        if let Some(group) = house.group() {
            if let Err(error) = tasks::note_lead(&group.hub) {
                group.hub.problem(&error);
            }
            let now = block_in_place(|| chat(&group));
            if now != seen {
                seen = now;
                // The chat is in no room, and screens only follow rooms.
                house.tell_all(&Activity::HistoryChanged);
            }
            if let Err(error) = end(&house, &group).await {
                group.hub.problem(&error);
            }
        }
        if changes.changed().await.is_err() {
            return;
        }
        sleep(CALM).await;
    }
}

fn chat(group: &Room) -> Vec<(EntryId, Option<Delivery>)> {
    let items = group
        .hub
        .with(|active| active.engine.router_chat(None, SHOWN));
    let items = items.unwrap_or_default().into_iter();
    items.map(|item| (item.id, item.state)).collect()
}

/// Those that murmur started here, once the Human turned the router off.
async fn end(house: &House, group: &Arc<Room>) -> Result<(), DaemonError> {
    let hub = &group.hub;
    let left = hub.with(|active| {
        let engine = &active.engine;
        let is_off = engine.has_router() && !engine.is_router_on();
        let agents = if is_off { engine.agents() } else { Vec::new() };
        let machine = engine.last_name(engine.id());
        let all = agents.into_iter().filter_map(|agent| {
            let session = engine.session_named(&agent.name)?;
            let address = Address {
                agent: agent.name,
                machine: machine.clone()?,
            };
            Some((session, address, agent.status))
        });
        Ok::<_, DaemonError>(all.collect::<Vec<_>>())
    })?;
    for (session, address, status) in left {
        if status != AgentStatus::Offline
            && let Err(error) = start::stop(house, hub, &address).await
        {
            hub.problem(&error);
        }
        hub.update(|engine| engine.disable_agent(&session, now()))?;
    }
    Ok(())
}

/// Works out again what screens show, and tells them if it is something new.
pub(super) fn refresh(house: &House) {
    let info = match house.group() {
        Some(group) => group
            .hub
            .with(|active| Ok::<_, DaemonError>(describe(house, &group.hub, active))),
        None => Ok(RouterInfo::default()),
    };
    let Ok(info) = info else { return };
    let state = &house.first().hub.fleet.router;
    let is_new = std::mem::replace(&mut *lock(&state.info), info.clone()) != info;
    if is_new {
        house.tell_all(&Activity::StatusChanged);
    }
}

fn describe(house: &House, hub: &Hub, active: &Active) -> RouterInfo {
    let engine = &active.engine;
    if !engine.is_router_on() {
        return RouterInfo::default();
    }
    let none = |state, words: String| RouterInfo {
        state,
        words,
        ..RouterInfo::default()
    };
    let meanwhile = "Until then murmur chooses who gets a message.";
    let leading = start::leading(house, hub, active);
    if let Leading::Starting { machine } = &leading {
        let words = format!("The router starts on {machine}. {meanwhile}");
        return none(RouterState::Starting, words);
    }
    if let Some((agent, status)) = present(hub, engine)
        && leading == Leading::Here
    {
        let words = why(engine, &agent);
        return RouterInfo {
            state: RouterState::Here,
            agent: Some(agent),
            is_busy: status == AgentStatus::Working,
            words,
            is_group: false,
        };
    }
    if !engine.is_router_needed() {
        let words = match start::can_start(hub, engine) {
            true => format!("The router starts when you write something. {meanwhile}"),
            false => LeadLack::NotAllowed.words(),
        };
        return none(RouterState::Ready, words);
    }
    let problem = match leading {
        Leading::Away {
            missing, failure, ..
        } => missing.or(failure.map(|failure| failure.to_string())),
        _ => None,
    };
    match problem {
        Some(problem) => none(
            RouterState::Away,
            format!("No router runs. {problem} {meanwhile}"),
        ),
        None => none(
            RouterState::Starting,
            format!("The router starts in a moment. {meanwhile}"),
        ),
    }
}

/// The one that was chosen, if its Claude is there.
fn present(hub: &Hub, engine: &Engine) -> Option<(Address, AgentStatus)> {
    let lead = engine.last_lead()?;
    let agents = match lead.machine == engine.id() {
        true => engine.agents(),
        false if lock(&hub.links).contains_key(&lead.machine) => engine.agents_on(lead.machine),
        false => return None,
    };
    let agent = agents.into_iter().find(|agent| agent.name == lead.agent)?;
    let is_there = agent.status != AgentStatus::Offline;
    Some((engine.lead()?, agent.status)).filter(|_| is_there)
}

fn why(engine: &Engine, agent: &Address) -> String {
    let Some(change) = engine.lead_change() else {
        return format!("{agent} is the router.");
    };
    let how = match (change.started, &change.why) {
        // The place for it was empty.
        (_, LeadGone::Left) => format!("murmur started it on {} for you", agent.machine),
        (true, why) => format!("murmur started it, because {}", why.words(&change.before)),
        (false, why) => format!("It took over, because {}", why.words(&change.before)),
    };
    format!("{agent} is the router. {how}.")
}

/// As `tasks::led`, for one that is the router now or is not any more.
pub(crate) fn news(engine: &Engine, leads: bool, led: bool) -> Option<String> {
    let router = engine.lead()?;
    match (led, leads) {
        (true, false) => Some(format!(
            "{} So you are not the router any more. Hand nothing on, and finish.",
            why(engine, &router)
        )),
        // One that was started for it got this at its start.
        (false, true) if engine.lead_change().is_some_and(|change| !change.started) => {
            Some(format!("You are the router now.\n\n{}", handover(engine)))
        }
        _ => None,
    }
}

fn short(id: EntryId) -> String {
    format!("{}-{}", hex(&id.author.0[..3]), id.sequence)
}

/// What the next router has to know: what waits for it, and where messages went before.
pub(crate) fn handover(engine: &Engine) -> String {
    let waiting = engine.waits_for_router();
    let mut text = match waiting.is_empty() {
        true => "No message of the Human waits for you.\n".to_owned(),
        false => "These messages of the Human wait for you, the oldest first. Nobody handed them \
                  on yet. Each quoted text is the Human's own.\n"
            .to_owned(),
    };
    for (id, said) in &waiting {
        let said = quote::block(said, MAX_WAITING).text;
        text += &format!("\nid {}:\n{said}\n", short(*id));
    }
    let past = engine.router_chat(None, PAST).unwrap_or_default();
    let mut lines: Vec<_> = past
        .iter()
        .rev()
        .filter(|item| !waiting.iter().any(|(id, _)| *id == item.id))
        .filter_map(|item| match &item.event {
            Event::Message(message) => Some(format!(
                "The Human wrote, id {}:\n{}",
                short(item.id),
                quote::block(&message.text, MAX_TEXT).text
            )),
            Event::Answer(answer) => Some(format!(
                "The router answered:\n{}",
                quote::block(&answer.text, MAX_TEXT).text
            )),
            Event::Routed(step) => match step.read() {
                Ok(RouterStep::Handed(one)) => Some(format!(
                    "{} went to {} in {}.",
                    short(one.message),
                    one.to,
                    one.room_name
                )),
                Ok(RouterStep::Quick(one)) => Some(format!(
                    "The Human wrote this, and it went to {} in {} without you:\n{}",
                    one.to,
                    one.room_name,
                    quote::block(&one.text, MAX_TEXT).text
                )),
                _ => None,
            },
            _ => None,
        })
        .collect();
    // The newest ones matter most.
    let mut left = MOST.saturating_sub(text.len());
    let fits = lines.iter().rev().take_while(|line| {
        let fits = line.len() < left;
        left = left.saturating_sub(line.len() + 1);
        fits
    });
    let kept = fits.count();
    let lines = lines.split_off(lines.len() - kept);
    if !lines.is_empty() {
        text += "\nWhat happened before. Nothing of it is open.\n";
        text += &lines.join("\n");
        text.push('\n');
    }
    text.truncate(text.floor_char_boundary(MOST));
    text
}
