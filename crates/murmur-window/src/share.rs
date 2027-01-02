//! Rooms shared with another person: what this Human gave to others, and the rooms that
//! others gave to them. Each room is asked now and then, see `ask.rs`.

mod ask;
mod guest;
mod loans;
mod rooms;
mod texts;
pub mod words;

pub use self::{
    guest::{Guesting, Sharing},
    rooms::{Borrowed, Entry, How, What, author},
    texts::{Kept, To},
};

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_core::{Address, Label};
use murmur_proto::{Danger, EntryId, Failure, GuestDone, Item, ShareInfo};

use self::{ask::Read, rooms::Told, texts::Written};
use crate::{app::App, text, views::cards::Cards};

/// Older than this, an end is no news any more after the window was opened again.
const OLD_END: u64 = 24 * 60 * 60 * 1000;
/// After the cards moved, the pointer may be on another one than was meant.
const SETTLE: Duration = Duration::from_millis(600);

/// What a guest had done here, as the daemon knows it, also after their access ended.
#[derive(Default)]
pub struct Did {
    pub list: Vec<GuestDone>,
    at: Option<Instant>,
    /// How many more are shown than at first.
    pub more: usize,
    pub failure: Option<Failure>,
}

/// Something that the owner has to allow first.
pub struct Wait {
    pub key: String,
    pub who: Address,
    pub danger: Danger,
    pub what: String,
    pub at: u64,
}

/// What is on screen in `View::Shared`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub key: String,
    pub agent: Option<Address>,
}

struct Sorted {
    of: Arc<Borrowed>,
    who: Option<Address>,
    items: Arc<[Arc<Item>]>,
}

#[derive(Default)]
pub struct Shares {
    /// By the ID of the room: what the daemon said.
    told: BTreeMap<String, Told>,
    asked: HashMap<String, Instant>,
    reads: HashMap<u64, Read>,
    /// The rooms of others, also those that ended here, until the Human has read it.
    known: BTreeMap<String, Arc<Borrowed>>,
    written: Vec<Written>,
    /// What was picked at the questions of Claude, by the key of a borrowed room.
    cards: HashMap<String, Cards>,
    /// Answered here. They wait there until the next look.
    answered: HashSet<(String, EntryId)>,
    done: HashMap<(String, Label), Did>,
    pub waits: Vec<Wait>,
    pub open: Option<Open>,
    /// How many more cards the Inbox shows than at first.
    pub more: usize,
    /// How many more messages the page of the room shows.
    pub said: usize,
    /// What was said there, as it was sorted last.
    sorted: Option<Sorted>,
    moved: Option<Instant>,
}

impl Shares {
    /// Whether a key names a borrowed room, and not one of this Human.
    pub fn is_key(key: &str) -> bool {
        key.starts_with("shared ")
    }

    pub fn one(&self, key: &str) -> Option<&Arc<Borrowed>> {
        self.known.get(key)
    }

    /// Those that are still told of.
    pub fn borrowed(&self) -> impl Iterator<Item = &Arc<Borrowed>> {
        let is_told = |one: &&Arc<Borrowed>| {
            !(one.is_ended() && one.is_read) || self.texts(one).next().is_some()
        };
        self.known.values().filter(is_told)
    }

    /// The same, to draw them while something changes.
    pub fn all_borrowed(&self) -> Vec<Arc<Borrowed>> {
        self.borrowed().cloned().collect()
    }

    /// What this Human gave in a room and still counts.
    pub fn given(&self, room: &str) -> Vec<&ShareInfo> {
        let all = self.told.get(room).into_iter().flat_map(|told| &told.given);
        let now = text::now();
        let counts = |share: &&ShareInfo| share.until.is_none_or(|until| until > now);
        all.filter(counts).collect()
    }

    pub fn given_to(&self, room: &str, name: &Label) -> Option<&ShareInfo> {
        let mut all = self.given(room).into_iter();
        all.find(|share| share.human.as_ref() == Some(name))
    }

    /// The same in every room, with the ID of that.
    pub fn all_given(&self) -> Vec<(&str, &ShareInfo)> {
        let rooms = self.told.keys();
        let all = rooms.flat_map(|room| {
            let given = self.given(room).into_iter();
            given.map(move |share| (room.as_str(), share))
        });
        all.collect()
    }

    /// The messages of a room or of one agent, newest first. They are sorted only after
    /// another look.
    pub fn said_in(&mut self, one: &Arc<Borrowed>, who: Option<&Address>) -> Arc<[Arc<Item>]> {
        let is_it = |sorted: &&Sorted| Arc::ptr_eq(&sorted.of, one) && sorted.who.as_ref() == who;
        if let Some(sorted) = self.sorted.as_ref().filter(is_it) {
            return sorted.items.clone();
        }
        let items: Arc<[_]> = one.said(who).into();
        self.sorted = Some(Sorted {
            of: one.clone(),
            who: who.cloned(),
            items: items.clone(),
        });
        items
    }

    pub fn cards(&mut self, key: &str) -> &mut Cards {
        self.cards.entry(key.to_owned()).or_default()
    }

    pub fn cards_seen(&self, key: &str) -> Option<&Cards> {
        self.cards.get(key)
    }

    pub fn is_answered(&self, key: &str, item: EntryId) -> bool {
        self.answered.contains(&(key.to_owned(), item))
    }

    /// Whether a click is meant for what is under the pointer.
    pub fn is_steady(&self) -> bool {
        self.moved.is_none_or(|moved| moved.elapsed() > SETTLE)
    }

    /// What can be answered by this Human and was not answered yet.
    pub fn count(&self) -> usize {
        let count = |one: &Arc<Borrowed>| {
            let all = one.entries().into_iter();
            all.filter(|entry| !self.is_answered(&one.key, entry.item.id))
                .count()
        };
        self.borrowed()
            .filter(|one| one.may_answer())
            .map(count)
            .sum()
    }

    pub fn waits_in<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Wait> {
        self.waits.iter().filter(move |wait| wait.key == key)
    }

    pub fn did(&self, room: &str, name: &Label) -> Option<&Did> {
        self.done.get(&(room.to_owned(), name.clone()))
    }

    pub fn more_done(&mut self, room: &str, name: &Label, more: usize) {
        if let Some(did) = self.done.get_mut(&(room.to_owned(), name.clone())) {
            did.more += more;
        }
    }

    /// What is on its way is lost with the connection.
    pub fn reconnected(&mut self) {
        self.reads.clear();
        self.asked.clear();
        for one in self.known.values_mut() {
            if one.older.values().any(|older| older.is_loading) {
                let older = Arc::make_mut(one).older.values_mut();
                older.for_each(|older| older.is_loading = false);
            }
        }
    }

    /// Compares what is there now with what was there before, so that nothing just
    /// vanishes. Returns the rooms that ended since.
    fn settle(&mut self, names: impl Fn(&str) -> String) -> Vec<String> {
        let now = text::now();
        let mut ended = Vec::new();
        for (room, told) in &self.told {
            let fresh = rooms::read(room, &names(room), told, now);
            let keys: HashSet<_> = fresh.iter().map(|one| one.key.clone()).collect();
            for mut one in fresh {
                let before = self.known.remove(&one.key);
                let over = one
                    .until
                    .map_or(0, |until| one.clock(now).saturating_sub(until));
                if before.is_none() && one.is_ended() && over > OLD_END {
                    continue;
                }
                let is_new_end =
                    one.is_ended() && before.as_ref().is_none_or(|one| !one.is_ended());
                if let Some(before) = before {
                    if is_new_end {
                        ended.push(one.owner());
                    }
                    let open: HashSet<_> = one.entries().iter().map(|one| one.item.id).collect();
                    if before
                        .entries()
                        .iter()
                        .any(|one| !open.contains(&one.item.id))
                    {
                        self.moved = Some(Instant::now());
                    }
                    one.is_read = before.is_read && before.is_ended() && one.is_ended();
                    // Of a machine that is away, nobody says what may be done there.
                    if one.how == How::Away && !told.got.iter().any(|got| got.human == one.human) {
                        one.level = before.level;
                    }
                    let before = Arc::unwrap_or_clone(before);
                    (one.older, one.titles) = (before.older, before.titles);
                }
                if one.is_ended() {
                    one.older.clear();
                }
                let titles = one.entries().into_iter();
                let titles: Vec<_> = titles
                    .map(|entry| (entry.item.id, title(&one, &entry)))
                    .collect();
                one.titles.extend(titles);
                self.known.insert(one.key.clone(), Arc::new(one));
            }
            // The owner ended it, so the daemon does not name it any more.
            for one in self.known.values_mut() {
                if one.room == *room && !keys.contains(&one.key) && !one.is_ended() {
                    let one = Arc::make_mut(one);
                    (one.how, one.is_gone) = (How::Ended, true);
                    one.machines.clear();
                    one.older.clear();
                    ended.push(one.owner());
                }
            }
        }
        let known = &self.known;
        self.waits.retain(|wait| {
            let one = known.get(&wait.key);
            one.is_some_and(|one| one.still_waits(wait.danger, &wait.who))
        });
        let waits = |key: &str, id: EntryId| {
            let one = known.get(key);
            one.is_some_and(|one| one.entries().iter().any(|entry| entry.item.id == id))
        };
        self.answered.retain(|(key, id)| waits(key, *id));
        ended
    }

    /// The Human has read that it ended.
    pub fn leave(&mut self, key: &str) {
        self.written.retain(|one| one.key != key);
        self.cards.remove(key);
        if let Some(one) = self.known.get_mut(key) {
            Arc::make_mut(one).is_read = true;
            if one.is_gone {
                self.known.remove(key);
            }
        }
    }
}

/// What a card of a borrowed room is about, in the words of a guest.
pub fn title(one: &Borrowed, entry: &Entry<'_>) -> String {
    let (owner, who) = (one.owner(), entry.who());
    let named = format!("{} on {}", who.agent, who.machine);
    match entry.what {
        What::Dialog(dialog) => match &dialog.ask {
            murmur_proto::Ask::Permission(permission) => {
                let (does, _) = crate::views::dialogs::tool(&permission.tool);
                format!("{named} {does}")
            }
            // Claude asks the owner, and not the one who reads it here.
            murmur_proto::Ask::Questions(all) if all.len() == 1 => {
                format!("{named} asks {owner} a question")
            }
            murmur_proto::Ask::Questions(all) => {
                format!("{named} asks {owner} {} questions", all.len())
            }
        },
        What::Question(_) => format!("{named} asks {owner}"),
        What::Approval(_) => format!("Message to {who}"),
    }
}

impl App {
    pub(crate) fn settle_shares(&mut self) {
        let rooms: HashMap<_, _> = self
            .shares
            .told
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .map(|id| {
                let name = self.room_called(&id);
                (id, name)
            })
            .collect();
        let ended = self
            .shares
            .settle(|id| rooms.get(id).cloned().unwrap_or_default());
        for owner in ended {
            let words = format!("Your access to the room of {owner} ended");
            self.notices.done(words, None);
        }
    }

    /// Opens a borrowed room, or the chat with one of its agents.
    pub(crate) fn open_shared(&mut self, key: &str, agent: Option<Address>) {
        let open = Open {
            key: key.to_owned(),
            agent,
        };
        if self.shares.open.as_ref() != Some(&open) {
            self.shares.said = 0;
            self.shares.open = Some(open);
        }
        self.go(crate::app::View::Shared);
    }

    /// The Human has read that an access ended.
    pub(crate) fn leave_shared(&mut self, key: &str) {
        self.shares.leave(key);
        let is_open = |open: &mut Open| open.key == key;
        if self.shares.open.take_if(is_open).is_some() && self.view == crate::app::View::Shared {
            self.go_back();
        }
    }
}

#[cfg(test)]
mod tests;
