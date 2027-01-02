//! Shows what came of the actions that `pending.rs` starts.

use murmur_proto::{Failure, Reply};

mod giving;

use crate::{
    action::Action,
    app::App,
    control,
    outbox::Change,
    overlays::{Overlay, invite::Invite, login, permit, pin},
    people,
    persons::Meeting,
    views::cards,
};

pub use crate::pending::Pending;

impl App {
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
            Err(failure) if control::NEEDS_LOGIN.contains(&failure.code.as_str()) => {
                login::needed(self, (room, action, repeat), failure);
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
            Action::Meet(Meeting::Wish(_)) => {
                let Some(rest) = self.wish_refused(failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Meet(Meeting::Near(_)) => {
                let Some(rest) = self.near_refused(failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Meet(meeting) => self.met(meeting, false, false),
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
            Action::LogIn => {
                if let Some(Overlay::LogIn(open)) = &mut self.overlay {
                    return open.refused(failure);
                }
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
            Action::NewTask { .. } => {
                if let Some(Overlay::Task(sheet)) = &mut self.overlay
                    && sheet.is_for(None)
                {
                    sheet.refused(failure);
                    return;
                }
            }
            Action::Afar { .. } => {
                let Some(rest) = self.afar_refused(failure) else {
                    return;
                };
                failure = rest;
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
            Action::Own(own) => {
                let Some(rest) = self.own_refused(own, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Backup(backing) => {
                let Some(rest) = self.backup_refused(backing, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Nets(netting) => {
                let Some(rest) = self.nets_refused(netting, failure) else {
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
            Action::Share(sharing) => {
                let Some(rest) = self.share_refused(sharing, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Way(way) => {
                let Some(rest) = self.way_refused(way, failure) else {
                    return;
                };
                failure = rest;
            }
            Action::Driving(doing) => {
                let Some(rest) = self.driving_refused(doing, failure) else {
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
        let room = room.filter(|_| !matches!(action, Action::Router(_) | Action::Share(_)));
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
        let said = action.succeeded(&self.model, &reply);
        let mut done = format!("{said}{place}");
        let is_here = room.is_none();
        self.note_answered(room.as_deref(), &action);
        let key = |id| (room.clone().unwrap_or_else(|| self.here()), Some(id));
        let path = match &reply {
            Reply::Saved { path } => Some(path.clone()),
            _ => None,
        };
        match action {
            Action::Plane(_) => self.loaded.want_accounts(),
            Action::Send(to) => self.talk.sent(&to, true),
            Action::Meet(Meeting::Wish(wishing)) => {
                if !self.wished(&wishing) {
                    return;
                }
            }
            Action::Meet(Meeting::Near(near)) => {
                if !self.near_done(&near) {
                    return;
                }
            }
            Action::Meet(meeting) => self.met(&meeting, false, true),
            Action::Reword(to) => self.talk.stop_edit(&to),
            Action::Answer(question, ..) => {
                let key = key(question);
                self.inbox.notes.remove(&key);
                self.inbox.note_given(key, true);
            }
            Action::LogIn => {
                self.model.logins += 1;
                self.shares_are_stale();
                match self.overlay.take() {
                    Some(Overlay::LogIn(open)) => open.accepted(self),
                    other => self.overlay = other,
                }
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
                    // What was typed in another one is not lost.
                    let open = self.overlay.take();
                    self.overlay = Some(Overlay::Invite(Invite::above(open)));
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
            Action::Own(own) => {
                if !self.own_done(&own, reply) {
                    return;
                }
            }
            Action::Backup(backing) => {
                if !self.backup_done(&backing, reply) {
                    return;
                }
            }
            Action::Nets(netting) => {
                if !self.nets_done(&netting, reply) {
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
            Action::Driving(doing) => {
                if !self.driven(*doing, reply) {
                    return;
                }
            }
            Action::Share(sharing) => {
                if !self.shared(sharing, &reply) {
                    return;
                }
                // Its words say where it was.
                done = said;
            }
            Action::Way(way) => self.way_done(way),
            Action::Permits => return self.learn_permits(reply),
            Action::Permit { machine, .. } => {
                if !self.permitted(&machine, &reply) {
                    return;
                }
            }
            Action::Afar { machine, again, .. } => {
                if !self.set_done(&machine, again, reply) {
                    return;
                }
            }
            Action::Warnings(machine) => self.machine_changed(&machine, reply),
            Action::Limits => self.loaded.want_storage(),
            Action::Sounds(_) => self.loaded.want_sounds(),
            Action::Task { key, .. } => {
                let is_done = |open: &mut Overlay| matches!(open, Overlay::Task(sheet) if sheet.is_for(key.as_deref()));
                self.overlay.take_if(is_done);
            }
            Action::NewTask { to } => {
                self.overlay
                    .take_if(|open| matches!(open, Overlay::Task(sheet) if sheet.is_for(None)));
                // One message says both, once the agent has it.
                if let Reply::Task(task) = &reply {
                    return self.give_new(room, task.info.key.clone(), to);
                }
            }
            Action::Net(_) => {
                self.overlay.take_if(|open| matches!(open, Overlay::Net(_)));
                self.nets.is_stale();
                self.loaded.want_nets();
            }
            _ => {}
        }
        self.notices.done(done, path);
    }
}
