//! The way from one place to another, and back.

use eframe::egui::Context;
use murmur_core::{Address, Recipient};

use crate::{
    app::{App, View},
    place::{MAX_RECENT, Spot},
    prefs::Layout,
    views::conversations::SPLIT,
};

/// Steps back that are kept.
const MAX_TRAIL: usize = 20;

impl App {
    pub(crate) fn go(&mut self, view: View) {
        // In the layout herdr one of its panes has the view.
        self.take_view(view);
        if self.view != view {
            self.trail.push(self.view);
            let surplus = self.trail.len().saturating_sub(MAX_TRAIL);
            self.trail.drain(..surplus);
        }
        self.managing.close();
        self.view = view;
    }

    /// Follows the navigation. Where only one conversation fits, this leads to
    /// the list of them; the Inbox has the last ones.
    pub(crate) fn go_to_tab(&mut self, view: View) {
        if view == View::Messages && !self.is_split() {
            self.talk.selected = None;
        }
        self.go(view);
    }

    /// Opens the messages with an agent or a group.
    pub(crate) fn open(&mut self, with: Recipient) {
        self.talk.direct = self.view != View::Messages;
        self.go(View::Messages);
        self.overlay = None;
        self.talk.past = self.model.is_removed(&with).then(|| with.clone());
        self.talk.open(with);
    }

    /// Opens what an agent does, or the messages with it if it has left.
    pub(crate) fn open_agent(&mut self, agent: Address) {
        if self.model.status.is_none() {
            self.go(View::Agents);
            self.opening = Some(agent);
            return;
        }
        if self.herdr.is_open && self.prefs.layout == Layout::Herdr {
            self.overlay = None;
            return self.show_in_herdr(&self.space_id(), &agent);
        }
        if self.model.agent(&agent).is_none() {
            return self.open(Recipient::Agent(agent));
        }
        self.open_work(agent);
    }

    /// Opens the agent that had to wait until the agents were known.
    pub(crate) fn open_waited(&mut self) {
        if self.model.status.is_some()
            && let Some(agent) = self.opening.take()
        {
            // Going back skips the view that was shown meanwhile.
            self.view = self.trail.pop().unwrap_or(View::Agents);
            self.open_agent(agent);
        }
    }

    /// Why a place in this room cannot be opened now.
    pub(crate) fn cannot_go(&self, room: &str) -> Option<&'static str> {
        self.must_stay().filter(|_| !self.is_here(room))
    }

    /// Opens a place in any room.
    pub(crate) fn go_to(&mut self, ctx: &Context, spot: Spot) {
        if self.cannot_go(&spot.room).is_some() {
            return;
        }
        if !self.is_here(&spot.room) {
            self.switch(ctx, &spot.room);
        }
        match (spot.view, spot.who) {
            (View::Work, Some(Recipient::Agent(agent))) => self.open_agent(agent),
            (_, Some(who)) => self.open(who),
            (view, None) => self.go(view),
        }
    }

    /// Whether the list of conversations and the messages fit side by side.
    pub(crate) fn is_split(&self) -> bool {
        self.width >= SPLIT
    }

    /// Whether one conversation or agent fills the view, so that it needs a way
    /// back.
    pub(crate) fn is_alone(&self) -> bool {
        match self.view {
            View::Work
            | View::Task
            | View::Machine
            | View::Plane
            | View::Guide
            | View::Text
            | View::Shared
            | View::Router
            | View::Search => true,
            View::Person => !self.is_split(),
            View::Messages => !self.is_split() && self.talk.selected.is_some(),
            _ => false,
        }
    }

    pub(crate) fn go_back(&mut self) {
        if self.view == View::Messages && self.is_alone() {
            self.talk.selected = None;
            // It goes back to the list only if it was chosen there.
            if self.talk.direct
                && let Some(before) = self.trail.pop()
            {
                self.view = before;
            }
        } else if let Some(is_direct) = self.managing.close() {
            // It goes back to the list only if it was chosen there.
            if is_direct && let Some(before) = self.trail.pop() {
                self.view = before;
            }
        } else if self.view == View::Work && self.work.subagent.is_some() && !self.work.is_direct {
            self.open_subagent(None);
        } else {
            if self.view == View::Work && std::mem::take(&mut self.work.is_direct) {
                self.work.subagent = None;
            }
            self.view = self.trail.pop().unwrap_or(self.view.tab());
        }
    }

    /// The agent or group that fills the view.
    pub(crate) fn opened_with(&self) -> Option<Recipient> {
        match self.view {
            View::Work => self.work.who.clone().map(Recipient::Agent),
            View::Messages => self.talk.selected.clone(),
            _ => None,
        }
    }

    /// Keeps the last places for "Continue".
    pub(crate) fn note_recent(&mut self) {
        let Some(who) = self.opened_with().filter(|_| self.model.status.is_some()) else {
            return;
        };
        let spot = Spot {
            room: self.here(),
            view: self.view,
            who: Some(who),
        };
        if self.recent.first() == Some(&spot) {
            return;
        }
        self.recent
            .retain(|other| (&other.room, &other.who) != (&spot.room, &spot.who));
        self.recent.insert(0, spot);
        self.recent.truncate(MAX_RECENT);
    }
}
