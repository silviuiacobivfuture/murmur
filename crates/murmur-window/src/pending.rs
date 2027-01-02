//! Starts actions, and knows those that are not answered yet.

use murmur_proto::{Failure, Request};

use crate::{action::Action, app::App, model::Connection, secrets::has_secret};

/// An action that was sent and not answered yet.
pub struct Pending {
    pub action: Action,
    /// The ID of the room it is for, if that one is not shown.
    pub room: Option<String>,
    /// Kept to carry the action out after unlocking. `None` for requests that
    /// hold a PIN or password, and for those that were already repeated once.
    pub repeat: Option<Request>,
}

impl App {
    /// Whether anything can be done now. If not, it says why, so that no press is lost.
    pub(crate) fn may_now(&mut self) -> bool {
        let Some(why) = self.model.blocked() else {
            return true;
        };
        self.notices.refused(format!("Nothing was changed. {why}"));
        false
    }

    /// Puts away the line that is shown: a problem, or else the newest warning.
    pub(crate) fn dismiss(&mut self) {
        let is_offline = matches!(self.model.connection, Connection::Offline(_));
        if !is_offline && !self.notices.problems.is_empty() {
            self.notices.problems.remove(0);
        } else if !self.notices.warnings.is_empty() {
            self.notices.warnings.remove(0);
        }
    }

    /// Tells the daemon which answers were read.
    pub(crate) fn send_marks(&mut self) {
        for mark in self.inbox.take_marks() {
            if let Err(mark) = self.link.read(mark) {
                self.inbox.keep_marks(vec![mark]);
            }
        }
    }

    /// Starts an action. Its result is shown when it arrives.
    pub(crate) fn act(&mut self, action: Action, request: Request) -> bool {
        self.act_for(None, action, request)
    }

    /// The same in any room, which is given by its ID. That room's PIN
    /// counts.
    pub(crate) fn act_in(&mut self, room: &str, action: Action, request: Request) -> bool {
        let room = (!self.is_here(room)).then(|| room.to_owned());
        self.act_for(room, action, request)
    }

    pub(crate) fn act_for(
        &mut self,
        room: Option<String>,
        action: Action,
        request: Request,
    ) -> bool {
        let repeat = (!has_secret(&request)).then(|| request.clone());
        let pending = Pending {
            action,
            room,
            repeat,
        };
        self.start(pending, request)
    }

    /// Carries out an action again that was refused before unlocking.
    pub(crate) fn act_again(&mut self, room: Option<String>, action: Action, request: Request) {
        if let Action::Send(to) | Action::Reword(to) = &action {
            self.talk.sending(to);
        }
        if let Action::Meet(meeting) = &action {
            self.met(meeting, true, false);
        }
        let pending = Pending {
            action,
            room,
            repeat: None,
        };
        self.start(pending, request);
    }

    fn start(&mut self, pending: Pending, request: Request) -> bool {
        let Some(id) = self.link.ask_in(pending.room.clone(), request) else {
            let failure = Failure {
                code: "window.busy".into(),
                message: "too many requests are waiting".into(),
                why: "the murmur daemon is answering slowly".into(),
                fix: "wait a moment and try again; if it repeats, run `murmur doctor`".into(),
            };
            self.refused(pending.room.as_deref(), &pending.action, failure);
            return false;
        };
        self.pending.insert(id, pending);
        true
    }

    /// The same for one room, since entries of two can have the same ID.
    pub(crate) fn is_pending_in(&self, room: &str, matches: impl Fn(&Action) -> bool) -> bool {
        self.pending.values().any(|pending| {
            let is_there = match &pending.room {
                Some(other) => other == room,
                None => self.is_here(room),
            };
            is_there && matches(&pending.action)
        })
    }

    pub(crate) fn is_pending(&self, matches: impl Fn(&Action) -> bool) -> bool {
        self.pending
            .values()
            .any(|pending| matches(&pending.action))
    }
}
