//! Starts actions and shows what came of them.

use murmur_proto::{ControlAsk, ControlReply, DefaultsAsk, Failure, PlaneAsk, Reply, Request};

use crate::{
    action::Action,
    app::App,
    control,
    outbox::Change,
    overlays::{Overlay, invite::Invite, permit, pin},
    people,
    views::cards,
};

/// An action that was sent and not answered yet.
pub struct Pending {
    pub action: Action,
    /// The ID of the room it is for, if that one is not shown.
    pub room: Option<String>,
    /// Kept to carry the action out after unlocking. `None` for requests that
    /// hold a PIN or password, and for those that were already repeated once.
    repeat: Option<Request>,
}

impl App {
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
        let secret = matches!(
            request,
            Request::Unlock { .. }
                | Request::SetPin { .. }
                | Request::ResetPin { .. }
                | Request::ChangeNets { .. }
                | Request::Invite { .. }
                | Request::AcceptInvitation { .. }
                | Request::CreateRoom { .. }
                | Request::Join { .. }
                | Request::ChangePassword { .. }
                | Request::Defaults(DefaultsAsk::Password { .. } | DefaultsAsk::Pin { .. })
                | Request::Control(ControlAsk::Permit {
                    password: Some(_),
                    ..
                })
                | Request::Control(ControlAsk::Do {
                    password: Some(_),
                    ..
                })
                | Request::Plane(PlaneAsk::Check { .. } | PlaneAsk::Connect { .. })
        );
        let repeat = (!secret).then(|| request.clone());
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

    pub(crate) fn answered(&mut self, id: u64, result: Result<Reply, Failure>) {
        let Some(pending) = self.pending.remove(&id) else {
            return;
        };
        let Pending {
            action,
            room,
            repeat,
        } = pending;
        match result {
            Err(failure) if failure.code == control::LOCKED && repeat.is_some() => {
                if room.is_none() {
                    self.model.unlocked = false;
                }
                if let Some(request) = repeat {
                    pin::hold(&mut self.overlay, room, action, request);
                }
            }
            Err(failure)
                if failure.code == control::NEEDS_PIN
                    && room.is_none()
                    && self.model.guest().is_none()
                    && repeat.is_some() =>
            {
                if let Some(request) = repeat {
                    pin::set_first(&mut self.overlay, action, request);
                }
            }
            Err(failure) => self.refused(room.as_deref(), &action, failure),
            Ok(reply) => self.succeeded(room, action, reply),
        }
    }

    /// Shows why an action did not happen, where the Human is looking.
    pub(crate) fn refused(&mut self, room: Option<&str>, action: &Action, mut failure: Failure) {
        match action {
            Action::Send(to) => self.talk.sent(to, false),
            Action::Reword(to) => {
                self.talk.sent(to, false);
                if failure.code == "message.arrived" {
                    // It can only be a new message now.
                    if let Some(draft) = self.talk.drafts.get_mut(to) {
                        draft.edit = None;
                    }
                    let title = "The agent already has your message. Your new text is still \
                                 here. Send it as a new message";
                    return self.notices.problem(title.into(), failure);
                }
            }
            Action::Pair => {
                if let Some(Overlay::Pair(pair)) = &mut self.overlay {
                    pair.answered(Err(failure));
                }
                return;
            }
            Action::Unlock | Action::SetPin(_) => {
                if let Some(pin) = pin::of(&mut self.overlay, room) {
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
            Action::Task { key, .. } => {
                if let Some(Overlay::Task(sheet)) = &mut self.overlay
                    && sheet.is_for(key.as_deref())
                {
                    sheet.refused(failure);
                    return;
                }
            }
            // Without it the sheet only does not say what is open already.
            Action::Permits => return,
            Action::Permit { machine, .. } if permit::find(&mut self.overlay).is_some() => {
                permit::answered(self, machine, Err(failure));
                return;
            }
            Action::Accept => {
                if let Some(Overlay::Accept(accept)) = &mut self.overlay {
                    accept.refused(failure);
                    return;
                }
            }
            Action::Manage(manage) => {
                let Some(rest) = self.manage_refused(room, manage, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Router(routing) => {
                let Some(rest) = self.route_refused(routing, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Move(moved) => {
                let Some(rest) = self.move_refused(moved, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Starting(starting) => {
                let Some(rest) = self.start_refused(starting, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Telling(telling) => match self.telling_refused(telling, failure) {
                Some(rest) => failure = rest,
                None => return,
            },
            _ => {}
        }
        // This one names the room itself.
        let room = room.filter(|_| !matches!(action, Action::Router(_)));
        let place = self.place_of(room);
        self.notices
            .problem(format!("{}{place}", action.failed()), failure);
    }

    /// Goes after a result, to say in which room it is if that one is not
    /// shown.
    fn place_of(&self, room: Option<&str>) -> String {
        room.map_or_else(String::new, |id| format!(" in {}", self.room_called(id)))
    }

    fn succeeded(&mut self, room: Option<String>, action: Action, reply: Reply) {
        if let Reply::ChangeWaits { change } = reply {
            return self.change_waits(&action, change);
        }
        let place = self.place_of(room.as_deref());
        let mut done = format!("{}{place}", action.succeeded(&self.model, &reply));
        let is_here = room.is_none();
        let key = |id| (room.clone().unwrap_or_else(|| self.here()), Some(id));
        let path = match &reply {
            Reply::Saved { path } => Some(path.clone()),
            _ => None,
        };
        match action {
            Action::Send(to) => self.talk.sent(&to, true),
            Action::Reword(to) => self.talk.stop_edit(&to),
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
                if let Some(pin) = pin::take(&mut self.overlay, room.as_deref()) {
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
                let room = room.unwrap_or_else(|| self.here());
                cards::of(self, &room).answered(dialog);
            }
            Action::Manage(manage) => {
                if !self.managed(room, *manage, reply) {
                    return;
                }
            }
            Action::Router(routing) => {
                if !self.routed(routing, reply) {
                    return;
                }
            }
            Action::Move(moved) => {
                if !self.moved(moved, &reply) {
                    return;
                }
            }
            Action::Starting(starting) => {
                if !self.started(starting, reply) {
                    return;
                }
            }
            Action::Telling(telling) => {
                if !self.told_text(*telling, reply) {
                    return;
                }
            }
            Action::Permits => {
                if let Reply::Control(ControlReply::Permits { machines }) = reply
                    && let Some(sheet) = permit::find(&mut self.overlay)
                {
                    sheet.learned(machines);
                }
                return;
            }
            Action::Permit { machine, .. } => {
                if !permit::answered(self, &machine, Ok(&reply)) {
                    return;
                }
                if let Some(Overlay::Move(sheet)) = &mut self.overlay {
                    sheet.allowed = true;
                }
            }
            Action::Limits => self.loaded.want_storage(),
            Action::Task { key, .. } => {
                let is_done = |open: &mut Overlay| matches!(open, Overlay::Task(sheet) if sheet.is_for(key.as_deref()));
                self.overlay.take_if(is_done);
            }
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
