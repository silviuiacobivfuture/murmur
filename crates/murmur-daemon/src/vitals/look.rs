//! How the machines are, for the screen of the log: each in words, with its last hour or
//! day, and where the cause is if something does not reach something.

use murmur_core::{Label, MachineId};
use murmur_proto::{
    Gone, LogLevel, LogLook, LookNote, MachineLook, ReachCell, Reached, Signs, WhyGone,
};

use super::{FRESH, away, is_there, machines, past::MINUTE, reach};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    log::span,
    versions,
};

const HOUR: u64 = 60 * MINUTE;
/// So many points fit on a screen.
const STEPS: u64 = 10 * MINUTE;
/// In tenths of a percent. Below it nobody feels it.
const MUCH_LOST: u16 = 50;

/// Answers `LogAsk::Look`.
pub(crate) fn look(house: &House, day: bool) -> Result<LogLook, DaemonError> {
    let until = now();
    let (time, step) = match day {
        true => (24 * HOUR, STEPS),
        false => (HOUR, MINUTE),
    };
    let from = until.saturating_sub(time);
    let group = house.own.group();
    let hub = group.clone().unwrap_or_else(|| house.first().hub.clone());
    let state = &hub.fleet.vitals;
    let own_id = hub.key.id();
    let own_name = hub.machine_name(own_id).ok_or(DaemonError::NoRoom)?;
    let others = group.as_ref().map(|group| machines(group));
    let others = others.unwrap_or_default();
    let show = |id: MachineId| lock(&state.past).show(id, (from, until), step);

    let signs = Some(lock(&state.own).signs.clone()).filter(|signs| signs.at > 0);
    let (level, says) = here(signs.as_ref());
    let (points, gaps) = show(own_id);
    let to = group.as_ref().map(|group| reach::own(group));
    let mut all = vec![MachineLook {
        machine: own_name,
        level,
        says,
        away: None,
        why: None,
        at: signs.as_ref().map(|signs| signs.at),
        signs,
        points,
        gaps,
        to: cells(&hub, to.unwrap_or_default()),
        is_old: false,
    }];
    for (id, name) in others {
        let (at, signs, reaches) = {
            let heard = lock(&state.others);
            let other = heard.get(&id).filter(|other| other.at > 0);
            let signs = other.and_then(|other| Some(other.recent.back()?.1.clone()));
            let reaches = other.map(|other| other.reaches.clone());
            (other.map(|other| other.at), signs, reaches)
        };
        let is_old = at.is_none_or(|at| until.saturating_sub(at) >= FRESH);
        let (points, gaps) = show(id);
        let mut look = MachineLook {
            machine: name.clone(),
            level: LogLevel::Info,
            says: String::new(),
            away: None,
            why: None,
            at,
            signs,
            points,
            gaps,
            to: cells(&hub, reaches.unwrap_or_default()),
            is_old,
        };
        match is_there(&hub, id) {
            true => (look.level, look.says) = there(&hub, id, &look, until),
            false => {
                // What it said before it went is not how it is.
                look.is_old = true;
                let why = away::why(house, &name)?;
                look.away = Some(why.since);
                (look.level, look.says) = gone(&why);
                look.why = Some(why);
            }
        }
        all.push(look);
    }
    Ok(LogLook {
        from,
        until,
        notes: notes(&all),
        machines: all,
    })
}

fn cells(hub: &Hub, reaches: Vec<Reached>) -> Vec<ReachCell> {
    let cell = |how: Reached| {
        let to = hub.machine_name(how.machine)?;
        Some(ReachCell { to, how })
    };
    reaches.into_iter().filter_map(cell).collect()
}

fn gone(why: &WhyGone) -> (LogLevel, String) {
    let level = match &why.gone {
        Some(gone) if gone.is_goodbye() => LogLevel::Info,
        _ => LogLevel::Warning,
    };
    (level, format!("{}. {}", why.what, why.means))
}

/// One that answers now.
fn there(hub: &Hub, id: MachineId, look: &MachineLook, now: u64) -> (LogLevel, String) {
    let is_sure =
        hub.with(|active| Ok::<_, DaemonError>(versions::is_sure(hub, &active.engine, id)));
    if !is_sure.unwrap_or(true) {
        return (
            LogLevel::Warning,
            "It is here, with another version of murmur. So it does not say how it is. Update \
             murmur on all machines."
                .into(),
        );
    }
    match look.at {
        None => (
            LogLevel::Info,
            "It is here. It did not say yet how it is.".into(),
        ),
        Some(at) if look.is_old => {
            let time = std::time::Duration::from_millis(now.saturating_sub(at));
            (
                LogLevel::Warning,
                format!(
                    "It is here, but it said nothing about itself for {}.",
                    span(time)
                ),
            )
        }
        Some(_) => here(look.signs.as_ref()),
    }
}

fn here(signs: Option<&Signs>) -> (LogLevel, String) {
    let Some(signs) = signs else {
        return (
            LogLevel::Info,
            "It is here. It was not measured yet.".into(),
        );
    };
    let tight: Vec<_> = [
        (signs.is_memory_full(), "Its memory is almost full."),
        (signs.is_disk_full(), "Its disk is almost full."),
        (signs.too_hot, "It is too hot."),
        (signs.is_battery_empty(), "Its battery is almost empty."),
    ]
    .into_iter()
    .filter_map(|(is, words)| is.then_some(words))
    .collect();
    if !tight.is_empty() {
        return (
            LogLevel::Warning,
            format!("It is here. {}", tight.join(" ")),
        );
    }
    let on = match signs.uptime / 86_400 {
        0 => span(std::time::Duration::from_secs(signs.uptime)),
        1 => "1 day".into(),
        days => format!("{days} days"),
    };
    (
        LogLevel::Info,
        format!("It is here. The computer is on for {on}."),
    )
}

fn all(names: &[&Label]) -> String {
    let names: Vec<_> = names.iter().map(ToString::to_string).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Where the cause is, as far as the machines say it. The first one is this machine.
fn notes(machines: &[MachineLook]) -> Vec<LookNote> {
    if machines.len() < 2 {
        return vec![LookNote {
            level: LogLevel::Info,
            title: "This is your only machine".into(),
            text: "With a second one you see here who reaches whom.".into(),
            since: 0,
        }];
    }
    let mut notes = Vec::new();
    for why in machines.iter().filter_map(|one| one.why.as_ref()) {
        let note = LookNote {
            level: match why.gone.as_ref().is_some_and(Gone::is_fault) {
                true => LogLevel::Warning,
                false => LogLevel::Info,
            },
            title: why.what.clone(),
            text: format!("{} {}", why.means, why.next),
            since: why.since,
        };
        if matches!(why.gone, Some(Gone::HereOffline)) {
            // The others are not the cause, and nobody here can say more about them.
            return vec![note];
        }
        notes.push(note);
    }
    let here: Vec<_> = machines.iter().filter(|one| one.away.is_none()).collect();
    for one in &here {
        notes.extend(missed(one, &here));
    }
    let silent: Vec<_> = here.iter().filter(|one| one.is_old).collect();
    if !silent.is_empty() {
        let names: Vec<_> = silent.iter().map(|one| &one.machine).collect();
        notes.push(LookNote {
            level: LogLevel::Info,
            title: format!("Not known: whom {} can reach", all(&names)),
            text: "Nothing new came from there yet.".into(),
            since: 0,
        });
    }
    if notes.is_empty() {
        notes.push(LookNote {
            level: LogLevel::Info,
            title: "All your machines reach each other".into(),
            text: "You do not have to do anything.".into(),
            since: 0,
        });
    }
    notes
}

/// What one machine says of others that are here, which this machine reaches.
fn missed(one: &MachineLook, here: &[&MachineLook]) -> Option<LookNote> {
    if one.is_old {
        return None;
    }
    let is_here = |to: &Label| here.iter().any(|other| other.machine == *to);
    let of: Vec<_> = one.to.iter().filter(|cell| is_here(&cell.to)).collect();
    let bad: Vec<_> = of.iter().filter(|cell| !cell.how.reached).collect();
    if bad.is_empty() {
        let lossy: Vec<_> = of
            .iter()
            .filter(|cell| cell.how.loss >= MUCH_LOST)
            .collect();
        let worst = lossy.iter().map(|cell| cell.how.loss).max()?;
        let names: Vec<_> = lossy.iter().map(|cell| &cell.to).collect();
        return Some(LookNote {
            level: LogLevel::Warning,
            title: format!("{} loses much on the way to {}", one.machine, all(&names)),
            text: format!(
                "Up to {} % of what it sends is lost, so it is slow. The cause is not known.",
                (worst + 5) / 10
            ),
            since: 0,
        });
    }
    let names: Vec<_> = bad.iter().map(|cell| &cell.to).collect();
    let text = match bad.len() {
        1 => "Both are here. Probably something blocks the way between the two. Look at \
              Tailscale and at the firewall on both."
            .into(),
        _ => format!(
            "All of them are here. Probably the net of {} is the cause. Look at Tailscale and \
             at the firewall there.",
            one.machine
        ),
    };
    Some(LookNote {
        level: LogLevel::Warning,
        title: format!("{} does not reach {}", one.machine, all(&names)),
        text,
        since: bad.iter().map(|cell| cell.how.since).max().unwrap_or(0),
    })
}

#[cfg(test)]
mod tests;
