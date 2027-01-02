//! Compares what the machines saw, and says why one is gone. Nothing here looks at anything
//! by itself, so each state can be tested.

use murmur_core::Label;
use murmur_proto::{Gone, Signs};

/// Machines that went within this time of each other went together.
pub(super) const TOGETHER: u64 = 15_000;
/// Tailscale needs some time to see that a computer is gone.
const TAILSCALE_SURE: u64 = 4 * 60 * 1000;
/// Older signs say nothing about the end.
const FRESH: u64 = 2 * 60 * 1000;
/// So many starts without a stop in an hour are no accident.
const CRASHES: u32 = 3;

/// What is known about a machine that is gone.
#[derive(Debug, Clone, Default)]
pub(super) struct Seen {
    pub(super) now: u64,
    /// 0 if it was never here.
    pub(super) since: u64,
    pub(super) goodbye: Option<Gone>,
    /// This machine is on no network.
    pub(super) is_cut_off: bool,
    /// Further machines that should be there, and how many of them are.
    pub(super) others: usize,
    pub(super) there: usize,
    /// Those that say that they reach it now.
    pub(super) reached_by: Vec<Label>,
    /// Those that say that they do not.
    pub(super) missed_by: Vec<Label>,
    /// Further ones that went at the same moment.
    pub(super) together: Vec<Label>,
    /// Starts without a stop before, in the last hour that it was there.
    pub(super) crashes: u32,
    /// Its last signs, and when they came, by the clock here.
    pub(super) last: Option<(u64, Signs)>,
    /// Whether Tailscale sees its computer.
    pub(super) is_online: Option<bool>,
}

pub(super) fn judge(seen: &Seen) -> Gone {
    if let Some(goodbye) = &seen.goodbye {
        return goodbye.clone();
    }
    if seen.is_cut_off {
        return Gone::HereOffline;
    }
    if !seen.reached_by.is_empty() {
        let others = seen.reached_by.clone();
        return Gone::OnlyHere { others };
    }
    if seen.crashes >= CRASHES {
        let times = seen.crashes;
        return Gone::Crashes { times };
    }
    let last = seen.last.as_ref().filter(|(at, _)| is_fresh(seen, *at));
    if let Some((_, last)) = last {
        for (is_so, gone) in [
            (last.is_memory_full(), Gone::MemoryFull),
            (last.is_disk_full(), Gone::DiskFull),
            (last.too_hot, Gone::TooHot),
            (last.is_battery_empty(), Gone::BatteryEmpty),
        ] {
            if is_so {
                return gone;
            }
        }
    }
    // With only two machines nobody knows which one is cut off.
    if seen.others > 0 && seen.there == 0 && seen.together.len() == seen.others {
        return Gone::HereOffline;
    }
    if !seen.together.is_empty() {
        let others = seen.together.clone();
        return Gone::Together { others };
    }
    let is_long = seen.now.saturating_sub(seen.since) >= TAILSCALE_SURE;
    if seen.is_online == Some(true) && is_long {
        return Gone::NoMurmur;
    }
    Gone::Unknown
}

fn is_fresh(seen: &Seen, at: u64) -> bool {
    seen.since.saturating_sub(at) <= FRESH
}

/// The same as sentences, for the Human who wants to judge themselves.
pub(super) fn facts(seen: &Seen) -> Vec<String> {
    let mut facts = Vec::new();
    match &seen.goodbye {
        Some(Gone::SwitchedOff) => facts.push("It said that the computer shuts down.".into()),
        Some(_) => facts.push("It said that murmur stops there.".into()),
        None if seen.since > 0 => facts.push("It did not say that it goes.".into()),
        None => facts.push("It was not here since murmur started on this machine.".into()),
    }
    if seen.is_cut_off {
        facts.push("This machine is on no network of Tailscale.".into());
    }
    for (names, word) in [
        (&seen.reached_by, "reaches"),
        (&seen.missed_by, "does not reach"),
    ] {
        facts.extend(names.iter().map(|name| format!("{name} {word} it.")));
    }
    for name in &seen.together {
        facts.push(format!("{name} went at the same moment."));
    }
    match seen.is_online {
        Some(true) => facts.push("Tailscale sees its computer.".into()),
        Some(false) => facts.push("Tailscale does not see its computer.".into()),
        None => {}
    }
    if seen.crashes > 0 {
        let times = match seen.crashes {
            1 => "once".into(),
            times => format!("{times} times"),
        };
        facts.push(format!(
            "murmur started there {times} without a stop before, in the last hour."
        ));
    }
    if let Some((at, last)) = &seen.last {
        let before = match is_fresh(seen, *at) {
            true => "Its last signs",
            false => "Its last signs, which are old",
        };
        facts.push(format!("{before}: {}.", describe(last)));
    }
    facts
}

fn describe(signs: &Signs) -> String {
    let share = |tenths: u16| format!("{} %", (tenths + 5) / 10);
    let mut all = vec![
        format!("processor {}", share(signs.cpu)),
        format!("memory {}", share(signs.memory)),
        format!("fullest disk {}", share(signs.disk)),
    ];
    if let Some(heat) = signs.heat {
        let hot = if signs.too_hot { ", too hot" } else { "" };
        all.push(format!("{} °C{hot}", heat / 10));
    }
    if let Some(battery) = signs.battery {
        all.push(format!("battery {battery} %"));
    }
    all.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: u64 = 10_000_000;

    fn label(name: &str) -> Label {
        name.parse().unwrap()
    }

    /// One of four machines, the others are there.
    fn seen() -> Seen {
        Seen {
            now: LEFT + 130_000,
            since: LEFT,
            others: 2,
            there: 2,
            last: Some((LEFT - 20_000, Signs::default())),
            ..Seen::default()
        }
    }

    fn with(signs: Signs) -> Seen {
        Seen {
            last: Some((LEFT - 20_000, signs)),
            ..seen()
        }
    }

    #[test]
    fn what_it_said_itself_wins() {
        let goodbye = Seen {
            goodbye: Some(Gone::SwitchedOff),
            is_cut_off: true,
            reached_by: vec![label("shop")],
            ..seen()
        };
        assert_eq!(judge(&goodbye), Gone::SwitchedOff);
    }

    #[test]
    fn each_last_sign_has_its_cause() {
        let full = Signs {
            memory: 980,
            ..Signs::default()
        };
        assert_eq!(judge(&with(full.clone())), Gone::MemoryFull);
        let disk = Signs {
            disk: 1000,
            ..Signs::default()
        };
        assert_eq!(judge(&with(disk)), Gone::DiskFull);
        let hot = Signs {
            too_hot: true,
            ..Signs::default()
        };
        assert_eq!(judge(&with(hot)), Gone::TooHot);
        let empty = Signs {
            battery: Some(3),
            ..Signs::default()
        };
        assert_eq!(judge(&with(empty)), Gone::BatteryEmpty);
        let old = Seen {
            last: Some((LEFT - FRESH - 1, full)),
            ..seen()
        };
        assert_eq!(judge(&old), Gone::Unknown, "old signs prove nothing");
    }

    #[test]
    fn one_pair_and_this_machine_are_told_apart_from_a_dead_one() {
        let pair = Seen {
            reached_by: vec![label("shop")],
            ..seen()
        };
        let others = vec![label("shop")];
        assert_eq!(judge(&pair), Gone::OnlyHere { others });
        let here = Seen {
            there: 0,
            together: vec![label("shop"), label("desk")],
            ..seen()
        };
        assert_eq!(judge(&here), Gone::HereOffline);
        let some = Seen {
            there: 1,
            together: vec![label("shop")],
            ..seen()
        };
        assert!(matches!(judge(&some), Gone::Together { .. }));
        // Of two machines, nobody knows which one it is.
        let two = Seen {
            others: 0,
            there: 0,
            ..seen()
        };
        assert_eq!(judge(&two), Gone::Unknown);
    }

    #[test]
    fn tailscale_is_believed_only_after_a_while() {
        let mut online = Seen {
            is_online: Some(true),
            ..seen()
        };
        assert_eq!(judge(&online), Gone::Unknown);
        online.now = LEFT + TAILSCALE_SURE;
        assert_eq!(judge(&online), Gone::NoMurmur);
        online.is_online = Some(false);
        assert_eq!(judge(&online), Gone::Unknown);
    }

    #[test]
    fn many_starts_without_a_stop_are_a_fault() {
        let failing = Seen {
            crashes: CRASHES,
            ..seen()
        };
        assert_eq!(judge(&failing), Gone::Crashes { times: CRASHES });
        let once = Seen {
            crashes: 1,
            ..seen()
        };
        assert_eq!(judge(&once), Gone::Unknown);
    }

    #[test]
    fn the_facts_are_what_was_seen() {
        let facts = facts(&Seen {
            missed_by: vec![label("shop")],
            is_online: Some(false),
            ..seen()
        });
        assert_eq!(
            facts,
            [
                "It did not say that it goes.",
                "shop does not reach it.",
                "Tailscale does not see its computer.",
                "Its last signs: processor 0 %, memory 0 %, fullest disk 0 %.",
            ]
        );
    }
}
