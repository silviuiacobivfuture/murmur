//! Everything an agent exchanged with the Human and with other agents. Messages
//! come from the shared history, prompts of the terminal from the agent's work.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

use murmur_core::{Address, Timestamp};
use murmur_proto::{Actor, EntryId, Event, Failure, Item, WorkKind};

use super::track::Track;
use crate::{
    names::Names,
    threads::{Copy, Entry, as_message, message, same_send},
};

/// Messages asked for at a time.
pub const PAGE: u16 = 60;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
pub enum Filter {
    #[default]
    All,
    Human,
    Agents,
}

pub struct Talk {
    pub entry: Entry,
    /// It is a question of the agent.
    pub asks: bool,
    /// The agent that wrote it, or `None` for a Human.
    pub author: Option<Address>,
    pub to: Address,
}

impl Talk {
    /// Whether it is between the agent and a Human.
    fn is_human(&self) -> bool {
        self.author.as_ref().is_none_or(|author| *author == self.to)
    }
}

/// One line of the list, by its place in `Talks::all` or `Track::pieces`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    Message(usize),
    Prompt(usize),
}

#[derive(Default)]
pub struct Talks {
    items: HashMap<EntryId, Arc<Item>>,
    /// Oldest first.
    pub all: Vec<Talk>,
    pub is_loaded: bool,
    /// There is nothing older.
    pub is_complete: bool,
    pub is_loading: bool,
    pub failure: Option<(Failure, Instant)>,
    /// The version of the history that this belongs to.
    pub seen: Option<u64>,
    pub filter: Filter,
}

impl Talks {
    /// Returns how many messages are new.
    pub fn absorb(&mut self, page: Vec<Item>, is_older: bool, names: &Names) -> usize {
        let is_full = page.len() >= usize::from(PAGE);
        let is_new = |item: &&Item| !self.items.contains_key(&item.id);
        let fresh = page.iter().filter(is_new).count();
        // With a gap to what is known, only the newest are kept.
        if !is_older && is_full && fresh == page.len() {
            self.items.clear();
            self.is_complete = false;
        }
        if !is_full && (is_older || !self.is_loaded) {
            self.is_complete = true;
        }
        let page = page.into_iter().map(|item| (item.id, Arc::new(item)));
        self.items.extend(page);
        self.is_loaded = true;
        self.sort(names);
        fresh
    }

    pub fn oldest(&self) -> Option<Timestamp> {
        self.items.values().map(|item| item.timestamp).min()
    }

    /// Also needed when an agent has a new name.
    pub fn sort(&mut self, names: &Names) {
        let mut items: Vec<_> = self.items.values().collect();
        items.sort_unstable_by_key(|item| (item.timestamp, item.id));
        self.all.clear();
        for stored in items {
            let item = as_message(stored);
            let Some(message) = message(&item) else {
                continue;
            };
            let to = names.receiver(message);
            let copy = Copy {
                id: item.id,
                to: to.clone(),
                state: item.state,
                taken: item.taken_back,
            };
            // What went to a group is stored once for each agent.
            if message.group.is_some()
                && let Some(last) = self.all.last_mut()
                && same_send(&last.entry, &item, message, &to)
            {
                last.entry.copies.push(copy);
                continue;
            }
            self.all.push(Talk {
                author: names.author(&item, message),
                asks: matches!(stored.event, Event::Question(_)),
                to,
                entry: Entry {
                    item: item.clone(),
                    copies: vec![copy],
                    subagent: None,
                },
            });
        }
    }

    /// Messages and prompts in the order of their time. Claude gets messages as
    /// prompts too, so those are left out.
    pub fn merged(&self, track: &Track) -> Vec<Said> {
        let texts = self.all.iter().filter(|talk| talk.author.is_none());
        let texts = texts.filter_map(|talk| talk.entry.message());
        let said: HashSet<_> = texts.map(|message| start(&message.text)).collect();
        let mut all: Vec<(u64, Said)> = Vec::new();
        for (place, talk) in self.all.iter().enumerate() {
            let wanted = match self.filter {
                Filter::All => true,
                Filter::Human => talk.is_human(),
                Filter::Agents => !talk.is_human(),
            };
            if wanted {
                all.push((talk.entry.item.timestamp.millis, Said::Message(place)));
            }
        }
        if self.filter != Filter::Agents {
            for (place, piece) in track.pieces.iter().enumerate() {
                let entry = &piece.entry;
                let is_prompt = entry.actor == Actor::Human && entry.kind == WorkKind::Text;
                if let Some(at) = entry.at.filter(|_| is_prompt)
                    && !said.contains(&start(&entry.text))
                {
                    all.push((at, Said::Prompt(place)));
                }
            }
        }
        all.sort_by_key(|(at, _)| *at);
        all.into_iter().map(|(_, said)| said).collect()
    }
}

/// Enough to recognise a text. Hidden characters differ, since they are taken
/// out of transcripts.
pub(crate) fn start(text: &str) -> String {
    let start: String = text.trim().chars().take(200).collect();
    crate::text::clean(&start)
}
