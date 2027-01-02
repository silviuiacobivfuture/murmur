//! Owns the log and everything derived from it.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Policy, Timestamp, VersionVector};
use murmur_net::MachineKey;
use murmur_proto::{AgentInfo, Attachment, EntryId, Event, Item, Order, READS, Reason};
use murmur_store::{Shown, Store};
use serde::de::DeserializeOwned;

use crate::{
    EngineError, Retention,
    agents::Agents,
    answers::Answers,
    arrange::Arranged,
    board::Board,
    bound::Bound,
    chats::Chats,
    contexts::Contexts,
    conversation::Talks,
    dialogs::Dialogs,
    history::History,
    index::Index,
    knock::Knocks,
    leads::Leads,
    lend::Lends,
    log::Pending,
    log::id_of,
    members::Members,
    messages::Messages,
    nets::Nets,
    people::Names,
    phones::Phones,
    roles::Roles,
    room_log::RoomLog,
    router::Router,
    share::Shares,
    steer::Chosen,
    time::Time,
    versions::{Releases, read_event},
};

pub(crate) const AGENTS: &str = "agents";
pub(crate) const RETENTION: &str = "retention";
pub(crate) const MARKS: &str = "read_answers";
pub const MAX_TEXT: usize = 512 * 1024;
/// Files in one message or clip.
pub const MAX_FILES: usize = 256;

/// What a machine needs to know to take part in a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomId {
    pub id: [u8; 16],
    pub founder: MachineId,
}

pub struct Engine {
    pub(crate) store: Store,
    pub(crate) key: MachineKey,
    pub(crate) room: RoomId,
    pub(crate) time: Time,
    pub(crate) versions: VersionVector,
    /// The latest time each author signed.
    pub(crate) latest: BTreeMap<MachineId, Timestamp>,
    pub(crate) members: Members,
    pub(crate) agents: Agents,
    pub(crate) room_log: RoomLog,
    pub(crate) nets: Nets,
    pub(crate) names: Names,
    pub(crate) lead: Option<Chosen>,
    pub(crate) leads: Leads,
    pub(crate) router: Router,
    pub(crate) roles: Roles,
    pub(crate) phones: Phones,
    pub(crate) dialogs: Dialogs,
    pub(crate) remote_agents: BTreeMap<MachineId, Vec<AgentInfo>>,
    /// For their agents without a policy of their own, as they say.
    pub(crate) remote_policies: BTreeMap<MachineId, Option<Policy>>,
    pub(crate) messages: Messages,
    pub(crate) history: History,
    pub(crate) talks: Talks,
    pub(crate) index: Index,
    pub(crate) answers: Answers,
    pub(crate) arranged: Arranged,
    pub(crate) shares: Shares,
    pub(crate) chats: Chats,
    pub(crate) lends: Lends,
    pub(crate) knocks: Knocks,
    pub(crate) templates: crate::templates::Templates,
    pub(crate) contexts: Contexts,
    pub(crate) board: Board,
    pub(crate) bound: Bound,
    /// See `answers`. Those of other machines can name answers that did not
    /// arrive here yet.
    pub(crate) marks: Vec<EntryId>,
    /// What other machines want this one to do, for the daemon.
    pub(crate) orders: Vec<(EntryId, Order)>,
    pub(crate) releases: Releases,
    /// See `take_freed_names`.
    pub(crate) freed: Vec<(Label, Label)>,
    pub(crate) retention: Retention,
    pub(crate) pending: Pending,
    /// An operation is running and will store `pending` when it ends.
    pub(crate) writing: bool,
    /// Membership changed what counts, so everything must be derived again.
    pub(crate) outdated: bool,
    /// Machines that entries were about before it was known whose they are.
    pub(crate) unsure: BTreeSet<MachineId>,
    /// While the log is being read from the start: how far that is.
    pub(crate) read: Option<VersionVector>,
    /// Storing failed, and what is in memory may differ from the disk.
    pub(crate) broken: bool,
    /// The disk was full when this machine wanted to finish earlier work.
    pub(crate) unrecovered: bool,
}

impl Engine {
    /// Rebuilds all state from the log. Without a version, this machine works with
    /// all others, whatever they have.
    pub fn open(store: Store, key: MachineKey, room: RoomId) -> Result<Self, EngineError> {
        Self::open_as(store, key, room, None)
    }

    /// As `open`, for a machine with this version of murmur. See `versions`.
    pub fn open_as(
        store: Store,
        key: MachineKey,
        room: RoomId,
        version: Option<&str>,
    ) -> Result<Self, EngineError> {
        let versions = store.versions()?;
        let mut agents: Agents = load(&store, AGENTS)?;
        agents.settle_hues();
        let retention = load(&store, RETENTION)?;
        // Damage here only shows answers again.
        let marks = load(&store, MARKS).unwrap_or_default();
        let time = Time::resume(store.newest()?.unwrap_or_default());
        let mut engine = Self {
            store,
            key,
            room,
            time,
            versions,
            latest: BTreeMap::new(),
            members: Members::new(room.founder),
            agents,
            room_log: RoomLog::default(),
            nets: Nets::default(),
            names: Names::default(),
            lead: None,
            leads: Leads::default(),
            router: Router::default(),
            roles: Roles::default(),
            phones: Phones::default(),
            dialogs: Dialogs::default(),
            remote_agents: BTreeMap::new(),
            remote_policies: BTreeMap::new(),
            messages: Messages::default(),
            history: History::default(),
            talks: Talks::default(),
            index: Index::default(),
            answers: Answers::default(),
            arranged: Arranged::default(),
            shares: Shares::default(),
            chats: Chats::default(),
            lends: Lends::default(),
            knocks: Knocks::default(),
            templates: crate::templates::Templates::default(),
            contexts: Contexts::default(),
            board: Board::default(),
            bound: Bound::default(),
            marks,
            orders: Vec::new(),
            releases: Releases::default(),
            freed: Vec::new(),
            retention,
            pending: Pending::default(),
            writing: false,
            outdated: false,
            unsure: BTreeSet::new(),
            read: None,
            broken: false,
            unrecovered: false,
        };
        if let Some(version) = version {
            engine.begin_release(version)?;
        }
        engine.rebuild()?;
        // A full disk must not keep the daemon from starting.
        engine.unrecovered = engine.recover().is_err();
        Ok(engine)
    }

    /// Creates the first log entry of a new room.
    pub fn found(&mut self, name: Label, now: u64) -> Result<(), EngineError> {
        let machine = self.id();
        self.record(Event::MachineJoined { machine, name }, now)?;
        Ok(())
    }

    pub fn id(&self) -> MachineId {
        self.key.id()
    }

    pub fn room(&self) -> &RoomId {
        &self.room
    }

    pub fn versions(&self) -> &VersionVector {
        &self.versions
    }

    pub fn is_member(&self, machine: MachineId) -> bool {
        self.members.contains(machine)
    }

    pub fn machines(&self) -> Vec<(MachineId, Label)> {
        self.members
            .iter()
            .filter_map(|id| Some((id, self.members.name(id)?)))
            .collect()
    }

    /// Enrols a machine that has proved it knows the password. It belongs to the
    /// same Human as this one.
    pub fn admit(&mut self, machine: MachineId, name: Label, now: u64) -> Result<(), EngineError> {
        if !self.members.contains(machine) {
            self.record(Event::MachineJoined { machine, name }, now)?;
            // Whoever knows the password registers it for the room's net.
            // Only the owner's machines decide about nets.
            let is_guest = self.human_of(self.id()).is_some();
            if let Some(net) = self.room_net().cloned().filter(|_| !is_guest) {
                self.register(net, machine, true, now)?;
            }
        }
        Ok(())
    }

    pub fn remove(&mut self, name: &Label, now: u64) -> Result<MachineId, EngineError> {
        let machine = self
            .members
            .find(name)
            .ok_or_else(|| EngineError::UnknownMachine(name.clone()))?;
        if machine == self.id() {
            return Err(EngineError::LastMachine);
        }
        if !self.is_owners() {
            self.require_same_human(machine)?;
        }
        let last = self.versions.seen(machine);
        self.transact(now, |engine| {
            engine.record(Event::MachineRemoved { machine, last }, now)?;
            // Its messages no longer wait for it to be updated.
            engine.route_arrivals(now)?;
            Ok(machine)
        })
    }

    /// Announces that this machine is leaving.
    pub fn leave(&mut self, now: u64) -> Result<(), EngineError> {
        let machine = self.id();
        let last = self.versions.seen(machine) + 1;
        self.record(Event::MachineRemoved { machine, last }, now)?;
        Ok(())
    }

    pub fn setting(&self, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        Ok(self.store.setting(name)?.map(|value| value.to_vec()))
    }

    pub fn set_setting(&self, name: &str, value: &[u8]) -> Result<(), EngineError> {
        Ok(self.store.set_setting(name, value)?)
    }

    /// Puts something on the shared clipboard.
    pub fn copy_text(&mut self, text: String, now: u64) -> Result<EntryId, EngineError> {
        if text.len() > MAX_TEXT {
            return Err(EngineError::TextTooLong(text.len()));
        }
        self.require_space()?;
        self.record(Event::ClipText(text), now)
    }

    pub fn copy_files(&mut self, files: Vec<Attachment>, now: u64) -> Result<EntryId, EngineError> {
        if files.len() > MAX_FILES {
            return Err(EngineError::TooManyFiles(files.len()));
        }
        self.require_space()?;
        self.record(Event::ClipFiles(files), now)
    }

    /// Newest first. Continue a page with the time of its last item.
    pub fn history(
        &self,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<Item>, EngineError> {
        self.history_for(READS, None, before, limit)
    }

    /// One entry, if it is still kept.
    pub fn entry(&self, id: EntryId) -> Result<Option<Item>, EngineError> {
        let stored = self.store.shown(id.author, id.sequence)?;
        Ok(stored.and_then(|shown| self.item(&shown)))
    }

    pub(crate) fn load<T: DeserializeOwned + Default>(&self, name: &str) -> Result<T, EngineError> {
        load(&self.store, name)
    }

    pub(crate) fn save_agents(&mut self) -> Result<(), EngineError> {
        let json = serde_json::to_vec(&self.agents).map_err(|_| EngineError::Internal)?;
        self.pending.settings.push((AGENTS, json));
        Ok(())
    }

    pub(crate) fn item(&self, shown: &Shown) -> Option<Item> {
        let id = id_of(&shown.entry);
        if !self.members.counts(id) {
            return None;
        }
        let event = read_event(&shown.entry.body)?;
        if self.is_held(id, &event) {
            return None;
        }
        // The first is shown with its message, the others are of use to nobody.
        if matches!(
            event,
            Event::Reason { .. }
                | Event::TakenBack { .. }
                | Event::PhonePass { .. }
                | Event::ConversationRemoved { .. }
                | Event::UpdateAnswered { .. }
                | Event::AgentNamed { .. }
                | Event::LeadNotes(_)
                | Event::RouterSet(_)
                | Event::Task(_)
                | Event::Context(_)
                | Event::Altered(_)
                | Event::Shared { .. }
                | Event::GuestDid { .. }
                // Agents read the history too. See `chats`.
                | Event::Personal { .. }
                | Event::Bond { .. }
                | Event::Later { .. }
        ) {
            return None;
        }
        Some(Item {
            id,
            machine: self.members.name(id.author)?,
            timestamp: shown.at,
            event: self.with_current_names(event),
            state: self.messages.state(id),
            reason: self.reason_for(id),
            other_human: self.is_foreign(id.author).then(|| {
                let name = self.human_name(self.human_of(id.author));
                name.map_or("another Human".into(), Into::into)
            }),
            by_murmur: false,
            taken_back: self.messages.is_taken_back(id),
            by_guest: self.guest_author(id),
        })
    }

    /// Why a message was sent, if its sender said so.
    pub(crate) fn reason_for(&self, message: EntryId) -> Option<Reason> {
        let known = self.messages.reason(message)?;
        let stored = self.store.shown(known.entry.author, known.entry.sequence);
        match read_event(&stored.ok()??.entry.body)? {
            Event::Reason { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// Shows the receiving machine under its present name.
    fn with_current_names(&self, mut event: Event) -> Event {
        if let Event::Message(message) | Event::ToSubagent { message, .. } = &mut event
            && let Some(name) = self.members.name(message.machine)
        {
            message.to.machine = name;
        }
        event
    }
}

/// Reads a setting that is kept as JSON.
fn load<T: DeserializeOwned + Default>(store: &Store, name: &str) -> Result<T, EngineError> {
    match store.setting(name)? {
        Some(json) => serde_json::from_slice(&json).map_err(|_| EngineError::Internal),
        None => Ok(T::default()),
    }
}
