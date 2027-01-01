//! What was answered in the last minutes, by whom and where, so that nothing just
//! vanishes from the list. Only the window remembers it.

use std::collections::{HashMap, HashSet};

use murmur_proto::{Ask, Closed, Delivery, DialogReply, EntryId, Event, InboxItem, Item, Waiting};

use super::{Key, key_of, made_up};
use crate::{
    action::Action,
    app::App,
    manage::Manage,
    outbox::Change,
    text::{self, clean, one_line},
};

const KEPT_MILLIS: u64 = 10 * 60_000;
const MAX: usize = 20;

/// Something that waits no more.
#[derive(Clone)]
pub struct Done {
    pub entry: InboxItem,
    /// When it left the list, in Unix milliseconds.
    pub at: u64,
    /// What the Human said in this window.
    said: Option<String>,
}

#[derive(Default)]
pub struct Answered {
    /// The newest first.
    all: Vec<Done>,
    /// What was said here about something that is still on the list.
    mine: HashMap<Key, String>,
}

impl Answered {
    /// Keeps what left the list. What murmur needed itself is no answer of anybody.
    pub(super) fn note(&mut self, before: Option<&[InboxItem]>, left: &HashSet<Key>) {
        let now = text::now();
        for entry in before.unwrap_or_default() {
            let key = key_of(entry);
            let is_answer = !matches!(
                entry.what,
                Waiting::Answer { .. }
                    | Waiting::Update { .. }
                    | Waiting::Versions { .. }
                    | Waiting::Leaderless { .. }
            );
            if is_answer && !left.contains(&key) {
                let said = self.mine.remove(&key);
                let (entry, at) = (entry.clone(), now);
                self.all.insert(0, Done { entry, at, said });
            }
        }
        self.all.truncate(MAX);
    }

    fn say(&mut self, key: Key, said: String) {
        // The list can be faster than the reply.
        match self.all.iter_mut().find(|done| key_of(&done.entry) == key) {
            Some(done) => done.said = Some(said),
            None => {
                self.mine.insert(key, said);
            }
        }
    }

    pub fn now(&self) -> Vec<Done> {
        let oldest = text::now().saturating_sub(KEPT_MILLIS);
        let all = self.all.iter().filter(|done| done.at >= oldest);
        all.cloned().collect()
    }

    fn entry(&self, key: &Key) -> Option<&InboxItem> {
        let mut all = self.all.iter().map(|done| &done.entry);
        all.find(|entry| key_of(entry) == *key)
    }
}

impl App {
    /// Keeps what the Human said here, for the list of what was answered.
    pub(crate) fn note_answered(&mut self, room: Option<&str>, action: &Action) {
        let word = |allow: bool, yes: &str, no: &str| if allow { yes } else { no }.to_owned();
        let room = room.map_or_else(|| self.here(), str::to_owned);
        let (room, id, said) = match action {
            Action::Change(Change::Decide { message, allow, .. }) => {
                (room, *message, word(*allow, "Allowed here", "Denied here"))
            }
            Action::Manage(manage) => match &**manage {
                Manage::Answer { info, room, allow } => {
                    let said = word(*allow, "Allowed here", "You said no here");
                    (room.clone(), info.id, said)
                }
                _ => return,
            },
            Action::AnswerRole { id, allow, .. } => {
                (room, *id, word(*allow, "Accepted here", "Refused here"))
            }
            Action::Answer(id, _, said) => {
                let said = format!("You answered here: {}", one_line(said, 200));
                (room, *id, said)
            }
            Action::Task {
                key: Some(key),
                said,
            } => (room, made_up(key), format!("{said} here")),
            Action::Dialog { dialog, reply, .. } => {
                let said = match reply {
                    DialogReply::Allow(allow) => word(*allow, "Allowed once here", "Denied here"),
                    DialogReply::Picks(_) => {
                        let key = (room.clone(), Some(*dialog));
                        let said = self.picked(&key, reply);
                        format!("You answered here: {said}")
                    }
                };
                (room, *dialog, said)
            }
            _ => return,
        };
        self.inbox.answered.say((room, Some(id)), said);
    }

    /// What was chosen and written, in the words of the choices.
    fn picked(&self, key: &Key, reply: &DialogReply) -> String {
        let listed = self.inbox.items.iter().flatten();
        let entry = listed
            .chain(self.inbox.open.iter())
            .find(|entry| key_of(entry) == *key)
            .or_else(|| self.inbox.answered.entry(key));
        let questions = match entry.map(|entry| &entry.what) {
            Some(Waiting::Dialog { item }) => match &item.event {
                Event::Dialog(dialog) => match &dialog.ask {
                    Ask::Questions(questions) => questions.as_slice(),
                    Ask::Permission(_) => &[],
                },
                _ => &[],
            },
            _ => &[],
        };
        let DialogReply::Picks(picks) = reply else {
            return String::new();
        };
        let words = picks.iter().zip(questions).map(|(pick, question)| {
            let chosen = pick.options.iter();
            let chosen = chosen.filter_map(|index| question.options.get(usize::from(*index)));
            let chosen = chosen.map(|option| option.label.as_str());
            let own = Some(pick.other.as_str()).filter(|own| !own.is_empty());
            chosen.chain(own).collect::<Vec<_>>().join(", ")
        });
        one_line(&words.collect::<Vec<_>>().join(" · "), 200)
    }

    /// What became of it, in a few words.
    pub(crate) fn how_ended(&self, done: &Done) -> String {
        if let Some(said) = &done.said {
            return said.clone();
        }
        let unknown = || "Settled on another screen".to_owned();
        let item = match &done.entry.what {
            Waiting::Approval { item } | Waiting::Question { item } | Waiting::Dialog { item } => {
                item
            }
            _ => return unknown(),
        };
        // Of another room there is no history here.
        if !self.is_here(&done.entry.room) {
            return unknown();
        }
        let by = |word: &str, item: &Item| format!("{word} by {}", by_human(item));
        let id = item.id;
        match &item.event {
            Event::Dialog(_) => match self.closed(id) {
                Some(Closed::Terminal) => "Answered in its terminal".into(),
                Some(Closed::Cancelled) => {
                    "Not needed any more: the agent was stopped, or it went on without an answer"
                        .into()
                }
                Some(Closed::Expired) => "Denied, because nobody answered within 10 minutes".into(),
                Some(Closed::Murmur(answer)) => {
                    let answer = self.last(|item| item.id == answer);
                    answer.map_or_else(unknown, |item| by("Answered", item))
                }
                None => unknown(),
            },
            Event::Question(_) => {
                let is_answer = |item: &Item| {
                    crate::threads::message(item).is_some_and(|one| one.reply_to == Some(id))
                };
                let answer = self.last(is_answer);
                answer.map_or_else(unknown, |item| by("Answered", item))
            }
            _ => {
                let decided = self.last(
                    |item| matches!(item.event, Event::Decision { message, .. } if message == id),
                );
                if let Some(item) = decided
                    && let Event::Decision { allow, .. } = item.event
                {
                    return by(if allow { "Allowed" } else { "Denied" }, item);
                }
                match self.last(|item| item.id == id) {
                    Some(now) if now.state == Some(Delivery::Rejected) => {
                        format!("Denied on {}", item.machine)
                    }
                    _ => unknown(),
                }
            }
        }
    }

    fn last(&self, is_it: impl Fn(&Item) -> bool) -> Option<&Item> {
        let mut newest = self.model.history.oldest_first().rev();
        newest.find(|item| is_it(item)).map(AsRef::as_ref)
    }

    /// How a dialog of the shown room ended, from the history.
    pub(crate) fn closed(&self, id: EntryId) -> Option<Closed> {
        let mut newest = self.model.history.oldest_first().rev();
        newest.find_map(|item| match item.event {
            Event::DialogClosed { dialog, how } if dialog == id => Some(how),
            _ => None,
        })
    }
}

fn by_human(item: &Item) -> String {
    let human = item.other_human.as_deref();
    let human = human.map_or_else(|| "you".into(), clean);
    format!("{human} on {}", item.machine)
}
