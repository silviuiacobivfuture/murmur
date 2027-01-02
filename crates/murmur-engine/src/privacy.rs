//! What the machines of one Human may know of what another one does in the same
//! room.
//!
//! A machine asks for everything that it lacks, and the log has no gaps. In place
//! of an entry that is not for it, it gets one that says only that there is one:
//! without the hash, since a short text could be guessed from that.

use murmur_core::{Entry, MachineId, Timestamp};
use murmur_proto::{AgentInfo, EntryId, Event, decode};
use murmur_store::Hash;

use crate::{Engine, members::Members};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sight {
    Shown,
    Hidden,
    /// This machine does not know enough to tell. Another one has to send it.
    Unclear,
}

/// Stands for an entry that its receiver may not see.
fn withheld(entry: &Entry) -> Entry {
    Entry {
        author: entry.author,
        sequence: entry.sequence,
        timestamp: Timestamp::default(),
        lasting: false,
        hash: [0; 32],
        signature: [0; 64],
        body: Vec::new(),
    }
}

/// No real entry has this hash.
pub(crate) fn is_withheld(entry: &Entry) -> bool {
    entry.is_short() && entry.hash == [0; 32]
}

impl Members {
    /// Only those who may see an entry can say that another one may not.
    /// Otherwise an invited Human could keep things from the others.
    pub(crate) fn may_withhold(
        &self,
        sender: MachineId,
        author: MachineId,
        own: MachineId,
    ) -> bool {
        // Before it has read that it was admitted, it cannot know better.
        self.human(own).is_none()
            || (!self.same_human(author, own)
                && (self.same_human(sender, author) || self.same_human(sender, own)))
    }
}

impl Engine {
    /// The entry as `reader` gets it, or `None` if another machine must send it.
    pub(crate) fn for_reader(&self, entry: Entry, reader: MachineId) -> Option<Entry> {
        if !self.members.has_guests() {
            return Some(entry);
        }
        match self.sight(&entry, reader) {
            Sight::Shown => Some(entry),
            Sight::Hidden => Some(withheld(&entry)),
            Sight::Unclear => None,
        }
    }

    fn sight(&self, entry: &Entry, reader: MachineId) -> Sight {
        let same = |machine| self.members.same_human(machine, reader);
        if is_withheld(entry) {
            // What was kept from this Human may be meant for that one.
            return if same(self.id()) {
                Sight::Shown
            } else {
                Sight::Unclear
            };
        }
        if same(entry.author) {
            return Sight::Shown;
        }
        let Ok(event) = decode(&entry.body) else {
            // Deleted, or by a version that knows more than this one.
            return Sight::Hidden;
        };
        self.sight_of(&event, reader)
    }

    /// For an event that another Human's machine wrote.
    fn sight_of(&self, event: &Event, reader: MachineId) -> Sight {
        let same = |machine: &MachineId| self.members.same_human(*machine, reader);
        let shown_if = |is_shown| {
            if is_shown {
                Sight::Shown
            } else {
                Sight::Hidden
            }
        };
        match event {
            Event::Message(message) | Event::ToSubagent { message, .. } => shown_if(same(&message.machine)),
            Event::Reason { message, .. }
            | Event::Progress { message, .. }
            | Event::TakenBack { message }
            | Event::Decision { message, .. } => self.sight_of_message(*message, reader),
            Event::Answer(answer) => shown_if(same(&answer.to.author)),
            Event::PolicySet { machine, .. }
            | Event::AgentDismissed { machine, .. }
            | Event::Order { machine, .. }
            | Event::NetAllowed { machine, .. } => shown_if(same(machine)),
            // They may know what they got. What others got is not their business.
            Event::Shared { with, .. } => shown_if(self.members.human(reader) == Some(*with)),
            // For nobody else, whoever passes it on.
            Event::Personal { to, .. } | Event::Bond { to, .. } => {
                shown_if(self.members.human(reader) == Some(*to))
            }
            // The other nets are nobody else's business.
            Event::NetNamed { net, .. } => shown_if(self.room_net() == Some(net)),
            Event::ClipText(_)
            | Event::ClipFiles(_)
            | Event::Question(_)
            | Event::Main { .. }
            | Event::LeadPlace { .. }
            | Event::RoleAsked { .. }
            | Event::RoleAnswered { .. }
            | Event::RoleClosed { .. }
            | Event::LeadWait { .. }
            | Event::LeadNotes(_)
            | Event::RouterSet(_)
            | Event::Routed(_)
            | Event::Phone { .. }
            | Event::PhonePass { .. }
            | Event::Dialog(_)
            | Event::DialogAnswer { .. }
            | Event::DialogClosed { .. }
            | Event::ChangeAsked { .. }
            | Event::ChangeAnswered { .. }
            | Event::Template { .. }
            | Event::Task(_)
            | Event::ConversationRemoved { .. }
            | Event::UpdateAnswered { .. }
            | Event::Altered(_)
            | Event::GuestDid { .. }
            | Event::AgentNamed { .. } => Sight::Hidden,
            Event::Settled(settled) => self.sight_of(&settled.plain(), reader),
            Event::Context(event) => shown_if(self.may_see_context(event, reader)),
            // Whoever may see what is in it may see it now.
            Event::Later { event, .. } => match decode(event) {
                Ok(Event::Later { .. }) | Err(_) => Sight::Hidden,
                Ok(event) => self.sight_of(&event, reader),
            },
            Event::MachineJoined { .. }
            | Event::MachineRemoved { .. }
            | Event::MachineRenamed { .. }
            | Event::MachineOf { .. }
            | Event::HumanNamed { .. }
            | Event::TeamChanged { .. }
            | Event::Lead { .. }
            // Guests see who leads.
            | Event::LeadStep(_)
            | Event::RoomMoved { .. }
            | Event::RoomRenamed { .. }
            | Event::AgentRenamed { .. }
            | Event::TeamSet { .. }
            // Their agents work by it too.
            | Event::RoomSet { .. } => Sight::Shown,
        }
    }

    /// For what is only of use together with a message.
    fn sight_of_message(&self, message: EntryId, reader: MachineId) -> Sight {
        if self.members.same_human(message.author, reader) {
            return Sight::Shown;
        }
        match self.messages.receiver(message) {
            Some(receiver) if self.members.same_human(receiver, reader) => Sight::Shown,
            Some(_) => Sight::Hidden,
            None if self.versions.seen(message.author) < message.sequence => Sight::Unclear,
            None => Sight::Hidden,
        }
    }

    /// Whether a machine may have a file: only if a message from this Human
    /// brings it to that one. Knowing a hash is not enough, or anybody could ask
    /// whether this machine has a certain file, so mentions that others wrote do
    /// not count.
    pub fn may_fetch(&self, hash: &Hash, reader: MachineId, now: u64) -> bool {
        self.members.same_human(reader, self.id())
            || self.guest_may_have(hash, reader, now)
            || self.person_may_have(hash, reader)
            || self.history.mentions(hash).any(|id| {
                let to = self.messages.receiver(id);
                self.members.same_human(id.author, self.id())
                    && to.is_some_and(|to| self.members.same_human(to, reader))
            })
    }

    /// The agents here, as another machine may see them.
    pub fn agents_for(&self, reader: MachineId) -> Vec<AgentInfo> {
        let mut agents = self.agents();
        if !self.members.same_human(reader, self.id()) {
            for agent in &mut agents {
                agent.folder.clear();
                agent.title.clear();
            }
        }
        agents
    }
}
