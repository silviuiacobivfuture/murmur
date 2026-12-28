//! Keeps everything that follows from the log right while entries arrive.

use std::collections::BTreeSet;

use murmur_core::{Entry, Label, MachineId, Timestamp, VersionVector};
use murmur_proto::{EntryId, Event, decode};

use crate::{
    Engine, EngineError,
    answers::Answers,
    conversation::Talks,
    dialogs::{Dialogs, Here},
    history::{Bucket, History, Weight},
    log::id_of,
    members::Members,
    messages::Messages,
    nets::Nets,
    people::Names,
    phones::Phones,
    roles::Roles,
    teams::Teams,
};

const READ_ENTRIES: usize = 256;
/// This part of the log may be read once more than needed.
const SPARE_PART: u64 = 8;

impl Engine {
    /// Updates everything derived from the log. Entries written by a newer
    /// version may not decode; they are kept and relayed, but have no effect.
    pub(crate) fn take(&mut self, entry: &Entry, event: Option<&Event>, received: u64) {
        let id = id_of(entry);
        let latest = self.latest.entry(entry.author).or_default();
        *latest = entry.timestamp.max(*latest);
        if let Some(
            event @ (Event::MachineJoined { .. }
            | Event::MachineRemoved { .. }
            | Event::MachineOf { .. }),
        ) = event
        {
            self.learn(id, entry.timestamp, event);
        }
        if entry.is_short() {
            return;
        }
        let weight = Weight {
            signed: entry.timestamp.millis,
            received,
            size: entry.body.len(),
        };
        let counts = self.members.counts(id);
        if !entry.lasting {
            match event {
                Some(event) if counts => self.keep(id, event, weight),
                None if counts => self.history.add(id, weight, Bucket::Unknown, None, &[]),
                _ => self.history.add_useless(id, weight),
            }
        }
        if let Some(event) = event.filter(|_| counts) {
            let removed = self.members.removed_at(entry.author);
            let at = removed.map_or(entry.timestamp, |at| at.min(entry.timestamp));
            self.apply(id, at, event, received);
        }
    }

    /// Notes an entry whose body will be deleted one day.
    fn keep(&mut self, id: EntryId, event: &Event, weight: Weight) {
        match event {
            Event::Message(message) => {
                let bucket = self.bucket_for(message.machine, &message.to.agent);
                let files = &message.attachments;
                self.history
                    .add(id, weight, bucket, message.reply_to, files);
            }
            Event::ClipFiles(files) => {
                self.history.add(id, weight, Bucket::Clips, None, files);
            }
            Event::ClipText(_) => self.history.add(id, weight, Bucket::Clips, None, &[]),
            // It counts towards the same agent's limit as the messages to it.
            Event::Answer(answer) => {
                let bucket = self.bucket_for(id.author, &answer.from);
                self.history.add(id, weight, bucket, Some(answer.to), &[]);
            }
            Event::Question(question) => {
                let bucket = self.bucket_for(id.author, &question.from);
                self.history.add(id, weight, bucket, None, &[]);
            }
            Event::Dialog(dialog) => {
                let bucket = self.bucket_for(id.author, &dialog.from);
                self.history.add(id, weight, bucket, None, &[]);
            }
            Event::DialogAnswer { dialog, .. } | Event::DialogClosed { dialog, .. } => {
                self.history.add_about(*dialog, id, weight);
            }
            Event::Progress { message, .. }
            | Event::Decision { message, .. }
            | Event::Reason { message, .. } => {
                self.history.add_about(*message, id, weight);
            }
            // It was carried out when it arrived.
            Event::Order { .. } => self.history.add_useless(id, weight),
            _ => {}
        }
    }

    /// An agent here is recognised by its former names too. Of those elsewhere
    /// only the name in the message is known.
    fn bucket_for(&self, machine: MachineId, agent: &Label) -> Bucket {
        let session = (machine == self.id())
            .then(|| self.agents.session_of(agent))
            .flatten();
        session.map_or_else(|| Bucket::Agent(machine, agent.clone()), Bucket::Session)
    }

    /// Notes a change of membership. If that alters which stored entries count,
    /// everything has to be derived again.
    fn learn(&mut self, id: EntryId, at: Timestamp, event: &Event) {
        // While the log is read, only what was read already can be affected.
        let held = match &self.read {
            Some(read) => read,
            None => &self.versions,
        };
        let nothing = VersionVector::default();
        let held: Vec<_> = held
            .missing_from(&nothing)
            .map(|range| (range.author, range.last))
            .collect();
        let before = (self.what_counts(&held), self.members.humans());
        if !self.members.learn(id, at, event) {
            return;
        }
        let (before, humans) = before;
        let after = self.what_counts(&held);
        // Who may do what depends on whose machine it is.
        self.outdated |= self.members.humans().iter().any(|(machine, human)| {
            humans
                .get(machine)
                .map_or_else(|| self.unsure.contains(machine), |old| old != human)
        });
        self.outdated |= before.0 != after.0 || !before.1.is_subset(&after.1);
        for machine in after.1.difference(&before.1) {
            self.messages.give_up_on(*machine);
            self.remote_agents.remove(machine);
        }
    }

    /// For each author how many held entries count, and the time after which
    /// theirs count as written then. Also the removed machines.
    #[allow(clippy::type_complexity)]
    fn what_counts(
        &self,
        held: &[(MachineId, u64)],
    ) -> (Vec<(u64, Option<Timestamp>)>, BTreeSet<MachineId>) {
        let view = |&(author, last): &(MachineId, u64)| {
            let latest = self.latest.get(&author).copied().unwrap_or_default();
            let removed = self.members.removed_at(author).filter(|at| *at < latest);
            (self.members.limit(author).min(last), removed)
        };
        let removed = self.members.removed_machines().collect();
        (held.iter().map(view).collect(), removed)
    }

    fn apply(&mut self, id: EntryId, at: Timestamp, event: &Event, received: u64) {
        let moment = (at, id.author, id.sequence);
        self.talks.learn(id, event);
        match event {
            Event::Message(message) => {
                let given_up = self.members.is_removed(message.machine);
                let is_here = message.machine == self.id();
                self.messages
                    .add(id, at, message.clone(), received, given_up, is_here);
            }
            Event::Progress { message, state } => {
                if !self.is_gone(*message) {
                    self.messages.report(id.author, *message, *state);
                }
            }
            Event::Decision { message, allow } => {
                if !self.is_gone(*message) {
                    let human = self.human_of(id.author);
                    self.messages
                        .decide(*message, human, moment, received, *allow);
                }
            }
            Event::MachineJoined { machine, name } => {
                if self.may_shape(id.author, *machine) {
                    self.members.rename(*machine, moment, name.clone());
                }
            }
            Event::MachineRenamed { machine, name } => {
                self.note_unsure(*machine);
                if self.members.same_human(id.author, *machine) {
                    self.members.rename(*machine, moment, name.clone());
                }
            }
            Event::HumanNamed { human, name } => {
                let own = self.members.human(id.author) == Some(*human);
                if own || self.members.is_owners(id.author) {
                    self.names.learn(moment, *human, name);
                }
            }
            Event::TeamChanged {
                team,
                machine,
                agent,
                member,
            } => {
                if self.may_shape(id.author, *machine) {
                    let key = (team.clone(), *machine, agent.clone());
                    self.teams.change(key, *member, moment);
                    if self.members.is_owners(id.author) {
                        self.teams.let_in(team, *machine, *member, moment);
                    }
                }
            }
            Event::Reason { message, reason } => {
                if message.author == id.author && !self.is_gone(*message) {
                    self.messages.explain(*message, id, reason);
                }
            }
            Event::Question(_) => self.messages.ask(id),
            Event::Answer(answer) => self.answers.learn(id, at, answer),
            Event::Orchestrator { machine, agent } => {
                self.note_unsure(*machine);
                if self.members.is_owners(id.author) && self.members.is_owners(*machine) {
                    self.note_orchestrator(moment, *machine, agent);
                }
            }
            Event::NetNamed { .. } | Event::NetAllowed { .. } | Event::SessionMoved { .. } => {
                if self.members.is_owners(id.author) {
                    self.nets.learn(moment, event);
                }
            }
            Event::Main { .. }
            | Event::SessionHome { .. }
            | Event::RoleAsked { .. }
            | Event::RoleAnswered { .. }
            | Event::RoleClosed { .. }
            | Event::OrchestratorWait { .. } => {
                let is_own = self.is_own_word(id.author);
                self.roles.learn(moment, event, is_own, received);
            }
            Event::Phone { .. } | Event::PhonePass { .. } => {
                let is_own = self.is_own_word(id.author);
                self.phones.learn(moment, event, is_own, received);
            }
            Event::Dialog(_) | Event::DialogAnswer { .. } | Event::DialogClosed { .. } => {
                let is_own = self.is_own_word(id.author);
                let here = Here {
                    machine: self.id(),
                    received,
                    is_reading: self.read.is_some(),
                };
                self.dialogs.learn(moment, event, is_own, here);
            }
            Event::ClipText(_)
            | Event::ClipFiles(_)
            | Event::MachineRemoved { .. }
            | Event::MachineOf { .. }
            | Event::PolicySet { .. }
            | Event::AgentDismissed { .. }
            | Event::Order { .. } => {}
        }
    }

    /// Whether a machine may say where another one belongs. The owner's may for
    /// every machine, others only for those of the same Human.
    fn may_shape(&mut self, author: MachineId, machine: MachineId) -> bool {
        self.note_unsure(machine);
        self.members.is_owners(author) || self.members.same_human(author, machine)
    }

    /// Whether the Human of this machine is behind an entry by `author`.
    fn is_own_word(&mut self, author: MachineId) -> bool {
        self.note_unsure(author);
        self.note_unsure(self.id());
        self.is_same_human(author)
    }

    /// Notes that an entry was judged without knowing whose machine it is about.
    fn note_unsure(&mut self, machine: MachineId) {
        if self.members.human(machine).is_none() {
            self.unsure.insert(machine);
        }
    }

    /// Whether a message arrived here but is no longer known. While the log is
    /// read, it may only not have been read yet.
    fn is_gone(&self, message: EntryId) -> bool {
        self.read.is_none()
            && !self.messages.is_known(message)
            && self.versions.seen(message.author) >= message.sequence
    }

    /// Derives everything again if membership changed what counts.
    pub(crate) fn refresh(&mut self, now: u64) -> Result<(), EngineError> {
        if self.outdated {
            self.flush(now)?;
            self.rebuild()?;
        }
        Ok(())
    }

    /// Derives everything from the stored log. Returns how many entries were
    /// read for it.
    pub(crate) fn rebuild(&mut self) -> Result<u64, EngineError> {
        self.members = Members::new(self.session.founder);
        self.latest.clear();
        let nothing = VersionVector::default();
        let all = self.versions.missing_from(&nothing).map(|range| range.last);
        let mut spare = all.sum::<u64>() / SPARE_PART;
        let mut total = 0;
        // Something about membership can come after an entry it applies to. The
        // next reading knows it from the start, and only one that learned
        // something new needs another.
        let result = loop {
            self.outdated = false;
            match self.scan(spare) {
                Ok(read) => {
                    total += read;
                    spare = spare.saturating_sub(read);
                    if !self.outdated {
                        break Ok(total);
                    }
                }
                Err(error) => break Err(error),
            }
        };
        self.read = None;
        result?;
        let versions = &self.versions;
        self.messages
            .forget_leftovers(|id| versions.seen(id.author) >= id.sequence);
        let members = &self.members;
        self.remote_agents.retain(|id, _| !members.is_removed(*id));
        Ok(total)
    }

    /// Reads the log from the start, and returns how many entries. If it turns
    /// out that it has to be read again, this ends at once within the first
    /// `spare` entries. Later the rest is read too, to learn all in one go.
    fn scan(&mut self, spare: u64) -> Result<u64, EngineError> {
        self.members.clear_names();
        self.teams = Teams::default();
        self.nets = Nets::default();
        self.names = Names::default();
        self.unsure.clear();
        self.orchestrator = None;
        self.roles = Roles::default();
        self.phones = Phones::default();
        self.dialogs = Dialogs::default();
        self.messages = Messages::reading();
        self.history = History::default();
        self.talks = Talks::default();
        self.answers = Answers::default();
        self.read = Some(VersionVector::default());
        let mut count = 0;
        let nothing = VersionVector::default();
        let mut left: Vec<_> = self.versions.missing_from(&nothing).collect();
        // Those who vouch for others come first.
        while let Some(index) = left
            .iter()
            .position(|range| self.members.is_vouched(range.author))
        {
            let mut range = left.swap_remove(index);
            while range.first <= range.last {
                let stored = self.store.stored(range, READ_ENTRIES)?;
                if stored.is_empty() {
                    break;
                }
                range.first += stored.len() as u64;
                for stored in stored {
                    let event = decode(&stored.entry.body).ok();
                    if let Some(read) = &mut self.read {
                        read.advance(stored.entry.author, stored.entry.sequence);
                    }
                    self.take(&stored.entry, event.as_ref(), stored.received);
                    count += 1;
                    if self.outdated && count <= spare {
                        return Ok(count);
                    }
                }
            }
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests;
