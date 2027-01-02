//! Goes from one room to another. The window shows one at a time, with a
//! connection of its own. What the Human has written stays with its room.

use eframe::egui::{Context, ViewportCommand};
use murmur_proto::{Failure, RoomInfo};

use crate::{
    action::Action,
    app::{App, View},
    drafts,
    dropping::Drag,
    link::Link,
    loaded::Loaded,
    model::Model,
    overlays::Overlay,
    people,
    texts::Telling,
    views::{
        clipboard::Clips,
        talk::{Draft, Talk},
    },
    work::Work,
};

const CLAUDE: &str = "Claude still writes a text for you. Wait for it, or stop it there.";
const BUSY: &str = "Wait until what you asked for is done";

impl App {
    /// Every room of this machine, with the one that is shown.
    pub(crate) fn rooms(&self) -> &[RoomInfo] {
        let status = self.model.status.as_ref();
        status.map_or(&[], |status| &status.rooms)
    }

    pub(crate) fn room_called(&self, id: &str) -> String {
        let room = self.rooms().iter().find(|room| room.id == id);
        // The status lists the rooms only if there are several.
        let only = self
            .model
            .status
            .as_ref()
            .filter(|_| self.rooms().is_empty());
        let only = only.and_then(|status| status.room.as_ref());
        let name = room.map(|room| &room.name).or(only);
        name.map_or_else(|| "another room".into(), ToString::to_string)
    }

    /// What waits for the Human in the rooms that are not shown.
    pub(crate) fn waiting_elsewhere(&self) -> usize {
        let others = self.rooms().iter().filter(|room| !room.is_shown);
        others.map(|room| room.waiting).sum()
    }

    /// Why the window has to stay with its room now. An answer would
    /// otherwise arrive in the wrong one.
    pub(crate) fn must_stay(&self) -> Option<&'static str> {
        let is_help = |action: &Action| matches!(action, Action::Telling(telling) if matches!(**telling, Telling::Help(..)));
        match self.pending.is_empty() {
            true => None,
            // It takes minutes, so the Human should know what to stop.
            false if self.is_pending(is_help) => Some(CLAUDE),
            false => Some(BUSY),
        }
    }

    /// Messages that are not sent yet, in any room.
    pub(crate) fn unsent(&self) -> usize {
        let elsewhere = self.elsewhere.values().map(Talk::unsent);
        let others = usize::from(self.router.is_unsent()) + self.persons.unsent();
        self.talk.unsent() + elsewhere.sum::<usize>() + others + self.shares.unsent()
    }

    /// Keeps unsent messages for the next time the window opens.
    pub fn keep_drafts(&self) {
        if let Some(preferences) = &self.options.preferences {
            let shown = self.room.as_ref().map(|id| (id, &self.talk));
            drafts::keep(preferences, self.elsewhere.iter().chain(shown));
            self.router.keep(preferences);
            self.texts.keep(preferences);
            self.persons.keep(preferences);
        }
    }

    /// Closes the window, unless that would lose a message.
    pub(crate) fn close(&mut self, ctx: &Context) {
        match self.unsent() {
            // A floating window comes and goes with one key. It keeps them.
            _ if self.chrome.is_floating() => ctx.send_viewport_cmd(ViewportCommand::Close),
            0 => ctx.send_viewport_cmd(ViewportCommand::Close),
            count => self.overlay = Some(Overlay::discard(count)),
        }
    }

    /// The Human does not want them any more.
    pub(crate) fn forget_drafts(&mut self) {
        self.talk.drafts.clear();
        self.router.draft = Draft::default();
        self.shares.forget_texts();
        self.persons.drafts.clear();
        for talk in self.elsewhere.values_mut() {
            talk.drafts.clear();
        }
    }

    pub(crate) fn switch(&mut self, ctx: &Context, to: &str) {
        if self.must_stay().is_none() && self.room.as_deref() != Some(to) {
            self.show_room(ctx, Some(to.to_owned()));
        }
    }

    /// Shows a room that was just joined, and what became of joining it.
    pub(crate) fn show_entered(&mut self, ctx: &Context) {
        if self.must_stay().is_none()
            && let Some(id) = self.entered.take()
        {
            let done = self.notices.done.take();
            self.switch(ctx, &id);
            self.notices.done = done;
            // What the room still needs is in the Inbox.
            self.go(View::Home);
            if std::mem::take(&mut self.managing.is_new) {
                self.choose_members();
            }
        }
    }

    /// Learns which room the daemon shows if none was chosen.
    pub(crate) fn note_room(&mut self) {
        let status = self.model.status.as_deref();
        let Some(shown) = status.and_then(people::shown) else {
            return;
        };
        if self.room.as_ref() == Some(&shown.id) {
            return;
        }
        self.room = Some(shown.id.clone());
        if let Some(talk) = self.elsewhere.remove(&shown.id) {
            self.talk = talk;
        }
    }

    /// The daemon does not know the shown room any more, so this goes to the
    /// usual one.
    pub(crate) fn room_gone(&mut self, ctx: &Context, failure: &Failure) {
        // The answer to leaving it can come later than this.
        if self.note_left() {
            return self.leave_room(ctx);
        }
        for (_, pending) in std::mem::take(&mut self.pending) {
            self.refused(pending.room.as_deref(), &pending.action, failure.clone());
        }
        // It ended while the window was closed, so nothing on screen changes.
        if self.model.status.is_none() {
            return self.show_room(ctx, None);
        }
        let name = self.model.status.as_ref().and_then(|s| s.room.clone());
        let name = name.map_or_else(|| "The room".into(), |name| name.to_string());
        self.show_room(ctx, None);
        self.notices.problem(
            format!("{name} is not on this machine any more"),
            Failure {
                code: failure.code.clone(),
                message: "the window shows another room now".into(),
                why: "this machine left that room or was removed from it".into(),
                fix: "to come back, join it again or ask its owner for an invitation".into(),
            },
        );
    }

    pub(crate) fn show_room(&mut self, ctx: &Context, to: Option<String>) {
        let link = Link::start(&self.options, to.clone(), ctx.clone());
        match link {
            Ok(link) => self.link = link,
            Err(error) => {
                let title = "The other room was not opened".into();
                return self.notices.problem(title, Failure::from(&error));
            }
        }
        // What an agent did is not kept for a room that is not shown.
        self.talk.work = Work::default();
        let next = to.as_ref().and_then(|id| self.elsewhere.remove(id));
        let talk = std::mem::replace(&mut self.talk, next.unwrap_or_default());
        if let Some(left) = std::mem::replace(&mut self.room, to) {
            self.elsewhere.insert(left, talk);
        }
        self.talk.focus = self.view == View::Messages;
        self.model = Model::new();
        self.loaded = Loaded::default();
        self.clips = Clips::default();
        self.end_work();
        self.drag = Drag::default();
        self.overlay = None;
        self.opening = None;
        self.managing.close();
        self.texts.proposals.clear();
        self.inbox.reconnected();
        self.shares.reconnected();
        self.notices.done = None;
        ctx.request_repaint();
    }
}
