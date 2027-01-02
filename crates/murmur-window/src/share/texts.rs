//! What a guest wrote and did not send. It is only in memory, and it never just vanishes:
//! what has nothing left that it could go to stays until the Human copied it.

use murmur_core::Address;
use murmur_proto::EntryId;

use super::{Borrowed, How, Shares};
use crate::views::choices::Draft;

/// Where it was to go.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum To {
    Agent(Address),
    Question(EntryId),
    /// A question of Claude. What was written there is with its choices.
    Dialog(EntryId),
}

pub struct Written {
    pub key: String,
    pub to: To,
    pub text: String,
    pub label: String,
}

/// A text, with what it was for.
pub struct Kept {
    pub to: To,
    pub text: String,
    pub label: String,
}

impl Shares {
    pub fn text_for(&self, key: &str, to: &To) -> &str {
        let mut all = self.written.iter();
        let found = all.find(|one| one.key == key && one.to == *to);
        found.map_or("", |one| &one.text)
    }

    pub fn write(&mut self, key: &str, to: &To, text: String, label: impl FnOnce() -> String) {
        let found = self
            .written
            .iter()
            .position(|one| one.key == key && one.to == *to);
        match found {
            Some(at) if text.is_empty() => drop(self.written.remove(at)),
            Some(at) => self.written[at].text = text,
            None if text.is_empty() => {}
            None => self.written.push(Written {
                key: key.to_owned(),
                to: to.clone(),
                text,
                label: label(),
            }),
        }
    }

    pub fn drop_text(&mut self, key: &str, to: &To) {
        if let To::Dialog(id) = to {
            self.cards(key).drafts.remove(id);
        }
        self.write(key, to, String::new(), String::new);
    }

    /// All that is written for one borrowed room.
    pub fn texts(&self, one: &Borrowed) -> impl Iterator<Item = Kept> {
        let written = self.written.iter();
        let written = written.filter(|text| text.key == one.key && !text.text.trim().is_empty());
        let written = written.map(|text| Kept {
            to: text.to.clone(),
            text: text.text.clone(),
            label: text.label.clone(),
        });
        let drafts = self.cards.get(&one.key);
        let drafts = drafts.into_iter().flat_map(|cards| &cards.drafts);
        let drafts = drafts.filter_map(|(id, drafts)| {
            let text = words(drafts);
            let title = one.titles.get(id);
            let title = title.map_or("a question of Claude", String::as_str);
            let is_kept = !text.is_empty() && !self.is_answered(&one.key, *id);
            is_kept.then(|| Kept {
                to: To::Dialog(*id),
                text,
                label: format!("Answer to: {title}"),
            })
        });
        written.chain(drafts).collect::<Vec<_>>().into_iter()
    }

    /// Those whose question was answered by somebody else, or whose agent is gone. Less
    /// access than before makes a text just as useless, also while a machine is away.
    pub fn lost(&self, one: &Borrowed, is_sending: impl Fn(&To) -> bool) -> Vec<Kept> {
        let waits = |id: EntryId| one.entries().iter().any(|entry| entry.item.id == id);
        let has_away = one.machines.iter().any(|there| there.how == How::Away);
        let is_lost = |kept: &Kept| {
            let (may, is_there) = match &kept.to {
                To::Agent(who) => {
                    let mut all = one.machines.iter();
                    let is_away =
                        all.any(|there| there.machine == who.machine && there.how == How::Away);
                    (one.may_write_to(who), is_away || one.agent(who).is_some())
                }
                // On which machine it was is not known any more.
                To::Question(id) | To::Dialog(id) => (one.may_answer(), has_away || waits(*id)),
            };
            // An answer on its way is not lost yet.
            one.is_ended() || !may || one.how == How::Open && !is_there && !is_sending(&kept.to)
        };
        self.texts(one).filter(is_lost).collect()
    }

    /// How many texts closing the window would lose.
    pub fn unsent(&self) -> usize {
        let all = self.known.values();
        all.map(|one| self.texts(one).count()).sum()
    }

    pub fn forget_texts(&mut self) {
        self.written.clear();
        self.cards
            .values_mut()
            .for_each(|cards| cards.drafts.clear());
    }
}

/// What was written at the questions of a dialog, without what was only picked.
fn words(drafts: &[Draft]) -> String {
    let all = drafts.iter().flat_map(|draft| {
        let own = draft.own.then_some(draft.other.trim());
        let note = draft.noted.then_some(draft.notes.trim());
        own.into_iter().chain(note)
    });
    let all: Vec<_> = all.filter(|text| !text.is_empty()).collect();
    all.join("\n")
}
