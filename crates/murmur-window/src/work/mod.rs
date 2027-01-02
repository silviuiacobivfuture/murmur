//! What an agent did, and what it exchanged with others. It is read while the
//! Human looks at it, and forgotten when the window is locked or shows another
//! room. Nothing of it is ever stored here.

pub mod change;
pub mod panes;
pub mod talks;
pub mod track;
pub mod words;

mod answers;
mod chat;
mod reading;

use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

use eframe::egui::Context;
use murmur_core::Address;
use murmur_proto::{AgentStatus, MachineInfo};

use self::{
    reading::Asked,
    talks::Talks,
    track::{Id, Track},
};
use crate::{
    app::{App, View},
    names::Renames,
    views::work_list::List,
};

/// Lines that are added each time the start is reached.
pub const STEP: usize = 60;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
pub enum Tab {
    #[default]
    Work,
    Subagents,
    With,
    About,
}

pub struct Work {
    /// Whose work it is. Follows the agent to a new name.
    pub who: Option<Address>,
    pub tab: Tab,
    tracks: HashMap<Id, Track>,
    pub talks: Talks,
    /// What is open, by its place.
    pub opened: HashSet<String>,
    /// How many of the latest lines can be scrolled to.
    pub shown: usize,
    /// Entries that came while the Human was reading further up.
    pub fresh: usize,
    pub list: List,
    /// The subagent that is open, by its ID.
    pub subagent: Id,
    /// It was opened from elsewhere, and going back leads there.
    pub is_direct: bool,
    /// What the Human writes to subagents, by their IDs.
    pub told: HashMap<String, String>,
    /// Changes with everything above, so that the list knows when to rebuild.
    pub version: u64,
    asked: HashMap<u64, Asked>,
    /// The request that waits for news, and when the next one may follow.
    poll: Option<u64>,
    next: Option<Instant>,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            who: None,
            tab: Tab::default(),
            tracks: HashMap::from([(None, Track::default())]),
            talks: Talks::default(),
            opened: HashSet::new(),
            shown: STEP,
            fresh: 0,
            list: List::default(),
            subagent: None,
            is_direct: false,
            told: HashMap::new(),
            version: 0,
            asked: HashMap::new(),
            poll: None,
            next: None,
        }
    }
}

impl Work {
    pub fn track(&self, id: &Id) -> Option<&Track> {
        self.tracks.get(id)
    }

    fn track_mut(&mut self, id: &Id) -> &mut Track {
        self.version += 1;
        let new = || Track::new(id.clone());
        self.tracks.entry(id.clone()).or_insert_with(new)
    }

    fn entries(&self) -> usize {
        self.tracks.values().map(|track| track.pieces.len()).sum()
    }

    /// Whether nothing of a transcript is here or on its way.
    fn is_empty(&self) -> bool {
        let is_new = |track: &Track| !track.is_loaded && track.stuck.is_none();
        self.asked.values().all(Asked::is_talks)
            && self.tracks.values().all(|t| t.id.is_none() && is_new(t))
    }

    /// Everything but which agent it was.
    fn forget(&mut self) {
        *self = Self {
            who: self.who.take(),
            tab: self.tab,
            subagent: self.subagent.take(),
            is_direct: self.is_direct,
            told: std::mem::take(&mut self.told),
            version: self.version + 1,
            ..Self::default()
        };
    }

    pub fn toggle(&mut self, place: String) {
        if !self.opened.remove(&place) {
            self.opened.insert(place);
        }
        self.list.hold();
        self.version += 1;
    }

    /// Goes to the end of another list.
    pub fn choose(&mut self, tab: Tab, filter: talks::Filter) {
        self.tab = tab;
        self.subagent = None;
        self.is_direct = false;
        self.talks.filter = filter;
        self.shown = STEP;
        self.fresh = 0;
        self.list = List::default();
        self.version += 1;
    }
}

impl App {
    /// Shows what an agent did. Of an agent of another Human, only what it
    /// exchanged with others can be seen.
    pub fn open_work(&mut self, who: Address) {
        self.turn_work(who);
        self.go(View::Work);
        self.overlay = None;
    }

    /// The view of the work is about this agent from now on.
    pub(crate) fn turn_work(&mut self, who: Address) {
        if self.work.who.as_ref() != Some(&who) {
            let is_foreign = self.machine_of(&who).is_some_and(|m| m.is_foreign);
            self.leave_work();
            self.work = Work {
                who: Some(who),
                tab: if is_foreign { Tab::With } else { Tab::Work },
                version: self.work.version + 1,
                told: std::mem::take(&mut self.work.told),
                ..Work::default()
            };
        }
    }

    /// Shows what an agent does and who reaches it, beside its work.
    pub(crate) fn open_about(&mut self, who: Address) {
        self.open_work(who);
        let filter = self.work.talks.filter;
        self.work.choose(Tab::About, filter);
    }

    /// Shows one of its subagents. `None` goes back to all of them.
    pub(crate) fn open_subagent(&mut self, id: Id) {
        let filter = self.work.talks.filter;
        self.work.choose(Tab::Subagents, filter);
        self.work.subagent = id;
    }

    /// Opens one from the list of chats.
    pub(crate) fn open_subagent_of(&mut self, who: Address, id: String) {
        self.open_work(who);
        self.open_subagent(Some(id));
        self.work.is_direct = true;
    }

    /// Forgets the agent as well, because another room is shown.
    pub(crate) fn end_work(&mut self) {
        self.trail.retain(|view| *view != View::Work);
        if self.view == View::Work {
            self.go_back();
        }
        self.work = Work::default();
        self.herdr_reconnected();
    }

    /// Whether anything of a transcript is kept, and how many entries, for tests.
    #[doc(hidden)]
    pub fn work_entries(&self) -> usize {
        self.work.entries() + self.talk.work.entries() + self.herdr.feeds.entries()
    }

    pub(crate) fn machine_of(&self, who: &Address) -> Option<&MachineInfo> {
        self.model.agent(who).map(|(machine, _)| machine)
    }

    /// Whether the agent is at work at this moment.
    pub(crate) fn is_working(&self, who: &Address) -> bool {
        let found = self.model.agent(who);
        found.is_some_and(|(machine, agent)| machine.online && agent.status == AgentStatus::Working)
    }

    pub(crate) fn work_renamed(&mut self, renames: &Renames) {
        self.work.who = self.work.who.as_ref().map(|who| renames.address(who));
        self.work.talks.sort(&self.model.names);
        self.work.version += 1;
        let chat = &mut self.talk.work;
        chat.who = chat.who.as_ref().map(|who| renames.address(who));
        chat.version += 1;
        self.herdr.feeds.renamed(renames);
    }

    /// Runs after every update, also while the window is hidden.
    pub(crate) fn guard_work(&mut self) {
        let is_out = |app: &Self| {
            let status = app.model.status.as_ref();
            status.is_some_and(|status| status.room.is_none())
        };
        if self.model.is_locked() || is_out(self) {
            self.herdr.feeds = panes::Feeds::default();
            if !self.work.is_empty() {
                self.leave_work();
                self.work.forget();
            }
            if !self.talk.work.is_empty() {
                self.with_chat(|app| {
                    app.stop_asking();
                    app.work.forget();
                });
            }
        }
    }

    /// Runs in every frame before it is drawn: starts and ends the reading.
    pub(crate) fn tend_work(&mut self, ctx: &Context) {
        if self.herdr.is_open {
            return self.tend_panes(ctx);
        }
        if self.view == View::Work && self.work.who.is_none() {
            // The window was closed here. What was read then is not kept.
            self.view = View::default();
        }
        self.guard_work();
        let is_hidden = ctx.input(|input| input.viewport().visible() == Some(false));
        let is_shown = !is_hidden && self.model.status.is_some();
        if self.tend_chat(ctx, is_shown) {
            return;
        }
        let is_seen = self.view == View::Work && is_shown;
        let who = self.work.who.clone().filter(|_| is_seen);
        let Some(who) = who else {
            return self.leave_work();
        };
        if self.may_read(&who) {
            self.link.control.work.show(true);
            self.follow_work(ctx, &who);
        } else {
            self.leave_work();
        }
        self.follow_talks(ctx);
    }

    fn may_read(&self, who: &Address) -> bool {
        self.machine_of(who).is_some_and(|m| !m.is_foreign)
            && !self.model.is_locked()
            && self.model.is_online()
    }

    /// Ends what runs. What was read stays until it is forgotten.
    fn leave_work(&mut self) {
        self.link.control.work.show(false);
        self.stop_asking();
    }

    /// Ends only what was asked for this work. Others may still be read. Returns whether
    /// it asked for news.
    fn stop_asking(&mut self) -> bool {
        let work = &mut self.work;
        let had_poll = work.poll.take().is_some();
        let before = work.asked.len();
        work.asked.retain(|_, asked| asked.is_talks());
        if work.asked.len() == before {
            return had_poll;
        }
        for track in work.tracks.values_mut() {
            track.is_busy = false;
            for piece in &mut track.pieces {
                piece.is_busy = false;
            }
        }
        work.version += 1;
        had_poll
    }
}
