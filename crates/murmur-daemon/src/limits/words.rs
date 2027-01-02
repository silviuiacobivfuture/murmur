//! What murmur tells agents about limits: the one that stops and may go on, and the lead.

use murmur_core::Address;
use murmur_engine::Engine;
use murmur_proto::{LimitKind, LimitNotice};
use serde::{Deserialize, Serialize};

use super::{
    all_reached,
    meter::{load, save},
};
use crate::{
    DaemonError,
    hub::{Active, Hub},
};

/// What each lead knows, by Claude session, in the settings of the room.
const TOLD: &str = "limits_told";

/// A stop that a lead heard of.
type Stop = (Address, LimitKind, u64);
type Leads = std::collections::BTreeMap<String, Vec<Stop>>;

/// What an agent knows after it read the news.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Told {
    /// That it stops, since when.
    stop: Option<u64>,
    goes_on: bool,
    lead: Option<Vec<Stop>>,
}

fn leads(engine: &Engine) -> Leads {
    let stored = engine.setting(TOLD).ok().flatten();
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    stored.and_then(read).unwrap_or_default()
}

fn line(notice: &LimitNotice) -> String {
    let reached = &notice.reached;
    let what = reached.what(&notice.agent.to_string());
    let waits = match reached.waits {
        0 => String::new(),
        1 => " One message waits for it.".into(),
        many => format!(" {many} messages wait for it."),
    };
    format!("{what}{waits} Only the Human can let it go on. Do not send it more work.")
}

/// In one text, and what the agent then knows. `stopped`: it is at a limit itself.
pub(crate) fn news(
    hub: &Hub,
    active: &Active,
    (session, me): (&str, &Address),
    (stopped, waking): (bool, bool),
) -> Option<(String, Told)> {
    let engine = &active.engine;
    let meter = load(engine).remove(session).unwrap_or_default();
    let mut texts = Vec::new();
    let mut told = Told::default();
    if stopped {
        // Only in a turn that goes on, and once. It must not begin one.
        let mut held = meter.held.iter();
        let held = held.find(|held| held.limit != LimitKind::AtOnce);
        let held = held.filter(|held| !waking && meter.told != Some(held.since))?;
        told.stop = Some(held.since);
        texts.push(format!(
            "You reached a limit that the Human set: {}. End the step that you are in. Start \
             no more subagents. Say in a few words what is done and what is open, and then \
             finish. murmur tells the Human and the lead. You hear when you can go on.",
            held.limit.amount(held.most)
        ));
    } else if meter.is_free {
        told.goes_on = true;
        texts.push("The limit does not stop you any more. Go on with what was open.".into());
    }
    if !stopped && engine.lead().as_ref() == Some(me) {
        let known = leads(engine).remove(session).unwrap_or_default();
        let mut all = all_reached(hub, engine);
        all.retain(|notice| notice.agent != *me);
        let key = |one: &LimitNotice| (one.agent.clone(), one.reached.limit, one.reached.since);
        let new: Vec<_> = all
            .iter()
            .filter(|one| !known.contains(&key(one)))
            .collect();
        // That somebody waits for a place is no reason to begin a turn: that takes one too.
        let is_due = |one: &&LimitNotice| !waking || one.reached.limit != LimitKind::AtOnce;
        if new.iter().any(is_due) {
            let lines: Vec<_> = new.into_iter().map(line).collect();
            texts.push(format!("News about limits:\n- {}", lines.join("\n- ")));
            told.lead = Some(all.iter().map(key).collect());
        }
    }
    (!texts.is_empty()).then(|| (texts.join("\n\n"), told))
}

/// It has read them.
pub(crate) fn confirm(engine: &Engine, session: &str, told: Told) -> Result<(), DaemonError> {
    let mut all = load(engine);
    if let Some(meter) = all.get_mut(session)
        && (told.stop.is_some() || told.goes_on)
    {
        meter.told = told.stop;
        meter.is_free &= !told.goes_on;
        save(engine, &all)?;
    }
    if let Some(known) = told.lead {
        let mut all = leads(engine);
        all.retain(|one, _| !engine.agents_where(|other| other == one).is_empty());
        all.insert(session.to_owned(), known);
        let json = serde_json::to_vec(&all).unwrap_or_default();
        engine.set_setting(TOLD, &json)?;
    }
    Ok(())
}
