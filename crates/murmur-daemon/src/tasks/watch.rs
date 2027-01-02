//! Looks at open tasks whenever something changed, and every now and then: marks
//! those that do not go on, and does what follows from the rules.

use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::Ordering},
};

use murmur_core::{Address, Label};
use murmur_engine::{
    AgentSeen, Due, Engine, EngineError, LEAD_AWAY, Look, Seats, Seen, Telling, due,
};
use murmur_proto::{Author, Mark, Sender, Task, TaskAct, TaskPart, TaskState};
use tokio::time::sleep;

use super::{around::Around, chosen, give, led, pace, resolve::agent_ref, tried};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, now},
    plane,
};

pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        for room in house.rooms() {
            let _ = room.hub.board.timing.set(house.timing);
            if room.hub.is_in_room()
                && !room.hub.is_removed()
                && let Err(error) = look(&room.hub)
            {
                room.hub.problem(&error);
            }
        }
        tokio::select! {
            changed = changes.changed() => if changed.is_err() { return },
            () = sleep(house.timing.look) => {}
        }
    }
}

/// Whom a task waits for if somebody has to get it now. The message with it is the
/// lead's, and the receive policy of whoever gets it is about the lead. So no other
/// machine writes it: it would pass a policy that is not meant for it, and the two
/// halves of a divided network could each choose somebody else.
const LEAD: &str = LEAD_AWAY;

/// What murmur does by itself.
struct Step {
    act: TaskAct,
    by: Author,
    tell: Vec<Telling>,
}

fn look(hub: &Hub) -> Result<(), DaemonError> {
    if !hub.board.is_loaded() {
        // This reads the list that was kept.
        plane::info(hub);
        hub.board.is_loaded.store(true, Ordering::Relaxed);
        // Whoever waits for news was told that there is none.
        hub.changed();
    }
    led::note(hub)?;
    let has_tasks = hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>(engine.has_tasks() || !engine.tasks().is_empty())
    })?;
    if !has_tasks {
        return Ok(());
    }
    chosen::gather(hub)?;
    tried::note(
        hub,
        &hub.with(|active| Ok::<_, DaemonError>(active.engine.tasks()))?,
    );
    let around = Around::look(hub)?;
    let (marks, steps, is_outdated, acts) = hub.with(|active| {
        let engine = &active.engine;
        let (mut marks, mut steps) = (BTreeMap::new(), Vec::new());
        let acts = around.acts(engine);
        let missing = hub.board.timing().missing.as_millis() as u64;
        let lead = engine.last_lead().map(|lead| lead.machine);
        let has_no_lead = lead.is_some_and(|lead| around.is_gone(lead, missing));
        for (task, seats) in engine.open_tasks() {
            // Agents are free there, so nothing follows.
            if seats.rules.is_off() {
                continue;
            }
            let has_key = seats.has_key;
            let follow = seats.parts.as_ref().and_then(|parts| parts.follow);
            if let Some(to) = follow.filter(|_| acts) {
                steps.extend(followed(engine, &task, to));
            }
            let seen = seen(hub, engine, &around, &task, seats);
            let all = due(&task, now(), &seen);
            let is_back = is_back(&task, &seen);
            let is_idle = |worker: &AgentSeen| {
                worker.fits && matches!(worker.look, Look::Idle | Look::Silent)
            };
            let is_missed = seen.worker.as_ref().is_some_and(is_idle)
                && task
                    .id
                    .as_ref()
                    .is_some_and(|id| engine.was_told_too_early(id));
            let needs_lead = is_back || all.iter().any(|due| matches!(due, Due::Review(_)));
            if needs_lead && has_no_lead {
                let mark = Mark::Waits { what: LEAD.into() };
                marks.extend(task.id.clone().map(|id| (id, vec![mark])));
            }
            for due in all {
                match due {
                    Due::Mark(mark) => {
                        let id = task.id.clone();
                        marks.extend(id.map(|id| (id, vec![mark])));
                    }
                    // After a restart Plane's list takes a moment, and comes by itself.
                    Due::Review(_) if !has_key => {}
                    due if acts => steps.extend(step(engine, &task, due)),
                    _ => {}
                }
            }
            let again = match (is_back, is_missed) {
                (true, _) => Some(WAS_AWAY),
                (_, true) => Some(TOO_EARLY),
                _ => None,
            };
            if let Some(note) = again.filter(|_| acts && has_key) {
                steps.extend(give_again(engine, &task, note));
            }
        }
        Ok::<_, DaemonError>((marks, steps, engine.has_outdated(), acts))
    })?;
    let mut changed = false;
    {
        let mut known = crate::hub::lock(&hub.board.marks);
        if *known != marks {
            *known = marks;
            changed = true;
        }
    }
    if is_outdated {
        hub.update(|engine| engine.close_outdated(now()))?;
    }
    for Step { act, by, tell } in steps {
        match hub.update(|engine| engine.act_alone(by, act, tell, now())) {
            // It went on in the meantime, or somebody left.
            Ok(_)
            | Err(DaemonError::Engine(EngineError::Refused(_) | EngineError::UnknownAgent(_))) => {}
            Err(error) => return Err(error),
        }
    }
    if acts {
        pace::go_on(hub)?;
    }
    if changed {
        hub.changed();
    }
    super::tell::note(hub)
}

fn seen(hub: &Hub, engine: &Engine, around: &Around, task: &Task, seats: Seats) -> Seen {
    let timing = hub.board.timing();
    let agent = |agent: &Option<Address>, fits| -> Option<AgentSeen> {
        agent.as_ref().and_then(|agent| around.agent(agent, fits))
    };
    let lead = engine.lead();
    let mut reviewers: Vec<_> = seats.reviewers.into_iter().chain(lead.clone()).collect();
    // Those that are free first, and the lead only if there is nobody else.
    let rank = |one: &Address| match around.agent(one, true).map(|seen| seen.look) {
        None | Some(Look::Away) => None,
        Some(Look::Idle | Look::Silent) => Some((Some(one) == lead.as_ref(), 0)),
        Some(_) => Some((Some(one) == lead.as_ref(), 1)),
    };
    reviewers.retain(|one| rank(one).is_some());
    reviewers.sort_by_key(rank);
    Seen {
        worker: agent(&task.info.worker, seats.worker),
        reviewer: agent(&task.info.reviewer, seats.reviewer),
        reviewers,
        barred: seats.parts.map(|parts| parts.worked).unwrap_or_default(),
        rules: seats.rules,
        language: engine.room_settings().language,
        is_sure: around.is_sure,
        refused: seats.refused,
        missing: timing.missing.as_millis() as u64,
        back: timing.give_back.as_millis() as u64,
        silent: timing.silent.as_millis() as u64,
    }
}

/// The lead, if it is an agent here. Only then can murmur write for it.
fn own_lead(engine: &Engine) -> Option<Label> {
    let lead = engine.lead()?;
    let is_own = engine.last_name(engine.id()).as_ref() == Some(&lead.machine);
    is_own.then_some(lead.agent)
}

/// A goal goes where its tasks are.
fn followed(engine: &Engine, task: &Task, to: TaskState) -> Option<Step> {
    Some(Step {
        act: TaskAct::Follow {
            task: task.id.clone()?,
            to,
        },
        by: own_lead(engine).map_or(Author::Somebody, Author::Agent),
        tell: Vec::new(),
    })
}

fn step(engine: &Engine, task: &Task, due: Due) -> Option<Step> {
    let id = task.id.clone()?;
    let lead = own_lead(engine);
    // Any machine of the Human can take a task back.
    let by = || lead.clone().map_or(Author::Somebody, Author::Agent);
    Some(match due {
        Due::Back(why) | Due::Free(why) => Step {
            act: TaskAct::Stop { task: id, why },
            by: by(),
            tell: Vec::new(),
        },
        Due::Review(reviewer) => {
            let lead = lead.clone()?;
            let act = TaskAct::Review {
                task: id,
                by: agent_ref(engine, &reviewer).ok()?,
            };
            Step {
                tell: give::telling(engine, &Sender::Agent(lead.clone()), &act, task),
                act,
                by: Author::Agent(lead),
            }
        }
        Due::Mark(_) => return None,
    })
}

/// Whether murmur took a task from an agent only because that was away, and it
/// is there again.
fn is_back(task: &Task, seen: &Seen) -> bool {
    let was_away = task.last_step().is_some_and(|step| {
        step.part == TaskPart::Murmur && step.state == TaskState::ToDo && !step.note.is_empty()
    });
    let is_there = |worker: &AgentSeen| worker.fits && worker.look != Look::Away;
    task.info.state == TaskState::ToDo && was_away && seen.worker.as_ref().is_some_and(is_there)
}

const WAS_AWAY: &str = "You had this before you were away. Look how far it is, and go on.";
const TOO_EARLY: &str = "What held this back is over. You can begin now.";

fn give_again(engine: &Engine, task: &Task, note: &str) -> Option<Step> {
    let lead = own_lead(engine)?;
    let act = TaskAct::Give {
        task: task.id.clone()?,
        to: agent_ref(engine, task.info.worker.as_ref()?).ok()?,
        note: note.into(),
    };
    Some(Step {
        tell: give::telling(engine, &Sender::Agent(lead.clone()), &act, task),
        act,
        by: Author::Agent(lead),
    })
}
