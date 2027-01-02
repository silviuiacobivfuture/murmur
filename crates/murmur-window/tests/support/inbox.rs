//! What waits in all rooms, as the real daemon lists it.

use murmur_core::Label;
use murmur_proto::{Answer, EntryId, Event, InboxItem, Item, Leading, Question, Reply, Waiting};

use super::{State, data, people::HOME};

/// A failure with this code makes the list fail as well.
pub const FAILS: &str = "inbox.fails";

/// What blocks an agent first, then answers that were not read, oldest first.
pub fn list(state: &State) -> Reply {
    if let Some(failure) = state.refuse.as_ref().filter(|one| one.code == FAILS) {
        return Reply::Failed(failure.clone());
    }
    let (mut blocking, mut answers) = (Vec::new(), Vec::new());
    let others = state.elsewhere.iter().map(|(id, one)| (id.as_str(), one));
    for (id, one) in [(HOME, state)].into_iter().chain(others) {
        let status = &one.status;
        let Some(name) = &status.room else {
            continue;
        };
        let entry = |since: u64, what| {
            let item = InboxItem {
                room: id.into(),
                room_name: name.clone(),
                what,
            };
            (since, item)
        };
        let time = |item: &Item| item.timestamp.millis;
        for item in status.approvals.iter().cloned() {
            blocking.push(entry(time(&item), Waiting::Approval { item }));
        }
        for item in status.questions.iter().cloned() {
            blocking.push(entry(time(&item), Waiting::Question { item }));
        }
        for item in status.dialogs.iter().cloned() {
            blocking.push(entry(time(&item), Waiting::Dialog { item }));
        }
        for change in status.changes.iter().cloned() {
            blocking.push(entry(change.at, Waiting::Change { change }));
        }
        for (since, what) in super::board::waiting(status) {
            blocking.push(entry(since, what));
        }
        if let Leading::Away { agent, since, .. } = &status.roles.leading
            && status.roles.lead_asks.is_some()
        {
            let (agent, since) = (agent.clone(), *since);
            blocking.push(entry(
                since,
                Waiting::Leaderless {
                    agent,
                    since,
                    removed: false,
                },
            ));
        }
        let is_new =
            |item: &&Item| matches!(item.event, Event::Answer(_)) && !one.read.contains(&item.id);
        for item in one.history.iter().filter(is_new) {
            answers.push(entry(time(item), Waiting::Answer { item: item.clone() }));
        }
    }
    let is_new =
        |item: &&Item| matches!(item.event, Event::Answer(_)) && !state.read.contains(&item.id);
    for item in state.routing.chat.iter().filter(is_new) {
        let entry = InboxItem {
            room: String::new(),
            room_name: label("router"),
            what: Waiting::Answer { item: item.clone() },
        };
        answers.push((item.timestamp.millis, entry));
    }
    blocking.sort_by_key(|(since, _)| *since);
    answers.sort_by_key(|(since, _)| *since);
    let items = blocking.into_iter().chain(answers);
    Reply::Inbox {
        items: items.map(|(_, item)| item).collect(),
        more: false,
    }
}

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

/// What an agent on the desk answered to the Human.
pub fn answer(n: u64, from: &str, minutes: u64, text: &str) -> Item {
    let answer = Answer {
        from: label(from),
        to: EntryId {
            author: data::DESK,
            sequence: 1,
        },
        group: None,
        text: text.into(),
    };
    data::item(
        data::DESK,
        "desk",
        n,
        minutes * data::MINUTE,
        Event::Answer(answer),
    )
}

/// What an agent on the desk asks the Human.
pub fn question(n: u64, from: &str, text: &str) -> Item {
    let question = Question {
        from: label(from),
        text: text.into(),
        why: "The numbers of November depend on it".into(),
        options: vec!["Round them".into(), "Keep every digit".into()],
    };
    data::item(
        data::DESK,
        "desk",
        n,
        data::MINUTE,
        Event::Question(question),
    )
}
