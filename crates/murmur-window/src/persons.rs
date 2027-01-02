//! Chats with other people of the room: what was said, as the daemon tells it, and what
//! the Human writes. It is apart from the history, which agents can read too.

pub mod wishes;

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::Label;
use murmur_proto::{
    EntryId, Failure, HumanInfo, PERSON_LINES, PeopleAsk, PeopleReply, PersonChat, PersonLine,
    Reply, Request,
};
use serde::{Deserialize, Serialize};

use self::wishes::{Wishes, Wishing};
use crate::{
    action::Action,
    app::{App, View},
    drafts,
    views::talk::Draft,
};

/// Messages that are shown at first, and how many more each time.
const PAGE: usize = 50;
/// A failed look is not repeated at once.
const AGAIN: Duration = Duration::from_secs(5);

/// The ID of a room, and a person in it.
pub type Who = (String, Label);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Meeting {
    Write(Label),
    Block(Label, bool),
    /// About an agent that people ask each other for.
    Wish(Wishing),
}

impl Meeting {
    pub fn failed(&self) -> String {
        match self {
            Self::Write(to) => format!("{to} did not get your message. Your text is kept"),
            Self::Block(who, _) => format!("Nothing changed for {who}"),
            Self::Wish(wishing) => wishing.failed(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Write(to) => format!("Sent to {to}"),
            Self::Block(who, true) => format!("You get nothing from {who} now"),
            Self::Block(who, false) => format!("You get what {who} writes again"),
            Self::Wish(wishing) => wishing.succeeded(),
        }
    }
}

impl From<Meeting> for Action {
    fn from(meeting: Meeting) -> Self {
        Self::Meet(meeting)
    }
}

/// What both wrote, newest first.
#[derive(Default)]
pub struct Said {
    pub lines: Vec<PersonLine>,
    pub more: bool,
    pub failure: Option<Failure>,
    pub is_loaded: bool,
    /// The first new message when it was opened, and how many there were.
    pub fresh: Option<(EntryId, usize)>,
    limit: usize,
    /// Something changed since it was asked for.
    is_stale: bool,
    /// What came so far of an answer that takes several requests.
    coming: Option<Vec<PersonLine>>,
    asked: Option<Instant>,
}

enum Read {
    Talk(Who),
    /// That it was seen, which nobody waits for.
    Seen,
    /// Of a room.
    Wishes(String),
}

#[derive(Default)]
pub struct Persons {
    /// Whose chat is open.
    pub open: Option<Label>,
    said: HashMap<Who, Said>,
    pub drafts: BTreeMap<Who, Draft>,
    reads: HashMap<u64, Read>,
    pub wishes: Wishes,
    /// The newest message that was told to be seen.
    seen: Option<(Who, u64)>,
    /// The field takes the keys in the next frame.
    pub focus: bool,
}

/// A draft as it is kept while the window is closed.
#[derive(Serialize, Deserialize)]
struct Kept {
    room: String,
    person: Label,
    text: String,
    files: Vec<PathBuf>,
}

fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("people.json")
}

impl Persons {
    pub fn said(&self, who: &Who) -> Option<&Said> {
        self.said.get(who)
    }

    pub fn stale(&mut self) {
        self.said.values_mut().for_each(|said| said.is_stale = true);
        self.wishes.stale();
    }

    pub fn older(&mut self, who: &Who) {
        if let Some(said) = self.said.get_mut(who) {
            said.limit += PAGE;
            said.is_stale = true;
        }
    }

    pub fn retry(&mut self, who: &Who) {
        if let Some(said) = self.said.get_mut(who) {
            (said.is_stale, said.asked) = (true, None);
        }
    }

    pub fn unsent(&self) -> usize {
        let drafts = self.drafts.values();
        drafts
            .filter(|draft| !draft.sending && !draft.is_empty())
            .count()
    }

    pub fn keep(&self, preferences: &Path) {
        let path = beside(preferences);
        let unsent = self.drafts.iter();
        let kept: Vec<_> = unsent
            .filter(|(_, draft)| !draft.sending && !draft.is_empty())
            .map(|((room, person), draft)| Kept {
                room: room.clone(),
                person: person.clone(),
                text: draft.text.clone(),
                files: draft.files.clone(),
            })
            .collect();
        let _ = std::fs::remove_file(&path);
        if !kept.is_empty() {
            // The window is closing, so there is nobody to tell if this fails.
            let _ = drafts::write(&path, &kept);
        }
    }

    /// Takes what was kept, once.
    pub fn take(preferences: &Path) -> Self {
        let path = beside(preferences);
        let kept = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(path);
        let kept: Vec<Kept> = serde_json::from_slice(&kept).unwrap_or_default();
        let drafts = kept.into_iter().map(|kept| {
            let draft = Draft {
                text: kept.text,
                files: kept.files,
                ..Draft::default()
            };
            ((kept.room, kept.person), draft)
        });
        Self {
            drafts: drafts.collect(),
            ..Self::default()
        }
    }
}

impl App {
    /// Everybody else in the shown room.
    pub(crate) fn persons(&self) -> Vec<HumanInfo> {
        let status = self.model.status.iter();
        let humans = status.flat_map(|status| &status.humans);
        humans.filter(|human| !human.is_you).cloned().collect()
    }

    pub(crate) fn person(&self, name: &Label) -> Option<HumanInfo> {
        let mut all = self.persons().into_iter();
        all.find(|human| human.name.as_ref() == Some(name))
    }

    /// The person whose chat is on screen.
    pub(crate) fn person_shown(&self) -> Option<Label> {
        let open = self.persons.open.clone();
        open.filter(|_| self.view == View::Person)
    }

    /// Messages of people that the Human did not see yet.
    pub(crate) fn persons_unread(&self) -> usize {
        let chats = self.persons().into_iter().filter_map(|human| human.chat);
        chats
            .filter(|chat| !chat.is_blocked)
            .map(|chat| chat.unread)
            .sum()
    }

    pub(crate) fn open_person(&mut self, name: Label) {
        let unread = self.person(&name).and_then(|human| human.chat);
        let unread = unread.map_or(0, |chat: PersonChat| chat.unread);
        let who = (self.here(), name.clone());
        let mut said = self.persons.said.remove(&who).unwrap_or_default();
        said.limit = PAGE.max(unread);
        // What is new is known once the lines are here.
        (said.is_stale, said.is_loaded, said.fresh) = (true, false, None);
        self.persons.said.insert(who, said);
        self.persons.open = Some(name);
        self.persons.focus = true;
        self.go(View::Person);
    }

    /// Runs in every frame, and asks only for the chat that is open.
    pub(crate) fn tend_persons(&mut self, ctx: &Context) {
        let Some(name) = self.person_shown() else {
            return;
        };
        if !self.model.is_online() || self.person(&name).is_none() {
            return;
        }
        let who = (self.here(), name);
        // It was open when the window was closed.
        let said = self
            .persons
            .said
            .entry(who.clone())
            .or_insert_with(|| Said {
                limit: PAGE,
                is_stale: true,
                ..Said::default()
            });
        if !said.is_stale || said.coming.is_some() {
            return;
        }
        if let Some(asked) = said.asked.filter(|_| said.failure.is_some())
            && asked.elapsed() < AGAIN
        {
            return ctx.request_repaint_after(AGAIN);
        }
        (said.is_stale, said.asked) = (false, Some(Instant::now()));
        said.coming = Some(Vec::new());
        self.ask_person(who);
    }

    fn ask_person(&mut self, who: Who) {
        let Some(said) = self.persons.said.get_mut(&who) else {
            return;
        };
        let known = said.coming.as_deref().unwrap_or_default();
        let left = said.limit.saturating_sub(known.len());
        let request = Request::People(PeopleAsk::Talk {
            with: who.1.clone(),
            before: known.last().map(|line| line.at),
            limit: u16::try_from(left).map_or(PERSON_LINES, |left| left.min(PERSON_LINES)),
        });
        match self.link.ask_in(None, request) {
            Some(id) => drop(self.persons.reads.insert(id, Read::Talk(who))),
            None => (said.coming, said.is_stale) = (None, true),
        }
    }

    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn person_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let Some(read) = self.persons.reads.remove(&id) else {
            return Some(result);
        };
        let who = match read {
            Read::Talk(who) => who,
            Read::Wishes(room) => {
                self.persons.wishes.came(room, result);
                return None;
            }
            Read::Seen => {
                if result.is_err() {
                    self.persons.seen = None;
                }
                return None;
            }
        };
        let unread = self.person(&who.1).and_then(|human| human.chat);
        let unread = unread.map_or(0, |chat| chat.unread);
        let said = self.persons.said.get_mut(&who)?;
        match result {
            Ok(Reply::People(PeopleReply::Talk { lines, more })) => {
                let mut all = said.coming.take().unwrap_or_default();
                let is_more = more && !lines.is_empty() && all.len() + lines.len() < said.limit;
                all.extend(lines);
                if is_more {
                    said.coming = Some(all);
                    self.ask_person(who);
                    return None;
                }
                if !said.is_loaded {
                    let theirs = all.iter().filter(|line| !line.is_yours);
                    let first = theirs.take(unread).last();
                    said.fresh = first.map(|line| (line.id, unread));
                }
                (said.lines, said.more, said.failure) = (all, more, None);
                said.is_loaded = true;
            }
            // What was there stays.
            Ok(_) => said.coming = None,
            Err(failure) => {
                (said.coming, said.is_stale) = (None, true);
                said.failure = Some(failure);
            }
        }
        None
    }

    /// The end of the chat is on screen, in front of the Human.
    pub(crate) fn see_person(&mut self, name: &Label) {
        let chat = self.person(name).and_then(|human| human.chat);
        let Some(chat) = chat.filter(|chat| chat.unread > 0 && !chat.is_blocked) else {
            return;
        };
        let now = ((self.here(), name.clone()), chat.wrote_at.unwrap_or(0));
        if self.persons.seen.as_ref() == Some(&now) {
            return;
        }
        let request = Request::People(PeopleAsk::Seen { with: name.clone() });
        if let Some(id) = self.link.ask_in(None, request) {
            self.persons.reads.insert(id, Read::Seen);
            self.persons.seen = Some(now);
        }
    }

    pub(crate) fn attach_person(&mut self, name: Label, files: Vec<PathBuf>) {
        let who = (self.here(), name);
        self.persons.drafts.entry(who).or_default().add(files);
        self.persons.focus = true;
    }

    pub(crate) fn block_person(name: &Label, blocked: bool) -> (Action, Request) {
        let (who, meeting) = (name.clone(), Meeting::Block(name.clone(), blocked));
        let request = Request::People(PeopleAsk::Block { who, blocked });
        (meeting.into(), request)
    }

    /// A message to a person is on its way, arrived at the daemon, or failed.
    pub(crate) fn met(&mut self, meeting: &Meeting, is_sending: bool, ok: bool) {
        let Meeting::Write(to) = meeting else {
            return;
        };
        let who = (self.here(), to.clone());
        if ok {
            self.persons.drafts.remove(&who);
            self.persons.stale();
        } else if let Some(draft) = self.persons.drafts.get_mut(&who) {
            draft.sending = is_sending;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsent_text_to_a_person_is_there_again_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        let who: Who = ("abc".into(), "ann".parse().unwrap());
        let mut persons = Persons::default();
        let draft = persons.drafts.entry(who.clone()).or_default();
        draft.text = "half a sent".into();
        persons.keep(&path);
        assert_eq!(Persons::take(&path).drafts[&who].text, "half a sent");
        assert!(Persons::take(&path).drafts.is_empty());
    }
}
