//! What waits for the Human, in all rooms of this machine. It does not depend
//! on the room that is shown, so it stays when another one is.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::{Address, MachineId, Recipient};
use murmur_proto::{Ask, EntryId, Event, Failure, InboxItem, Item, Leading, Status, Waiting};

use crate::{
    app::{App, View},
    names::Names,
    people,
    views::updates,
};

/// The next card comes under the pointer that answered the last one. So for this
/// long after that, a second click does nothing.
const REST: Duration = Duration::from_millis(450);

/// The ID of a room, and what waits there. Only a lead that is away
/// has no entry.
pub type Key = (String, Option<EntryId>);

/// Answers that the Human has read in one room.
#[derive(Default)]
pub struct Mark {
    pub room: String,
    pub answers: Vec<EntryId>,
    /// The Human pressed a button for it, so a failure is worth telling.
    pub asked: bool,
}

#[derive(Default)]
pub struct Inbox {
    /// `None` until it was loaded.
    items: Option<Vec<InboxItem>>,
    /// There are more than were sent.
    pub more: bool,
    pub failure: Option<Failure>,
    /// What stands still until the Human answers, in the order to show it.
    open: Arc<[InboxItem]>,
    /// Requests to move a role to another machine.
    takeovers: Arc<[InboxItem]>,
    /// See `updates::is_quiet`.
    quiet: Arc<[InboxItem]>,
    /// Answers of agents that the Human has not read.
    new: Arc<[InboxItem]>,
    /// What was answered in rooms that are not shown, until it is gone there.
    given: HashMap<Key, bool>,
    /// Answers that were read here, before the daemon has noted it.
    read: HashSet<Key>,
    /// Those that were noted because they were on screen, once.
    tried: HashSet<Key>,
    /// To be sent at the end of the frame, so that going to another room
    /// does not lose them.
    marks: Vec<Mark>,
    /// When something last left the list.
    moved: Option<Instant>,
    /// What the Human adds to a decision, or answers to a question.
    pub notes: HashMap<Key, String>,
    /// Only the names of the shown room are known, so this has none.
    nameless: Names,
}

pub fn id_of(what: &Waiting) -> Option<EntryId> {
    match what {
        Waiting::Approval { item }
        | Waiting::Question { item }
        | Waiting::Dialog { item }
        | Waiting::Answer { item } => Some(item.id),
        Waiting::Role { request } => Some(request.id),
        Waiting::Change { change } => Some(change.id),
        Waiting::Context { proposal } => Some(proposal.id),
        // Not an entry, but it tells the tasks of a room apart.
        Waiting::Task { task, .. } => Some(made_up(&task.key)),
        Waiting::Versions { .. } => Some(made_up("versions")),
        Waiting::Update { .. } => Some(made_up("update")),
        Waiting::Leaderless { .. } => None,
    }
}

/// An ID for what has none. No entry has this number.
fn made_up(name: &str) -> EntryId {
    let mut author = [0; 32];
    for (index, byte) in name.bytes().enumerate() {
        author[index % 32] ^= byte;
    }
    EntryId {
        author: MachineId(author),
        sequence: u64::MAX,
    }
}

pub fn key_of(entry: &InboxItem) -> Key {
    (entry.room.clone(), id_of(&entry.what))
}

/// What the Human is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// To let a message through.
    Approval,
    Question,
    /// To let a tool run.
    Permission,
    /// To choose between the answers of a dialog.
    Choice,
    Other,
}

pub fn kind(entry: &InboxItem) -> Kind {
    match &entry.what {
        Waiting::Approval { .. } => Kind::Approval,
        Waiting::Question { .. } => Kind::Question,
        Waiting::Dialog { item } => match &item.event {
            Event::Dialog(dialog) if matches!(dialog.ask, Ask::Permission(_)) => Kind::Permission,
            _ => Kind::Choice,
        },
        _ => Kind::Other,
    }
}

fn is_permission(entry: &InboxItem) -> bool {
    kind(entry) == Kind::Permission
}

/// Takeovers are not among them, since they have a place of their own.
fn is_blocking(entry: &InboxItem) -> bool {
    !updates::is_quiet(&entry.what)
        && !matches!(entry.what, Waiting::Answer { .. } | Waiting::Role { .. })
}

/// What the status of the shown room says, for as long as there is no list.
fn own(status: &Status) -> Vec<InboxItem> {
    let shown = people::shown(status);
    let room = shown.map_or_else(String::new, |shown| shown.id.clone());
    let Some(room_name) = status.room.clone() else {
        return Vec::new();
    };
    let copy = |items: &[Item], what: fn(Item) -> Waiting| -> Vec<_> {
        items.iter().cloned().map(what).collect()
    };
    let mut all = copy(&status.approvals, |item| Waiting::Approval { item });
    all.extend(copy(&status.questions, |item| Waiting::Question { item }));
    all.extend(copy(&status.dialogs, |item| Waiting::Dialog { item }));
    let changes = status.changes.iter().cloned();
    all.extend(changes.map(|change| Waiting::Change { change }));
    if let Leading::Away { agent, since, .. } = &status.roles.leading {
        let (agent, since) = (agent.clone(), *since);
        all.push(Waiting::Leaderless { agent, since });
    }
    let entry = |what| InboxItem {
        room: room.clone(),
        room_name: room_name.clone(),
        what,
    };
    all.into_iter().map(entry).collect()
}

/// Whether the status of the shown room, which can be newer than the list,
/// does not have it any more.
fn is_past(status: &Status, what: &Waiting) -> bool {
    match what {
        Waiting::Leaderless { .. } => !matches!(status.roles.leading, Leading::Away { .. }),
        Waiting::Dialog { item } => !status.dialogs.iter().any(|open| open.id == item.id),
        Waiting::Change { change } => !status.changes.iter().any(|open| open.id == change.id),
        Waiting::Task { task, .. } => !status.tasks.iter().any(|open| open.key == task.key),
        Waiting::Versions { .. } => status.versions.is_none(),
        Waiting::Update { .. } => status.update.is_none(),
        _ => false,
    }
}

impl Inbox {
    pub fn fill(&mut self, items: Vec<InboxItem>, more: bool) {
        let keys: HashSet<_> = items.iter().map(key_of).collect();
        self.given.retain(|key, _| keys.contains(key));
        self.read.retain(|key| keys.contains(key));
        self.tried.retain(|key| keys.contains(key));
        if !more {
            self.notes.retain(|key, _| keys.contains(key));
        }
        (self.items, self.more, self.failure) = (Some(items), more, None);
    }

    pub fn open(&self) -> Arc<[InboxItem]> {
        self.open.clone()
    }

    pub fn takeovers(&self) -> Arc<[InboxItem]> {
        self.takeovers.clone()
    }

    pub fn quiet(&self) -> Arc<[InboxItem]> {
        self.quiet.clone()
    }

    pub fn new_answers(&self) -> Arc<[InboxItem]> {
        self.new.clone()
    }

    pub fn is_loaded(&self) -> bool {
        self.items.is_some() || self.failure.is_some()
    }

    /// Whether a click may be meant for a card that has just left.
    pub fn is_settling(&self) -> bool {
        self.moved.is_some_and(|moved| moved.elapsed() < REST)
    }

    pub fn note_given(&mut self, key: Key, allow: bool) {
        self.given.insert(key, allow);
    }

    pub fn given(&self, key: &Key) -> Option<bool> {
        self.given.get(key).copied()
    }

    /// How many wait, with a sign if there may be more.
    pub fn at_least(&self, count: usize) -> String {
        format!("{count}{}", if self.more { "+" } else { "" })
    }

    /// What is on the list, if that is all there is.
    pub fn keys(&self) -> Option<HashSet<Key>> {
        let items = self.items.as_ref().filter(|_| !self.more)?;
        Some(items.iter().map(key_of).collect())
    }

    /// The answers were not noted, so they still count as new.
    pub fn not_read(&mut self, mark: &Mark) {
        for id in &mark.answers {
            self.read.remove(&(mark.room.clone(), Some(*id)));
        }
    }

    pub fn take_marks(&mut self) -> Vec<Mark> {
        std::mem::take(&mut self.marks)
    }

    pub fn keep_marks(&mut self, marks: Vec<Mark>) {
        self.marks.extend(marks);
    }

    /// The connection was replaced, so what was on its way may be lost.
    pub fn reconnected(&mut self) {
        let waiting = self.marks.iter().flat_map(|mark| {
            let room = &mark.room;
            let key = move |id: &EntryId| (room.clone(), Some(*id));
            mark.answers.iter().map(key)
        });
        self.read = waiting.collect();
    }
}

impl App {
    /// Whether this is the room that is shown. The daemon names none if there
    /// is only one.
    pub(crate) fn is_here(&self, room: &str) -> bool {
        self.rooms().is_empty() || self.room.as_deref() == Some(room)
    }

    /// The ID of the shown room, if it has a name to be told from others by.
    pub(crate) fn here(&self) -> String {
        self.room.clone().unwrap_or_default()
    }

    pub(crate) fn names_in(&self, room: &str) -> &Names {
        match self.is_here(room) {
            true => &self.model.names,
            false => &self.inbox.nameless,
        }
    }

    /// The title of an agent. Those of other rooms are known by name only.
    pub(crate) fn title_in(&self, room: &str, address: &Address) -> String {
        match self.is_here(room) {
            true => self.model.title(address),
            false => address.agent.to_string(),
        }
    }

    /// Sorts what waits again, after the list or the status has changed.
    pub(crate) fn sort_inbox(&mut self, ctx: &Context) {
        let status = self.model.status.clone();
        let own = || status.as_deref().map(own).unwrap_or_default();
        let items = self.inbox.items.clone().unwrap_or_else(own);
        let is_there = |entry: &InboxItem| {
            let shown = status.as_ref().filter(|_| self.is_here(&entry.room));
            // An answered change stays in the list until that is loaded again.
            let is_answered = matches!(entry.what, Waiting::Change { .. })
                && self.inbox.given(&key_of(entry)).is_some();
            !is_answered && !shown.is_some_and(|status| is_past(status, &entry.what))
        };
        let is_open = |entry: &InboxItem| is_blocking(entry) && is_there(entry);
        // After different versions, permissions go first, because they are
        // denied if nobody answers for 10 minutes. All others are in the order
        // in which they came.
        let (first, rest): (Vec<_>, Vec<_>) = items
            .iter()
            .filter(|entry| is_open(entry))
            .cloned()
            .partition(|entry| updates::is_first(&entry.what) || is_permission(entry));
        let (versions, first): (Vec<_>, Vec<_>) = first
            .into_iter()
            .partition(|entry| updates::is_first(&entry.what));
        let open = versions.into_iter().chain(first).chain(rest);
        let open: Arc<[_]> = open.collect();
        let is_new = |entry: &&InboxItem| {
            matches!(entry.what, Waiting::Answer { .. })
                && !self.inbox.read.contains(&key_of(entry))
        };
        let new: Arc<[_]> = items.iter().filter(is_new).cloned().collect();
        let keys: HashSet<_> = open.iter().map(key_of).collect();
        let quiet = items
            .iter()
            .filter(|entry| updates::is_quiet(&entry.what) && is_there(entry));
        let quiet: Arc<[_]> = quiet.cloned().collect();
        let before = std::mem::replace(&mut self.inbox.open, open);
        if before.iter().any(|entry| !keys.contains(&key_of(entry))) {
            self.inbox.moved = Some(Instant::now());
            ctx.request_repaint_after(REST);
        }
        self.inbox.new = new;
        self.inbox.quiet = quiet;
        let is_takeover = |entry: &&InboxItem| matches!(entry.what, Waiting::Role { .. });
        self.inbox.takeovers = items.iter().filter(is_takeover).cloned().collect();
    }

    pub(crate) fn mark_read(&mut self, ctx: &Context, entries: &[InboxItem], asked: bool) {
        let mut marks: Vec<Mark> = Vec::new();
        for entry in entries {
            let key = key_of(entry);
            let Some(id) = key.1 else { continue };
            self.inbox.read.insert(key.clone());
            self.inbox.tried.insert(key);
            match marks.iter_mut().find(|mark| mark.room == entry.room) {
                Some(mark) => mark.answers.push(id),
                None => marks.push(Mark {
                    room: entry.room.clone(),
                    answers: vec![id],
                    asked,
                }),
            }
        }
        self.inbox.marks.extend(marks);
        self.sort_inbox(ctx);
        ctx.request_repaint();
    }

    /// An answer is read once its conversation, or its agent's work, is on
    /// screen.
    pub(crate) fn note_read(&mut self, ctx: &Context) {
        let is_there = self.model.is_online() && self.model.status.is_some();
        let shown: Vec<_> = match self.herdr.is_open {
            true => {
                let panes = self.herdr.feeds.on_screen.iter().cloned();
                panes.map(Recipient::Agent).collect()
            }
            false => self.opened_with().into_iter().collect(),
        };
        if !is_there || shown.is_empty() {
            return;
        }
        if self.view == View::Messages && !self.model.history.loaded {
            return;
        }
        let new = self.inbox.new_answers();
        let is_shown = |entry: &&InboxItem| {
            self.is_here(&entry.room)
                && !self.inbox.tried.contains(&key_of(entry))
                && answerer(self, entry).is_some_and(|(agent, group)| {
                    shown.contains(&agent) || group.is_some_and(|group| shown.contains(&group))
                })
        };
        let seen: Vec<_> = new.iter().filter(is_shown).cloned().collect();
        if !seen.is_empty() {
            self.mark_read(ctx, &seen, false);
        }
    }
}

/// Who answered the Human, and the group if the message went to one.
pub fn answerer(app: &App, entry: &InboxItem) -> Option<(Recipient, Option<Recipient>)> {
    let Waiting::Answer { item } = &entry.what else {
        return None;
    };
    let Event::Answer(answer) = &item.event else {
        return None;
    };
    let agent = app.names_in(&entry.room).asker(item, &answer.from);
    let group = answer.group.clone().map(Recipient::Group);
    Some((Recipient::Agent(agent), group))
}
