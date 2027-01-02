//! Writes down what happened to messages: who wrote to whom, and what became of it. Never
//! what is in them. Each machine notes only what it did itself, so nothing is there twice.

use std::{collections::HashMap, sync::Arc, time::Duration};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{Delivery, EntryId, Event, LogLevel, LogPart, LogRecord, Message, Sender};
use tokio::time::sleep;

use super::record;
use crate::{
    DaemonError,
    house::{House, hex},
    hub::Hub,
};

const CALM: Duration = Duration::from_millis(300);
/// Entries in one look. What is left comes with the next one.
const AT_ONCE: usize = 200;

pub(super) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    // Up to which entry each room was read, by the key of this machine there.
    let mut read = HashMap::new();
    loop {
        changes.borrow_and_update();
        let mut has_more = false;
        for room in house.rooms() {
            has_more |= look(&room.hub, &mut read).unwrap_or(false);
        }
        if !has_more && changes.changed().await.is_err() {
            return;
        }
        sleep(CALM).await;
    }
}

/// Returns whether there is more.
fn look(hub: &Hub, read: &mut HashMap<MachineId, u64>) -> Result<bool, DaemonError> {
    let (records, has_more) = hub.with(|active| {
        let engine = &active.engine;
        let own = engine.id();
        let newest = engine.versions().seen(own);
        // What is older was written down before this start.
        let after = *read.entry(own).or_insert(newest);
        if after >= newest {
            return Ok((Vec::new(), false));
        }
        let (last, events) = engine.own_events(after, AT_ONCE)?;
        let last = last.max(after + 1);
        read.insert(own, last);
        let told = events.iter();
        let told = told.filter_map(|(id, event)| tell(engine, *id, event));
        Ok::<_, DaemonError>((told.collect::<Vec<_>>(), last < newest))
    })?;
    for record in records {
        hub.log(record);
    }
    Ok(has_more)
}

fn tell(engine: &Engine, id: EntryId, event: &Event) -> Option<LogRecord> {
    let (about, peer, level, text) = match event {
        Event::Message(message) => {
            let (from, to) = ends(engine, id, message);
            let text = match &message.group {
                Some(group) => format!("{from} wrote to {to}, as one of @{group}"),
                None => format!("{from} wrote to {to}"),
            };
            (id, message.machine, LogLevel::Info, text)
        }
        Event::Progress { message, state } => {
            let item = engine.shown(*message)?;
            let Event::Message(sent) = &item.event else {
                return None;
            };
            let (from, to) = ends(engine, *message, sent);
            let (level, text) = match state {
                Delivery::Delivered => {
                    (LogLevel::Info, format!("{to} got the message from {from}"))
                }
                Delivery::AwaitingApproval => {
                    let text = format!("The message from {from} to {to} waits for a yes");
                    (LogLevel::Info, text)
                }
                Delivery::Rejected => {
                    let text = format!("The message from {from} to {to} was refused");
                    (LogLevel::Info, text)
                }
                Delivery::Expired if item.taken_back => {
                    let text = format!("The message from {from} to {to} was taken back");
                    (LogLevel::Info, text)
                }
                Delivery::Expired => {
                    let text = format!("The message from {from} did not reach {to} in time");
                    (LogLevel::Warning, text)
                }
                Delivery::Queued | Delivery::Received | Delivery::Ready => return None,
            };
            (*message, message.author, level, text)
        }
        _ => return None,
    };
    Some(LogRecord {
        peer: engine.last_name(peer).filter(|_| peer != engine.id()),
        ..record(level, LogPart::Messages, text).about(&name(about))
    })
}

/// The same on both machines, so that one search finds the whole way of a message.
fn name(id: EntryId) -> String {
    format!("message:{}-{}", hex(&id.author.0[..4]), id.sequence)
}

fn ends(engine: &Engine, id: EntryId, message: &Message) -> (String, String) {
    let machine = engine.last_name(id.author);
    let machine = machine.map_or_else(|| "a removed machine".into(), |name| name.to_string());
    let from = match &message.from {
        Sender::Agent(agent) => format!("{agent}@{machine}"),
        Sender::User => match engine.is_same_human(id.author) {
            true => "The Human".into(),
            false => format!("Another Human on {machine}"),
        },
    };
    (from, message.to.to_string())
}
