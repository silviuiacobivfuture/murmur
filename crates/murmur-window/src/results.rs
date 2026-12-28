//! Starts actions and shows what came of them.

use murmur_proto::{Failure, Reply, Request};

use crate::{
    action::Action,
    app::App,
    control,
    outbox::Change,
    overlays::{Overlay, invite::Invite, pin},
    people,
};

/// An action that was sent and not answered yet.
pub struct Pending {
    pub action: Action,
    /// Kept to carry the action out after unlocking. `None` for requests that
    /// hold a PIN or password, and for those that were already repeated once.
    repeat: Option<Request>,
}

impl App {
    /// Starts an action. Its result is shown when it arrives.
    pub(crate) fn act(&mut self, action: Action, request: Request) -> bool {
        let secret = matches!(
            request,
            Request::Unlock { .. }
                | Request::SetPin { .. }
                | Request::ChangeNets { .. }
                | Request::Invite { .. }
                | Request::AcceptInvitation { .. }
        );
        let repeat = (!secret).then(|| request.clone());
        self.start(Pending { action, repeat }, request)
    }

    /// Carries out an action again that was refused before unlocking.
    pub(crate) fn act_again(&mut self, action: Action, request: Request) {
        if let Action::Send(to) = &action {
            self.talk.sending(to);
        }
        let repeat = None;
        self.start(Pending { action, repeat }, request);
    }

    fn start(&mut self, pending: Pending, request: Request) -> bool {
        let Some(id) = self.link.ask(request) else {
            let failure = Failure {
                code: "window.busy".into(),
                message: "too many requests are waiting".into(),
                why: "the murmur daemon is answering slowly".into(),
                fix: "wait a moment and try again; if it repeats, run `murmur doctor`".into(),
            };
            self.refused(&pending.action, failure);
            return false;
        };
        self.pending.insert(id, pending);
        true
    }

    pub(crate) fn is_pending(&self, matches: impl Fn(&Action) -> bool) -> bool {
        self.pending
            .values()
            .any(|pending| matches(&pending.action))
    }

    pub(crate) fn answered(&mut self, id: u64, result: Result<Reply, Failure>) {
        let Some(Pending { action, repeat }) = self.pending.remove(&id) else {
            return;
        };
        match result {
            Err(failure) if failure.code == control::LOCKED && repeat.is_some() => {
                self.model.unlocked = false;
                if let Some(request) = repeat {
                    pin::hold(&mut self.overlay, action, request);
                }
            }
            Err(failure) => self.refused(&action, failure),
            Ok(reply) => self.succeeded(action, reply),
        }
    }

    /// Shows why an action did not happen, where the Human is looking.
    pub(crate) fn refused(&mut self, action: &Action, failure: Failure) {
        match action {
            Action::Send(to) => self.talk.sent(to, false),
            Action::Pair => {
                if let Some(Overlay::Pair(pair)) = &mut self.overlay {
                    pair.answered(Err(failure));
                }
                return;
            }
            Action::Unlock | Action::SetPin(_) => {
                if let Some(Overlay::Pin(pin)) = &mut self.overlay {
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
        self.notices.problem(action.failed(), failure);
    }

    fn succeeded(&mut self, action: Action, reply: Reply) {
        let mut done = action.succeeded(&reply);
        let path = match &reply {
            Reply::Saved { path } => Some(path.clone()),
            _ => None,
        };
        match action {
            Action::Send(to) => self.talk.sent(&to, true),
            Action::Answer(question, _) => {
                self.talk.notes.remove(&question);
            }
            Action::Pair => {
                if let Some(Overlay::Pair(pair)) = &mut self.overlay {
                    pair.answered(Ok(reply));
                }
                return;
            }
            Action::Unlock | Action::SetPin(_) => {
                if let Some(Overlay::Pin(pin)) =
                    self.overlay.take_if(|o| matches!(o, Overlay::Pin(_)))
                {
                    pin.accepted(self);
                }
            }
            Action::Change(change) => {
                if let Change::Decide { message, .. } = &change {
                    self.talk.notes.remove(message);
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
            Action::Dialog { dialog, .. } => self.talk.cards.answered(dialog),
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
