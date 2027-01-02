//! What people write to each other, as the daemon tells it. Tests of the page and of the
//! window use it.

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{
    Attachment, EntryId, Failure, PeopleAsk, PeopleReply, PersonLine, PersonState, Reply, Status,
};

/// With each person, newest first.
pub type Talks = BTreeMap<Label, Vec<PersonLine>>;

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    u64::try_from(since.unwrap().as_millis()).unwrap()
}

fn line(talks: &Talks, is_yours: bool, text: &str) -> PersonLine {
    let sequence = 7_000 + talks.values().map(Vec::len).sum::<usize>() as u64;
    PersonLine {
        id: EntryId {
            author: MachineId([if is_yours { 1 } else { 3 }; 32]),
            sequence,
        },
        at: Timestamp {
            millis: now() - 1,
            counter: u32::try_from(sequence).unwrap(),
        },
        is_yours,
        machine: if is_yours { "station" } else { "laptop" }.parse().unwrap(),
        text: text.into(),
        attachments: Vec::new(),
        reply_to: None,
        state: PersonState::Waits,
    }
}

fn human<'a>(status: &'a mut Status, name: &Label) -> Option<&'a mut murmur_proto::HumanInfo> {
    let mut humans = status.humans.iter_mut();
    humans.find(|human| human.name.as_ref() == Some(name))
}

/// Somebody writes to the Human.
pub fn wrote(talks: &mut Talks, status: &mut Status, who: &str, text: &str) {
    let who: Label = who.parse().unwrap();
    let line = line(talks, false, text);
    let chat = human(status, &who).unwrap().chat.get_or_insert_default();
    chat.unread += 1;
    chat.wrote_at = Some(line.at.millis);
    chat.last_at = Some(line.at.millis);
    talks.entry(who).or_default().insert(0, line);
}

/// What the Human wrote is in this state now.
pub fn is_now(talks: &mut Talks, who: &str, state: PersonState) {
    let lines = talks.get_mut(&who.parse::<Label>().unwrap()).unwrap();
    let own = lines.iter_mut().filter(|line| line.is_yours);
    own.for_each(|line| line.state = state);
}

pub fn answer(talks: &mut Talks, status: &mut Status, ask: &PeopleAsk) -> Reply {
    let (PeopleAsk::Talk { with: name, .. }
    | PeopleAsk::Write { to: name, .. }
    | PeopleAsk::Seen { with: name }
    | PeopleAsk::Block { who: name, .. }) = ask;
    let Some(human) = human(status, name) else {
        return Reply::Failed(Failure {
            code: "human.unknown".into(),
            message: format!("nobody here is called {name}"),
            why: "they left the room or have another name now".into(),
            fix: "look who is in the room".into(),
        });
    };
    let chat = human.chat.get_or_insert_default();
    match ask {
        PeopleAsk::Talk {
            with,
            before,
            limit,
        } => {
            let lines = talks.get(with).into_iter().flatten();
            let mut lines: Vec<_> = lines
                .filter(|line| before.is_none_or(|before| line.at < before))
                .cloned()
                .collect();
            let more = lines.len() > usize::from(*limit);
            lines.truncate((*limit).into());
            return Reply::People(PeopleReply::Talk { lines, more });
        }
        PeopleAsk::Write {
            to,
            text,
            files,
            reply_to,
        } => {
            let attachments = files.iter().map(|file| Attachment {
                hash: [9; 32],
                name: file.file_name().unwrap().to_string_lossy().into(),
                size: 3,
                media_type: "text/plain".into(),
            });
            let line = PersonLine {
                attachments: attachments.collect(),
                reply_to: *reply_to,
                ..line(talks, true, text)
            };
            chat.last_at = Some(line.at.millis);
            let id = line.id;
            talks.entry(to.clone()).or_default().insert(0, line);
            return Reply::People(PeopleReply::Written { id });
        }
        PeopleAsk::Seen { .. } => chat.unread = 0,
        PeopleAsk::Block { blocked, .. } => chat.is_blocked = *blocked,
    }
    Reply::Done
}
