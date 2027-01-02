//! Does what a guest may have done, and writes it down for the Human.

use murmur_core::{Address, Label, MachineId, NameProblem, Recipient};
use murmur_proto::{EntryId, Event, GuestAct, Packed, Scope, Sender, ShareRefusal, ShareVerdict};

use super::Human;
use crate::{DialogError, Draft, Engine, EngineError};

/// A guest learns no folder, also not from the one that has a name already.
fn without_folder(mut error: EngineError) -> EngineError {
    if let EngineError::Name(name) = &mut error
        && let NameProblem::Taken(by) = &mut name.problem
    {
        *by = None;
    }
    error
}

impl Engine {
    /// Whether a guest may see and use the commands of this agent here: by their access to
    /// the machine, or because it was lent to them. Returns since when they may see what ran.
    pub fn guest_may_drive(
        &self,
        asker: MachineId,
        agent: &Label,
        now: u64,
    ) -> Result<u64, ShareRefusal> {
        let shared = self.guest_share(asker, now);
        let shared = shared.and_then(|(_, share)| share.may_drive(self.id(), now).map(|()| 0));
        shared.or_else(|refusal| {
            let agent = self.agents.present_name(agent);
            let mut lent = self.lent_to(asker, now).into_iter();
            lent.find(|lent| Some(&lent.agent) == agent.as_ref())
                .filter(|lent| lent.share.may_drive(self.id(), now).is_ok())
                .map(|lent| lent.since)
                .ok_or(refusal)
        })
    }

    /// Does for a guest what only changes the room: all but starting and stopping, which
    /// the daemon does. The access is checked in the same step. Everything is for agents
    /// of this machine only.
    pub fn act_for_guest(
        &mut self,
        asker: MachineId,
        act: &GuestAct,
        now: u64,
    ) -> Result<Result<ShareVerdict, ShareRefusal>, EngineError> {
        let (guest, verdict) = match self.guest_verdict(asker, act, now) {
            Ok(allowed) => allowed,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if verdict != ShareVerdict::Allowed {
            return Ok(Ok(verdict));
        }
        self.do_and_note(guest, act, now).map_err(without_folder)?;
        Ok(Ok(verdict))
    }

    pub(super) fn do_and_note(
        &mut self,
        who: Human,
        act: &GuestAct,
        now: u64,
    ) -> Result<(), EngineError> {
        // The daemon does these, and notes them once they are done.
        let is_outside = matches!(
            act,
            GuestAct::Start { .. }
                | GuestAct::Stop { .. }
                | GuestAct::Run { .. }
                | GuestAct::Set { .. }
        );
        if is_outside {
            return Ok(());
        }
        self.transact(now, |engine| {
            let author = engine.id();
            let sequence = engine.versions.seen(author) + 1;
            let written = engine.do_for_guest(act, now)?;
            // So that the history says who did it.
            let is_new = engine.versions.seen(author) >= sequence;
            let entry = written.or(is_new.then_some(EntryId { author, sequence }));
            engine.note_guest(who, act, entry, now)
        })
    }

    fn do_for_guest(&mut self, act: &GuestAct, now: u64) -> Result<Option<EntryId>, EngineError> {
        let here = self.members.name(self.id()).ok_or(EngineError::Internal)?;
        let at = |agent: &Label| Address {
            agent: agent.clone(),
            machine: here.clone(),
        };
        match act {
            GuestAct::Decide { message, allow } => {
                let open = self.messages.open_message(*message);
                if open.is_none_or(|open| open.machine != self.id()) {
                    return Err(EngineError::AlreadyDecided);
                }
                self.decide(*message, *allow, now)?;
            }
            GuestAct::Reply { question, text } => {
                let asked = self.questions().into_iter().find(|one| one.id == *question);
                let from = match asked.map(|one| (one.id.author, one.event)) {
                    Some((author, Event::Question(asked))) if author == self.id() => asked.from,
                    _ => return Err(EngineError::AlreadyDecided),
                };
                let draft = Draft {
                    text: text.clone(),
                    reply_to: Some(*question),
                    ..Draft::default()
                };
                return self.write_to(at(&from), draft, now);
            }
            GuestAct::Dialog { dialog, reply } => {
                if dialog.author != self.id() {
                    return Err(DialogError::Closed.into());
                }
                self.answer_dialog(*dialog, reply.clone(), now)?;
            }
            GuestAct::Write { agent, text } => {
                let draft = Draft {
                    text: text.clone(),
                    ..Draft::default()
                };
                return self.write_to(at(agent), draft, now);
            }
            GuestAct::Rename { agent, name } => {
                self.rename_agent(&at(agent), Some(name.clone()), now)?;
            }
            GuestAct::Policy { agent, policy } => {
                self.set_policy(&Scope::Agent(at(agent)), Some(*policy), now)?;
            }
            GuestAct::Remove { agent } => self.dismiss_agent(&at(agent), now)?,
            // What these do is not in the log. Only that they were done is.
            GuestAct::Start { .. }
            | GuestAct::Stop { .. }
            | GuestAct::Run { .. }
            | GuestAct::Set { .. } => {}
        }
        Ok(None)
    }

    fn write_to(
        &mut self,
        to: Address,
        draft: Draft,
        now: u64,
    ) -> Result<Option<EntryId>, EngineError> {
        let sent = self.send(Sender::User, &Recipient::Agent(to), draft, now)?;
        Ok(sent.first().map(|sent| sent.id))
    }

    /// Writes down what the daemon did for the guest at this machine.
    pub fn note_done(
        &mut self,
        asker: MachineId,
        act: &GuestAct,
        now: u64,
    ) -> Result<(), EngineError> {
        let who = self.human_of(asker);
        self.note_guest(who, act, None, now)
    }

    /// Writes down what a guest had done here.
    pub fn note_guest(
        &mut self,
        who: Human,
        act: &GuestAct,
        entry: Option<EntryId>,
        now: u64,
    ) -> Result<(), EngineError> {
        let act = Packed::new(act).map_err(|_| EngineError::Internal)?;
        self.record(Event::GuestDid { who, act, entry }, now)?;
        Ok(())
    }
}
