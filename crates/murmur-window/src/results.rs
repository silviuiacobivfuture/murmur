//! Starts actions and shows what came of them.

use murmur_proto::{Failure, Reply, Request};

use crate::{
    action::Action,
    app::App,
    control,
    outbox::Change,
    overlays::{Overlay, invite::Invite, pin},
    people,
    views::cards,
};

/// An action that was sent and not answered yet.
pub struct Pending {
    pub action: Action,
    /// The ID of the session it is for, if that one is not shown.
    pub session: Option<String>,
    /// Kept to carry the action out after unlocking. `None` for requests that
    /// hold a PIN or password, and for those that were already repeated once.
    repeat: Option<Request>,
}

impl App {
    /// Starts an action. Its result is shown when it arrives.
    pub(crate) fn act(&mut self, action: Action, request: Request) -> bool {
        self.act_for(None, action, request)
    }

    /// The same in any session, which is given by its ID. That session's PIN
    /// counts.
    pub(crate) fn act_in(&mut self, session: &str, action: Action, request: Request) -> bool {
        let session = (!self.is_here(session)).then(|| session.to_owned());
        self.act_for(session, action, request)
    }

    pub(crate) fn act_for(
        &mut self,
        session: Option<String>,
        action: Action,
        request: Request,
    ) -> bool {
        let secret = matches!(
            request,
            Request::Unlock { .. }
                | Request::SetPin { .. }
                | Request::ChangeNets { .. }
                | Request::Invite { .. }
                | Request::AcceptInvitation { .. }
        );
        let repeat = (!secret).then(|| request.clone());
        let pending = Pending {
            action,
            session,
            repeat,
        };
        self.start(pending, request)
    }

    /// Carries out an action again that was refused before unlocking.
    pub(crate) fn act_again(&mut self, session: Option<String>, action: Action, request: Request) {
        if let Action::Send(to) = &action {
            self.talk.sending(to);
        }
        let pending = Pending {
            action,
            session,
            repeat: None,
        };
        self.start(pending, request);
    }

    fn start(&mut self, pending: Pending, request: Request) -> bool {
        let Some(id) = self.link.ask_in(pending.session.clone(), request) else {
            let failure = Failure {
                code: "window.busy".into(),
                message: "too many requests are waiting".into(),
                why: "the murmur daemon is answering slowly".into(),
                fix: "wait a moment and try again; if it repeats, run `murmur doctor`".into(),
            };
            self.refused(pending.session.as_deref(), &pending.action, failure);
            return false;
        };
        self.pending.insert(id, pending);
        true
    }

    /// The same for one session, since entries of two can have the same ID.
    pub(crate) fn is_pending_in(&self, session: &str, matches: impl Fn(&Action) -> bool) -> bool {
        self.pending.values().any(|pending| {
            let is_there = match &pending.session {
                Some(other) => other == session,
                None => self.is_here(session),
            };
            is_there && matches(&pending.action)
        })
    }

    pub(crate) fn is_pending(&self, matches: impl Fn(&Action) -> bool) -> bool {
        self.pending
            .values()
            .any(|pending| matches(&pending.action))
    }

    pub(crate) fn answered(&mut self, id: u64, result: Result<Reply, Failure>) {
        let Some(pending) = self.pending.remove(&id) else {
            return;
        };
        let Pending {
            action,
            session,
            repeat,
        } = pending;
        match result {
            Err(failure) if failure.code == control::LOCKED && repeat.is_some() => {
                if session.is_none() {
                    self.model.unlocked = false;
                }
                if let Some(request) = repeat {
                    pin::hold(&mut self.overlay, session, action, request);
                }
            }
            Err(failure) => self.refused(session.as_deref(), &action, failure),
            Ok(reply) => self.succeeded(session, action, reply),
        }
    }

    /// Shows why an action did not happen, where the Human is looking.
    pub(crate) fn refused(&mut self, session: Option<&str>, action: &Action, failure: Failure) {
        match action {
            Action::Send(to) => self.talk.sent(to, false),
            Action::Pair => {
                if let Some(Overlay::Pair(pair)) = &mut self.overlay {
                    pair.answered(Err(failure));
                }
                return;
            }
            Action::Unlock | Action::SetPin(_) => {
                if let Some(pin) = pin::of(&mut self.overlay, session) {
                    pin.refused(failure);
                    return;
                }
            }
            Action::Net(_) => {
                self.loaded.want_nets();
                if let Some(Overlay::Net(edit)) = &mut self.overlay {
                    edit.refused(failure);
                    return;
                }
            }
            Action::Invite(whom) => {
                if let Some(Overlay::Invite(invite)) = &mut self.overlay {
                    invite.answered(whom.as_ref(), Err(failure));
                    return;
                }
            }
            Action::Accept => {
                if let Some(Overlay::Accept(accept)) = &mut self.overlay {
                    accept.refused(failure);
                    return;
                }
            }
            _ => {}
        }
        let place = self.place_of(session);
        self.notices
            .problem(format!("{}{place}", action.failed()), failure);
    }

    /// Goes after a result, to say in which session it is if that one is not
    /// shown.
    fn place_of(&self, session: Option<&str>) -> String {
        session.map_or_else(String::new, |id| format!(" in {}", self.session_called(id)))
    }

    fn succeeded(&mut self, session: Option<String>, action: Action, reply: Reply) {
        let place = self.place_of(session.as_deref());
        let mut done = format!("{}{place}", action.succeeded(&self.model, &reply));
        let is_here = session.is_none();
        let key = |id| (session.clone().unwrap_or_else(|| self.here()), Some(id));
        let path = match &reply {
            Reply::Saved { path } => Some(path.clone()),
            _ => None,
        };
        match action {
            Action::Send(to) => self.talk.sent(&to, true),
            Action::Answer(question, _) => {
                let key = key(question);
                self.inbox.notes.remove(&key);
                self.inbox.note_given(key, true);
            }
            Action::Pair => {
                if let Some(Overlay::Pair(pair)) = &mut self.overlay {
                    pair.answered(Ok(reply));
                }
                return;
            }
            Action::Unlock | Action::SetPin(_) => {
                if let Some(pin) = pin::take(&mut self.overlay, session.as_deref()) {
                    pin.accepted(self);
                }
            }
            Action::Change(change) => {
                if let Change::Decide { message, allow, .. } = &change {
                    let key = key(*message);
                    self.inbox.notes.remove(&key);
                    if !is_here {
                        self.inbox.note_given(key, *allow);
                        return self.notices.done(done, path);
                    }
                }
                let absent = self.model.machine(change.machine()).filter(|m| !m.online);
                if let Some(machine) = absent {
                    done = format!("{done}. It takes effect when {} is back", machine.name);
                }
                if absent.is_some() || matches!(change, Change::Decide { .. }) {
                    self.model.outbox.add(change);
                }
            }
            Action::Invite(whom) => {
                // Without the dialog nobody would see the code, so it is shown.
                let is_open = matches!(self.overlay, Some(Overlay::Invite(_)));
                if !is_open {
                    self.overlay = Some(Overlay::Invite(Invite::machine()));
                }
                if let Some(Overlay::Invite(invite)) = &mut self.overlay {
                    invite.answered(whom.as_ref(), Ok(reply));
                }
            }
            Action::Accept => {
                self.overlay
                    .take_if(|open| matches!(open, Overlay::Accept(_)));
                if let Reply::Status(status) = &reply {
                    self.entered = people::shown(status).map(|shown| shown.id.clone());
                }
            }
            Action::Dialog { dialog, .. } => {
                let session = session.unwrap_or_else(|| self.here());
                cards::of(self, &session).answered(dialog);
            }
            Action::Limits => self.loaded.want_storage(),
            Action::Net(_) => {
                self.overlay.take_if(|open| matches!(open, Overlay::Net(_)));
                self.loaded.want_nets();
            }
            _ => {}
        }
        self.notices.done(done, path);
    }

    /// Asks for the PIN, or forgets that it was given.
    pub(crate) fn toggle_lock(&mut self) {
        if self.model.is_locked() {
            self.overlay = Some(Overlay::Pin(pin::PinPrompt::unlock()));
        } else if self.model.unlocked {
            // Shown at once. The connection closes as soon as it is free.
            self.link.lock();
            self.model.unlocked = false;
        }
    }
}
