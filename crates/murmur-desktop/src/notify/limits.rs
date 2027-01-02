//! Tells the Human that an agent waits at a limit, and that a rule ends. The Inbox has what
//! to do about it.

use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

use murmur_core::Address;
use murmur_proto::{EntryId, NamedRule, NewsKind, Status};

use super::{Notice, Notifier};

/// By room. What is there at the first look is no news.
#[derive(Default)]
pub(super) struct Told(HashMap<String, Known>);

#[derive(Default)]
struct Known {
    /// Since when each agent waits.
    reached: HashMap<Address, u64>,
    /// The rules with an end, and whether that was told.
    rules: HashMap<EntryId, (NamedRule, bool)>,
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

impl Told {
    /// Each with a title and what to do.
    fn note(&mut self, room: &str, status: &Status, now: u64) -> Vec<[String; 2]> {
        let held = self.0.get(room);
        let mut known = Known::default();
        let mut news = Vec::new();
        for machine in &status.machines {
            let facts = machine.facts.iter().flat_map(|facts| &facts.limits);
            for (name, facts) in facts {
                let Some(reached) = &facts.reached else {
                    continue;
                };
                let agent = Address {
                    agent: name.clone(),
                    machine: machine.name.clone(),
                };
                let before = held.and_then(|held| held.reached.get(&agent));
                if held.is_some() && before != Some(&reached.since) {
                    let title = format!("{agent} waits at a limit");
                    news.push([title, reached.what(&agent.to_string())]);
                }
                known.reached.insert(agent, reached.since);
            }
        }
        for rule in &status.settings.timed {
            let was_told = held.and_then(|held| held.rules.get(&rule.id));
            let was_told = was_told.is_some_and(|(_, was_told)| *was_told);
            let is_soon = rule.is_soon(now);
            if held.is_some() && is_soon && !was_told {
                news.push(["A rule ends soon".into(), rule.what()]);
            }
            known
                .rules
                .insert(rule.id, (rule.clone(), was_told || is_soon));
        }
        // One that the Human changed went before its time.
        let gone = held.iter().flat_map(|held| held.rules.values());
        for (rule, _) in gone.filter(|(rule, _)| !known.rules.contains_key(&rule.id)) {
            if rule.at.is_some_and(|at| at <= now) {
                let then = format!("{} This does not count any more.", rule.what());
                news.push(["A rule ended".into(), then]);
            }
        }
        self.0.insert(room.to_owned(), known);
        news
    }
}

impl Notifier {
    /// Call it whenever the status of a room changed, and with `None` if this machine left.
    pub fn set_limits(&mut self, room: &str, status: Option<&Status>) {
        let Some(status) = status else {
            self.limits.0.remove(room);
            return;
        };
        let news = self.limits.note(room, status, now());
        if news.is_empty() {
            return;
        }
        self.set_status(status);
        for [title, body] in news {
            let notice = self.titles.place(Notice {
                news: Some(NewsKind::Limit),
                title,
                body,
                approval: None,
                asks: false,
            });
            // It falls back by itself; what is left is for `murmur doctor`.
            let _ = self.fall_back(&notice);
        }
    }
}

#[cfg(test)]
mod tests {
    use murmur_core::{MachineId, Policy};
    use murmur_proto::{ApprovalOf, Ends, RoomSettings};

    use super::*;

    const MINUTE: u64 = 60_000;

    fn with_rule(at: Option<u64>) -> Status {
        let rule = at.map(|at| NamedRule {
            id: EntryId {
                author: MachineId([1; 32]),
                sequence: 1,
            },
            of: ApprovalOf::Room,
            policy: Policy::Auto,
            ends: Ends::At { at },
            since: 0,
            at: Some(at),
        });
        Status {
            settings: RoomSettings {
                timed: rule.into_iter().collect(),
                ..RoomSettings::default()
            },
            ..Status::default()
        }
    }

    #[test]
    fn the_end_of_a_rule_is_told_before_and_after_once() {
        let mut told = Told::default();
        let titles = |told: &mut Told, status: &Status, minute: u64| {
            let news = told.note("shop", status, minute * MINUTE);
            let titles = news.into_iter().map(|[title, _]| title);
            titles.collect::<Vec<_>>()
        };
        let status = with_rule(Some(60 * MINUTE));
        assert!(titles(&mut told, &status, 1).is_empty());
        assert!(titles(&mut told, &status, 40).is_empty());
        assert_eq!(titles(&mut told, &status, 52), ["A rule ends soon"]);
        assert!(titles(&mut told, &status, 53).is_empty());
        let over = with_rule(None);
        assert_eq!(titles(&mut told, &over, 60), ["A rule ended"]);
        assert!(titles(&mut told, &over, 61).is_empty());
    }

    #[test]
    fn a_rule_that_the_human_took_away_did_not_end() {
        let mut told = Told::default();
        told.note("shop", &with_rule(Some(60 * MINUTE)), MINUTE);
        assert!(told.note("shop", &with_rule(None), 2 * MINUTE).is_empty());
    }
}
