//! Asks the daemon, and does what follows from its answers.

use eframe::egui::Context;
use murmur_core::{Address, Label, Recipient};
use murmur_proto::{
    ArrangeAsk, ChangeAsk, ChangeInfo, EntryId, Failure, NamedChange, Reply, Request, Sender,
    TeamAsk, TeamPatch, Waiting,
};

use super::{Manage, Opened};
use crate::{
    action::Action,
    app::{App, View},
    kit::Undo,
    overlays::{
        Overlay,
        change::Sheet,
        members::Members,
        pin,
        room::{RoomEdit, What},
    },
    people,
};

impl App {
    pub(crate) fn open_team(&mut self, team: Label) {
        let is_direct = self.view != View::Teams;
        self.go(View::Teams);
        self.overlay = None;
        self.managing.opened = Some(Opened {
            team: Some(team),
            is_direct,
        });
    }

    /// Shows a room and opens its page.
    pub(crate) fn open_room(&mut self, ctx: &Context, room: &str) {
        if self.cannot_go(room).is_some() {
            return;
        }
        if !self.is_here(room) {
            self.switch(ctx, room);
        }
        let is_direct = self.view != View::Rooms;
        self.go(View::Rooms);
        self.managing.opened = Some(Opened {
            team: None,
            is_direct,
        });
    }

    /// Shows what a change of the Human would do, and makes it after the yes.
    /// What lets nothing more pass needs none.
    pub(crate) fn propose(&mut self, change: NamedChange) {
        let request = Request::Change(ChangeAsk::Preview {
            change: change.clone(),
        });
        self.act(Manage::Preview(change).into(), request);
    }

    pub(crate) fn make_change(&mut self, change: NamedChange, seen: String) {
        let request = Request::Change(ChangeAsk::Ask {
            from: Sender::User,
            change,
            why: String::new(),
        });
        self.act(Manage::Ask { seen }.into(), request);
    }

    /// The yes names the outcome that was on the sheet.
    pub(crate) fn answer_change(&mut self, info: ChangeInfo, room: String, allow: bool) {
        let seen = info.outcome.as_ref().filter(|_| allow);
        let request = Request::Change(ChangeAsk::Answer {
            id: info.id,
            allow,
            seen: seen.map_or_else(String::new, |outcome| outcome.seen.clone()),
        });
        let here = room.clone();
        let info = Box::new(info);
        self.act_in(&here, Manage::Answer { info, room, allow }.into(), request);
    }

    pub(crate) fn is_answering_change(&self, id: EntryId) -> bool {
        self.is_pending(|action| {
            matches!(action, Action::Manage(manage)
                if matches!(&**manage, Manage::Answer { info, .. } if info.id == id))
        })
    }

    /// Shows a change that waits as it is now.
    pub(crate) fn look_at_change(&mut self, id: EntryId, room: String, is_other: bool) {
        let action = Manage::Look { id, room, is_other };
        self.act(action.into(), Request::Inbox);
    }

    pub(crate) fn patch_team(&mut self, team: &Label, patch: TeamPatch<Address>) {
        let action = match &patch.name {
            Some(to) => Manage::NameTeam {
                from: team.clone(),
                to: to.clone(),
            },
            None => Manage::Texts(team.clone()),
        };
        let request = Request::Team(TeamAsk::Change {
            from: Sender::User,
            team: team.clone(),
            patch,
            why: String::new(),
        });
        self.act(action.into(), request);
    }

    pub(crate) fn remove_talk(&mut self, with: Recipient, undo: bool) {
        let request = Request::Arrange(ArrangeAsk::RemoveConversation {
            with: with.clone(),
            undo,
        });
        self.act(Manage::Conversation { with, undo }.into(), request);
    }

    /// What came of a request: it waits, although the Human made it. If it does
    /// what they have just seen, that was their yes.
    pub(crate) fn change_waits(&mut self, action: &Action, info: ChangeInfo) {
        let shown = match action {
            Action::Manage(manage) => match &**manage {
                Manage::Ask { seen } => Some(seen),
                _ => None,
            },
            _ => None,
        };
        let now = info.outcome.as_ref().map(|outcome| &outcome.seen);
        let room = self.here();
        if shown.is_some() && shown == now {
            return self.answer_change(info, room, true);
        }
        let is_again = shown.is_some();
        self.overlay = Some(Overlay::Change(Box::new(Sheet::waiting(
            info, room, is_again,
        ))));
    }

    /// Returns what is left to tell where problems are told.
    pub(crate) fn manage_refused(
        &mut self,
        room: Option<&str>,
        manage: &Manage,
        failure: Failure,
    ) -> Option<Failure> {
        match manage {
            Manage::Find | Manage::Create(_) | Manage::Join | Manage::Password => {
                if let Some(Overlay::Room(edit)) = &mut self.overlay {
                    edit.refused(manage, failure);
                    return None;
                }
                // The dialog was closed before the answer came.
                if *manage == Manage::Find {
                    return None;
                }
            }
            Manage::Claudes => {
                if let Some(Overlay::Members(members)) = &mut self.overlay {
                    members.refused(failure);
                }
                return None;
            }
            Manage::Answer { info, .. } if failure.code == "change.outdated" => {
                let room = room.map_or_else(|| self.here(), Into::into);
                self.look_at_change(info.id, room, true);
                return None;
            }
            _ => {}
        }
        Some(failure)
    }

    /// Returns whether the result is told in a line.
    pub(crate) fn managed(&mut self, room: Option<String>, manage: Manage, reply: Reply) -> bool {
        match (manage, reply) {
            (Manage::Preview(change), Reply::Outcome(outcome)) => {
                if outcome.guarded {
                    let sheet = Sheet::own(change, outcome);
                    self.overlay = Some(Overlay::Change(Box::new(sheet)));
                } else {
                    self.make_change(change, outcome.seen);
                }
                return false;
            }
            (Manage::Look { id, room, is_other }, Reply::Inbox { items, .. }) => {
                let info = items.into_iter().find_map(|entry| match entry.what {
                    Waiting::Change { change } if change.id == id => Some(change),
                    _ => None,
                });
                if let Some(info) = info {
                    let sheet = Sheet::waiting(info, room, is_other);
                    self.overlay = Some(Overlay::Change(Box::new(sheet)));
                }
                self.link.look();
                return false;
            }
            (Manage::Why(id), Reply::Why(verdict)) => {
                self.managing.verdicts.insert(id, verdict);
                return false;
            }
            (Manage::Find, Reply::Rooms { rooms, .. }) => {
                if let Some(Overlay::Room(edit)) = &mut self.overlay {
                    edit.found(rooms, self.model.status.as_deref());
                }
                return false;
            }
            (Manage::Claudes, Reply::Claudes { claudes, failure }) => {
                if let Some(Overlay::Members(members)) = &mut self.overlay {
                    members.found(claudes, failure);
                }
                return false;
            }
            (
                Manage::Preview(_)
                | Manage::Look { .. }
                | Manage::Why(_)
                | Manage::Find
                | Manage::Claudes,
                _,
            ) => {
                return false;
            }
            (Manage::Answer { info, allow, .. }, _) => {
                let room = room.unwrap_or_else(|| self.here());
                self.inbox.note_given((room, Some(info.id)), allow);
            }
            (manage @ (Manage::Create(_) | Manage::Join), reply) => {
                self.close_room_edit();
                self.managing.is_new = matches!(manage, Manage::Create(_));
                if let Reply::Status(status) = &reply {
                    self.entered = people::shown(status).map(|shown| shown.id.clone());
                }
            }
            (Manage::Password, _) => self.close_room_edit(),
            (Manage::Leave(name), reply) => {
                let done = Manage::Leave(name).succeeded(&reply);
                self.managing.left = Some(done);
            }
            (Manage::NameTeam { from, to }, _) => self.managing.renamed(&from, &to),
            (Manage::Begin { team, agents }, _) => {
                self.add_agents(&team, agents);
                self.open_team(team);
            }
            (Manage::SaveTemplate(_) | Manage::DeleteTemplate(_), _) => {
                self.loaded.want_templates();
            }
            (Manage::Conversation { with, undo }, _) => self.talk_removed(with, undo),
            (
                Manage::Ask { .. }
                | Manage::Rename { .. }
                | Manage::Texts(_)
                | Manage::AddClaude(_),
                _,
            ) => {}
        }
        true
    }

    /// One after the other, so that they are listed in the order of choice.
    pub(crate) fn add_agents(&mut self, team: &Label, agents: Vec<Address>) {
        for agent in agents {
            self.set_member(team, agent, true);
        }
    }

    pub(crate) fn set_member(&mut self, team: &Label, agent: Address, member: bool) {
        let action = Action::Team {
            team: team.clone(),
            agent: agent.clone(),
            member,
        };
        let request = Request::SetTeam {
            team: team.clone(),
            agent,
            member,
        };
        self.act(action, request);
    }

    fn close_room_edit(&mut self) {
        self.overlay
            .take_if(|open| matches!(open, Overlay::Room(_)));
    }

    fn talk_removed(&mut self, with: Recipient, undo: bool) {
        if undo {
            return;
        }
        if self.view == View::Work {
            self.go_back();
        }
        self.talk.selected.take_if(|selected| *selected == with);
        let words = format!(
            "Removed the conversation with {}. Its messages stay until their time is over",
            self.model.words_of(&with)
        );
        self.managing.undo = Some((Undo::new(words), with));
    }

    /// Whether the Human is leaving the shown room, which then is done.
    pub(crate) fn note_left(&mut self) -> bool {
        let left = self
            .pending
            .values()
            .find_map(|pending| match &pending.action {
                Action::Manage(manage) if matches!(**manage, Manage::Leave(_)) => {
                    Some(manage.succeeded(&Reply::Done))
                }
                _ => None,
            });
        if left.is_some() {
            self.pending.clear();
            self.managing.left = left;
        }
        self.managing.left.is_some()
    }

    /// Goes from the room that was left to the usual one.
    pub(crate) fn leave_room(&mut self, ctx: &Context) {
        let Some(done) = self.managing.left.take() else {
            return;
        };
        // Nothing that was open or written there is of use any more.
        self.room = None;
        self.show_room(ctx, None);
        self.go(View::Rooms);
        self.notices.done(done, None);
    }

    /// What this machine is called in the shown room.
    pub(crate) fn this_machine_name(&self) -> String {
        let machines = self.model.status.iter().flat_map(|status| &status.machines);
        let own = machines.into_iter().find(|machine| machine.is_this);
        own.map_or_else(|| "this machine".into(), |own| own.name.to_string())
    }

    /// Opens the dialog that adds Claudes of this machine to the shown room.
    pub(crate) fn choose_members(&mut self) {
        pin::before(self, Overlay::Members(Members::default()));
    }

    /// Opens the dialog for creating or joining a room, or for the password.
    pub(crate) fn edit_room(&mut self, what: What) {
        let edit = RoomEdit::new(what, self.model.status.as_deref());
        pin::before(self, Overlay::Room(Box::new(edit)));
    }
}
