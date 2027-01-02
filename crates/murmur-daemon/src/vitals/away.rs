//! Which machines are gone, since when and why, for the log, for agents on them, and for
//! `murmur why`.

use std::time::Duration;

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_proto::{Gone, LogLevel, LogPart, LogRecord, WhyGone, Words};

use super::{Away, EVERY, FRESH, is_there, judge, machines, reach};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    log::{record, span},
    own,
};

/// Looks at the log of a machine that is gone end after this time.
const SETTLED: u64 = 10 * 60 * 1000;
/// Between two looks for the cause.
const JUDGED: u64 = 10_000;
/// murmur is stopped for a moment by each update.
const RESTART: u64 = 20_000;

/// Notes who went and who came back, and writes each into the log once. Returns when to look
/// again at the latest.
pub(super) fn look(house: &House, group: &Hub) -> Duration {
    let state = &group.fleet.vitals;
    let own_net = house.timing.own_net;
    if state
        .began
        .get()
        .is_none_or(|began| began.elapsed() < own_net)
        && lock(&group.links).is_empty()
    {
        return own_net;
    }
    let mut next = EVERY;
    let machines = machines(group);
    lock(&state.away).retain(|id, _| machines.iter().any(|(one, _)| one == id));
    let mut is_changed = false;
    for (id, name) in &machines {
        if is_there(group, *id) {
            let before = lock(&state.away).remove(id);
            is_changed |= before.is_some();
            if let Some(before) = before.filter(|before| before.is_recorded) {
                let time = Duration::from_millis(now().saturating_sub(before.since));
                let text = format!("{name} is here again after {}", span(time));
                write(group, name, LogLevel::Info, said(text));
            }
            continue;
        }
        let since = group.fleet.left_at(*id);
        let known = {
            let away = lock(&state.away);
            let known = away.get(id).filter(|known| known.since == since);
            known.map(|known| (known.judged, known.cause.clone()))
        };
        let time = now().saturating_sub(since);
        // Each look reads what this machine kept of the log of the other one.
        let is_known = known.as_ref().is_some_and(|(judged, _)| {
            (since > 0 && time > SETTLED) || now().saturating_sub(*judged) < JUDGED
        });
        let cause = match known.clone() {
            Some((_, cause)) if is_known => cause,
            _ => judge::judge(&seen(group, &machines, *id, since)),
        };
        is_changed |= known.as_ref().map(|(_, before)| before) != Some(&cause);
        let due = due(house, &cause);
        if time < due {
            next = next.min(Duration::from_millis(due - time));
        }
        let is_new = {
            let mut away = lock(&state.away);
            let entry = away.entry(*id).or_insert_with(|| Away {
                since,
                judged: 0,
                cause: cause.clone(),
                is_recorded: false,
            });
            // It was here in between, too short to be seen.
            entry.is_recorded &= entry.since == since;
            entry.since = since;
            if !is_known {
                entry.judged = now();
            }
            entry.cause = cause.clone();
            let is_new = since > 0 && time >= due && !entry.is_recorded;
            entry.is_recorded |= is_new;
            is_new
        };
        is_changed |= is_new;
        let cause = Some(cause).filter(|_| is_new);
        if let Some(cause) = cause {
            let words = cause.words(name);
            let level = match cause.is_fault() {
                true => LogLevel::Warning,
                false => LogLevel::Info,
            };
            write(group, name, level, words);
        }
    }
    if is_changed {
        // The rooms show it at their agents.
        group.changed();
    }
    next
}

fn write(group: &Hub, name: &Label, level: LogLevel, words: Words) {
    group.log(LogRecord {
        peer: Some(name.clone()),
        why: words.means,
        fix: words.next,
        ..record(level, LogPart::Machine, words.what)
    });
}

/// What needs no reason.
fn said(what: String) -> Words {
    Words {
        what,
        means: String::new(),
        next: String::new(),
    }
}

/// How long a machine is away before it is worth a word.
fn due(house: &House, cause: &Gone) -> u64 {
    let missing = u64::try_from(house.timing.missing.as_millis()).unwrap_or(u64::MAX);
    match cause {
        Gone::SwitchedOff => 0,
        Gone::Stopped => missing.min(RESTART),
        _ => missing,
    }
}

fn seen(
    group: &Hub,
    machines: &[(MachineId, Label)],
    machine: MachineId,
    since: u64,
) -> judge::Seen {
    let fleet = &group.fleet;
    let others: Vec<_> = machines.iter().filter(|(id, _)| *id != machine).collect();
    let there = others.iter().filter(|(id, _)| is_there(group, *id)).count();
    let went_too = |id: MachineId| {
        let left = fleet.left_at(id);
        since > 0 && left > 0 && left.abs_diff(since) <= judge::TOGETHER
    };
    let together = others
        .iter()
        .filter(|(id, _)| !is_there(group, *id) && went_too(*id));
    let together = together.map(|(_, name)| name.clone()).collect();
    let crashes = fleet.journal.crashes(machine, since);
    let is_online = fleet.vitals.tails.is_online(machine);
    let is_cut_off = group.network.client().is_some() && lock(&group.active_net).is_none();
    let heard = lock(&fleet.vitals.others);
    let of = |reached: bool| {
        let says = |(id, _): &&&(MachineId, Label)| {
            let other = heard
                .get(id)
                .filter(|other| now().saturating_sub(other.at) < FRESH);
            let about =
                other.and_then(|other| other.reaches.iter().find(|it| it.machine == machine));
            about.is_some_and(|it| it.reached == reached)
                // From before it went, it proves nothing.
                && other.is_some_and(|other| other.at > since)
        };
        let names = others.iter().filter(says).map(|(_, name)| name.clone());
        names.collect::<Vec<_>>()
    };
    let (reached_by, missed_by) = (of(true), of(false));
    let it = heard.get(&machine);
    judge::Seen {
        now: now(),
        since,
        goodbye: it.and_then(|it| it.goodbye.clone()),
        is_cut_off,
        others: others.len(),
        there,
        reached_by,
        missed_by,
        together,
        crashes,
        last: it.and_then(|it| it.recent.back().cloned()),
        is_online,
    }
}

/// What to say of a machine of a room that is not here.
pub(crate) enum Missing {
    /// It may be back in a moment, or murmur started just now.
    Soon,
    /// Why, and since when. The last is whether the group writes it into the log.
    Away(Gone, u64, bool),
}

pub(crate) fn missing(house: &House, hub: &Hub, machine: MachineId) -> Missing {
    let state = &hub.fleet.vitals;
    if let Some(id) = own::in_group(house, machine) {
        let away = lock(&state.away);
        return match away.get(&id) {
            Some(away) if now().saturating_sub(away.since) >= due(house, &away.cause) => {
                Missing::Away(away.cause.clone(), away.since, true)
            }
            _ => Missing::Soon,
        };
    }
    let since = hub.fleet.left_at(machine);
    let is_new = state
        .began
        .get()
        .is_none_or(|began| began.elapsed() < house.timing.own_net);
    let is_own = hub.with(|active| Ok::<_, DaemonError>(active.engine.is_same_human(machine)));
    let cause = match is_own.unwrap_or(true) {
        true => Gone::Unknown,
        false => Gone::Theirs,
    };
    match now().saturating_sub(since) >= due(house, &cause) && !is_new {
        true => Missing::Away(cause, since, false),
        false => Missing::Soon,
    }
}

/// Answers `murmur why`.
pub(crate) fn why(house: &House, name: &Label) -> Result<WhyGone, DaemonError> {
    let group = house
        .own
        .group()
        .ok_or(EngineError::UnknownMachine(name.clone()))?;
    let all = machines(&group);
    let found = all.iter().find(|(_, known)| known == name);
    let (id, _) = found.ok_or_else(|| EngineError::UnknownMachine(name.clone()))?;
    if is_there(&group, *id) {
        let since = reach::met_at(&group, *id);
        return Ok(WhyGone {
            machine: name.clone(),
            gone: None,
            since,
            what: format!("{name} is here"),
            means: "This machine reaches it now.".into(),
            next: "You do not have to do anything.".into(),
            facts: Vec::new(),
        });
    }
    let since = group.fleet.left_at(*id);
    let seen = seen(&group, &all, *id, since);
    let gone = judge::judge(&seen);
    let words = gone.words(name);
    Ok(WhyGone {
        machine: name.clone(),
        gone: Some(gone),
        since,
        what: words.what,
        means: words.means,
        next: words.next,
        facts: judge::facts(&seen),
    })
}
