//! The Human's side of access for other people: giving it, ending it, and using what
//! somebody gave them.

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_net::NetError;
use murmur_proto::{
    GuestAnswer, GuestDone, HumanId, PeerAnswer, PeerAsked, Reply, Share, ShareAsk, ShareInfo,
    ShareReply, SharedState, SharedView,
};

use super::far;
use crate::{
    DaemonError,
    clients::By,
    hub::{Hub, lock, now},
};

pub(crate) async fn share(hub: &Hub, ask: ShareAsk, by: &By) -> Result<Reply, DaemonError> {
    Ok(match ask {
        ShareAsk::Show => hub.with(|active| {
            let engine = &active.engine;
            let info = |(human, share)| info(engine, human, share);
            Ok::<_, DaemonError>(Reply::Share(ShareReply::State {
                given: engine.shares_given().into_iter().map(info).collect(),
                got: engine.shares_got().into_iter().map(info).collect(),
                views: views(hub, by),
            }))
        })?,
        ShareAsk::Give {
            with,
            level,
            machines,
            millis,
            trusted,
        } => {
            hub.update(|engine| {
                let human = person(engine, &with)?;
                let machines = machines.iter().map(|name| engine.own_machine(name));
                let share = Share {
                    level,
                    machines: machines.collect::<Result<_, _>>()?,
                    until: millis.map(|millis| now().saturating_add(millis)),
                    trusted: trusted.into_iter().collect(),
                };
                engine.share(human, Some(share), now())
            })?;
            Reply::Done
        }
        ShareAsk::End { with } => {
            hub.update(|engine| {
                let human = person(engine, &with)?;
                engine.share(human, None, now())
            })?;
            Reply::Done
        }
        ShareAsk::Done { by } => hub.with(|active| {
            let engine = &active.engine;
            let human = person(engine, &by)?;
            let names = engine.machines();
            let name = |id| {
                names
                    .iter()
                    .find(|(one, _)| *one == id)
                    .map(|(_, name)| name.clone())
            };
            let all = engine.done_by_guest(human).into_iter();
            let all = all.filter_map(|(at, machine, act)| {
                let machine = name(machine)?;
                Some(GuestDone { at, machine, act })
            });
            Ok::<_, DaemonError>(Reply::Share(ShareReply::Done(all.collect())))
        })?,
        ShareAsk::Guest {
            machine,
            guest: ask,
        } => {
            let there = hub.with(|active| {
                let known = active.engine.machines();
                let found = known.into_iter().find(|(_, name)| *name == machine);
                let (id, _) = found.ok_or(EngineError::UnknownMachine(machine))?;
                Ok::<MachineId, DaemonError>(id)
            })?;
            let answer = far::ask(hub, there, &PeerAsked::Guest(ask), None).await;
            match answer.map_err(|error| error.or_away(NetError::Unreachable))? {
                PeerAnswer::Guest(answer) => {
                    if let GuestAnswer::View(view) = &answer {
                        lock(&hub.borrowed).note_files(view);
                    }
                    Reply::Share(ShareReply::Answer(answer))
                }
                _ => return Err(NetError::Incompatible.into()),
            }
        }
    })
}

/// What others show to this Human, and not to the agents and programs here. Those learn
/// that something waits, which the pop-ups need, and no word of it.
fn views(hub: &Hub, by: &By) -> Vec<SharedView> {
    let mut all: Vec<_> = lock(&hub.borrowed).views.values().cloned().collect();
    if by.is_page || by.is_in || by.gave_pin {
        return all;
    }
    for view in &mut all {
        if let SharedState::Open(open) = &mut view.state {
            open.without_texts();
        }
    }
    all
}

/// By the name that this machine shows for them, which is never that of two.
fn person(engine: &Engine, name: &Label) -> Result<Option<HumanId>, EngineError> {
    let humans = engine.humans().into_iter().map(|(human, _)| human);
    let mut found = humans.filter(|human| engine.human_name(*human).as_ref() == Some(name));
    found
        .next()
        .ok_or_else(|| EngineError::UnknownHuman(name.clone()))
}

fn info(engine: &Engine, human: Option<HumanId>, share: Share) -> ShareInfo {
    let known = engine.machines();
    let names = known
        .into_iter()
        .filter(|(id, _)| share.machines.contains(id));
    ShareInfo {
        human: engine.human_name(human),
        level: share.level,
        machines: names.map(|(_, name)| name).collect(),
        until: share.until,
        trusted: share.trusted.into_iter().collect(),
    }
}
