//! Subagents, what was written to them, and a turn that ended by an error. Also used by
//! the tests of the window.

use murmur_core::{Address, Label, Timestamp};
use murmur_proto::{
    Delivery, EndedSubagent, EntryId, Event, Item, LastTurn, Message, NamedSubagent, Packed,
    Sender, Status, Subagent, SubagentEnd, TurnEnd,
};

use super::{MINUTE, facts, now};

/// Two that run and three that ended, one in each way.
pub fn subagents(status: &mut Status, machine: &str, agent: &str) {
    let facts = facts(status, &machine.parse().unwrap());
    let agent: Label = agent.parse().unwrap();
    let running = |id: &str, kind: &str, minutes: u64, task: &str, doing: &str| Subagent {
        id: id.into(),
        kind: kind.into(),
        since: now() - minutes * MINUTE,
        task: task.into(),
        doing: doing.into(),
    };
    facts.subagents.insert(
        agent.clone(),
        vec![
            running(
                "a1",
                "Explore",
                3,
                "Find where the login is checked",
                "Read: src/session/login.rs",
            ),
            running("a2", "general-purpose", 1, "Write tests for the basket", ""),
        ],
    );
    let ended = |id: &str, kind: &str, task: &str, minutes, how, said: &str| EndedSubagent {
        id: id.into(),
        kind: kind.into(),
        task: task.into(),
        since: now() - (minutes + 2) * MINUTE,
        at: now() - minutes * MINUTE,
        how,
        said: said.into(),
    };
    facts.ended_subagents.insert(
        agent,
        vec![
            ended(
                "e1",
                "Explore",
                "Look for unused texts",
                9,
                SubagentEnd::WithClaude,
                "",
            ),
            ended(
                "e2",
                "general-purpose",
                "Check the links",
                6,
                SubagentEnd::Failed,
                "I could not reach the test server.",
            ),
            ended(
                "e3",
                "Plan",
                "Plan the new basket",
                4,
                SubagentEnd::Done,
                "The basket needs three parts: a list of lines, the total, and a way to pay. **Begin** with the list.",
            ),
        ],
    );
}

/// What the Human wrote to those of `subagents`, in each state, oldest first.
pub fn told(status: &Status, machine: &str, agent: &str) -> Vec<Item> {
    let mut machines = status.machines.iter();
    let found = machines.find(|one| one.name.as_str() == machine).unwrap();
    let to: Address = format!("{agent}@{machine}").parse().unwrap();
    let texts = [
        ("e3", "Leave out the voucher.", Delivery::Expired),
        ("a1", "Look at the phone app too.", Delivery::Delivered),
        ("a1", "Skip the old login, please.", Delivery::Ready),
    ];
    let mut all = Vec::new();
    for (index, (id, text, state)) in texts.into_iter().enumerate() {
        let named = NamedSubagent {
            id: id.into(),
            ..NamedSubagent::default()
        };
        let age = [5 * MINUTE, 2 * MINUTE, 8_000][index];
        all.push(Item {
            id: EntryId {
                author: found.id,
                sequence: 7_100 + index as u64,
            },
            machine: found.name.clone(),
            timestamp: Timestamp {
                millis: now() - age,
                counter: 0,
            },
            event: Event::ToSubagent {
                message: Message {
                    from: Sender::User,
                    machine: found.id,
                    to: to.clone(),
                    group: None,
                    text: text.into(),
                    attachments: vec![],
                    reply_to: None,
                    hops: 0,
                },
                subagent: Packed::new(&named).unwrap(),
            },
            state: Some(state),
            reason: None,
            other_human: None,
            by_murmur: false,
            taken_back: false,
            by_guest: None,
        });
    }
    all
}

/// An error stopped the last turn of this agent.
pub fn stopped(status: &mut Status, machine: &str, agent: &str) {
    let turn = LastTurn {
        end: TurnEnd::Error {
            kind: "rate_limit".into(),
            until: None,
        },
        at: now() - 7 * MINUTE,
    };
    let facts = facts(status, &machine.parse().unwrap());
    facts.turns.insert(agent.parse().unwrap(), turn);
}
