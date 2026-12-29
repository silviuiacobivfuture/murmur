//! Which version of murmur the other machines have, and what that means for their
//! entries and for those written here. Machines with different versions do no
//! work together.
//!
//! The log has no gaps, so entries always pass. Work written here while some
//! machine may have another version is wrapped in `Event::Later`, which an older
//! one keeps without effect until it was updated. Work by a machine that has
//! another version is kept here, and counts once both have the same one. So every
//! message is delivered once, and each author's in order.
//!
//! Which of two versions is newer does not matter here. A machine that went back
//! is waited for as one that did not follow yet.

use std::collections::BTreeMap;

use murmur_core::{MachineId, Timestamp};
use murmur_proto::{Delivery, EntryId, Event, Passage, decode, encode};
use serde::{Deserialize, Serialize};

use crate::{Engine, EngineError, kinds::is_lasting};

const RELEASES: &str = "releases";
/// Longer than any version of murmur.
pub(crate) const MAX_VERSION: usize = 64;

/// What this machine heard from another one itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Heard {
    machine: MachineId,
    /// Empty for one that never says, which means 0.1.1 or older.
    version: String,
    /// While it has another version: up to which of its entries all count. It
    /// wrote those when the versions were the same.
    from: u64,
    /// When the versions became the same.
    #[serde(default)]
    agreed: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Releases {
    /// The version of this machine. Empty: all may work together, whatever
    /// they have.
    own: String,
    /// When this machine first ran with it. 0 until it knows the time.
    since: u64,
    heard: Vec<Heard>,
    /// What others say in their entries, until they are heard themselves.
    #[serde(skip)]
    said: BTreeMap<MachineId, String>,
    /// Before which entry one began to send its own, without having said its
    /// version yet.
    #[serde(skip)]
    began: BTreeMap<MachineId, u64>,
    #[serde(skip)]
    held: Held,
}

/// Work that does not count yet.
#[derive(Debug, Default)]
struct Held {
    count: BTreeMap<MachineId, u32>,
    /// The latest clip.
    clip: Option<(Timestamp, MachineId)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    Same,
    /// It has not said it yet.
    Unknown,
    Other,
}

impl Releases {
    fn heard(&self, machine: MachineId) -> Option<&Heard> {
        self.heard.iter().find(|heard| heard.machine == machine)
    }

    fn compare(&self, version: Option<&str>) -> Standing {
        match version {
            _ if self.own.is_empty() => Standing::Same,
            None => Standing::Unknown,
            Some(version) if version == self.own => Standing::Same,
            Some(_) => Standing::Other,
        }
    }

    fn standing(&self, machine: MachineId) -> Standing {
        let heard = self.heard(machine).map(|heard| &heard.version);
        let version = heard.or_else(|| self.said.get(&machine));
        self.compare(version.map(String::as_str))
    }

    /// Forgets what is derived from the log.
    pub(crate) fn begin(&mut self) {
        self.held = Held::default();
        self.said.clear();
    }
}

/// What is in an entry that waits for a version. Only work can wait, and never
/// inside of something else that waits.
pub(crate) fn inside(event: &Event) -> Option<Event> {
    let Event::Later { event, .. } = event else {
        return None;
    };
    let event = decode(event).ok()?;
    (!is_lasting(&event) && event.passage() == Passage::Waits).then_some(event)
}

/// What an entry says, also if it was written to wait for a version.
pub(crate) fn read(body: &[u8]) -> Option<Event> {
    let event = decode(body).ok()?;
    Some(inside(&event).unwrap_or(event))
}

/// Also shown before it counts, so that the Human sees what waits.
fn is_shown(event: &Event) -> bool {
    matches!(event, Event::Message(_) | Event::Reason { .. })
}

impl Engine {
    /// Says which version this machine has. From then on it works only with
    /// machines that have the same.
    pub(crate) fn begin_release(&mut self, version: &str) -> Result<(), EngineError> {
        self.releases = self.load(RELEASES)?;
        if self.releases.own == version {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.releases.own, version.to_owned());
        self.releases.since = 0;
        for heard in &mut self.releases.heard {
            if heard.version == before {
                heard.from = self.versions.seen(heard.machine);
            }
        }
        let json = self.releases_json()?;
        self.set_setting(RELEASES, &json)
    }

    pub(crate) fn load_releases(&mut self) -> Result<(), EngineError> {
        if !self.releases.own.is_empty() {
            let began = std::mem::take(&mut self.releases.began);
            self.releases = self.load(RELEASES)?;
            self.releases.began = began;
        }
        Ok(())
    }

    fn releases_json(&self) -> Result<Vec<u8>, EngineError> {
        serde_json::to_vec(&self.releases).map_err(|_| EngineError::Internal)
    }

    /// To be stored with the current operation, once.
    fn keep_releases(&mut self) -> Result<(), EngineError> {
        let json = self.releases_json()?;
        let settings = &mut self.pending.settings;
        settings.retain(|(name, _)| *name != RELEASES);
        settings.push((RELEASES, json));
        Ok(())
    }

    /// Notes which version another machine says it has, `None` if it is too old
    /// to say so. Returns whether that is new. What waited because of the
    /// versions is handed over at once.
    pub fn heard_version(
        &mut self,
        machine: MachineId,
        version: Option<&str>,
        now: u64,
    ) -> Result<bool, EngineError> {
        let version = version.unwrap_or_default();
        if !self.is_news(machine, version) {
            return Ok(false);
        }
        self.transact(now, |engine| {
            engine.change_version(machine, version, now)?;
            engine.route_arrivals(now)?;
            Ok(true)
        })
    }

    fn is_news(&self, machine: MachineId, version: &str) -> bool {
        let known = self.releases.heard(machine);
        !self.releases.own.is_empty()
            && machine != self.id()
            && version.len() <= MAX_VERSION
            && known.is_none_or(|known| known.version != version)
    }

    fn change_version(
        &mut self,
        machine: MachineId,
        version: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let releases = &mut self.releases;
        let seen = self.versions.seen(machine);
        let began = releases.began.remove(&machine).unwrap_or(seen);
        let from = match releases.heard(machine) {
            None => began,
            Some(known) if known.version == releases.own => seen,
            Some(known) => known.from,
        };
        let is_same = version == releases.own;
        // Those of machines that left are of no use.
        let members = &self.members;
        releases
            .heard
            .retain(|heard| heard.machine != machine && !members.is_removed(heard.machine));
        releases.heard.push(Heard {
            machine,
            version: version.to_owned(),
            from,
            agreed: if is_same { now } else { 0 },
        });
        if releases.since == 0 {
            releases.since = now;
        }
        // Some of its entries count from now on, or no longer.
        self.outdated |= from < seen;
        self.keep_releases()
    }

    /// What another machine said last. Empty if it is too old to say, `None` if
    /// it was not heard yet.
    pub fn version_of(&self, machine: MachineId) -> Option<&str> {
        let heard = self.releases.heard(machine)?;
        Some(&heard.version)
    }

    /// Whether another machine is known to have another version than this one.
    pub fn has_other_version(&self, machine: MachineId) -> bool {
        machine != self.id() && self.releases.standing(machine) == Standing::Other
    }

    /// Whether this machine heard itself that the other one has its version.
    fn is_sure_of(&self, machine: MachineId) -> bool {
        let heard = self.releases.heard(machine);
        let version = heard.map(|heard| heard.version.as_str());
        machine == self.id() || self.releases.compare(version) == Standing::Same
    }

    /// Since when a machine is known to have this version, if it is.
    pub(crate) fn agreed_at(&self, machine: MachineId) -> Option<u64> {
        let heard = self.releases.heard(machine)?;
        (heard.version == self.releases.own).then_some(heard.agreed)
    }

    /// How much waits until this and the other machine have the same version, on
    /// its way to it or from it.
    pub fn waiting_for_version(&self, machine: MachineId) -> u32 {
        if !self.has_other_version(machine) {
            return 0;
        }
        let messages = self.messages.open().filter(|(id, message, state)| {
            *state == Delivery::Queued
                && (message.machine == machine
                    || (id.author == machine && message.machine == self.id()))
        });
        let held = self.releases.held.count.get(&machine).copied();
        let messages = u32::try_from(messages.count()).unwrap_or(u32::MAX);
        messages.saturating_add(held.unwrap_or(0))
    }

    /// The latest clip by a machine with another version. It cannot be pasted
    /// here yet.
    pub fn held_clip(&self) -> Option<(Timestamp, MachineId)> {
        self.releases.held.clip
    }

    /// The form in which an event is written. Whoever has the same version reads
    /// it at once in either.
    pub(crate) fn written(&self, event: &Event) -> Result<Option<Event>, EngineError> {
        if event.passage() != Passage::Waits || self.releases.own.is_empty() {
            return Ok(None);
        }
        let is_sure = match event {
            Event::Message(message) => self.is_sure_of(message.machine),
            _ => self.members.iter().all(|machine| self.is_sure_of(machine)),
        };
        if is_sure {
            return Ok(None);
        }
        Ok(Some(Event::Later {
            since: self.releases.own.clone(),
            event: encode(event).map_err(|_| EngineError::Internal)?,
        }))
    }

    /// Notes what a new entry says about the version of its author, before it is
    /// taken. It can arrive before the author itself says so.
    pub(crate) fn note_release(
        &mut self,
        author: MachineId,
        event: Option<&Event>,
        now: u64,
    ) -> Result<(), EngineError> {
        match event {
            Some(Event::Later { since, .. }) if self.is_news(author, since) => {
                self.change_version(author, since, now)
            }
            _ => Ok(()),
        }
    }

    /// As `note_release`, for entries that are read again. What the machine said
    /// itself since then is better.
    pub(crate) fn recall_release(&mut self, author: MachineId, since: &str) {
        if self.is_news(author, since) {
            self.releases.said.insert(author, since.to_owned());
        }
    }

    /// Notes that a machine sends entries of its own. It says its version just
    /// after that.
    pub(crate) fn note_sender(&mut self, author: MachineId) {
        if self.releases.heard(author).is_none() {
            let seen = self.versions.seen(author);
            self.releases.began.entry(author).or_insert(seen);
        }
    }

    /// Whether an entry is kept without effect, because its author has another
    /// version. Messages are shown all the same, and wait in `route_arrivals`.
    pub(crate) fn is_held(&self, id: EntryId, event: &Event) -> bool {
        event.passage() != Passage::Passes
            && !is_shown(event)
            && self.members.contains(id.author)
            && self.has_other_version(id.author)
            && self
                .releases
                .heard(id.author)
                .is_some_and(|heard| id.sequence > heard.from)
    }

    pub(crate) fn hold(&mut self, id: EntryId, at: Timestamp, event: &Event) {
        let held = &mut self.releases.held;
        *held.count.entry(id.author).or_default() += 1;
        if matches!(event, Event::ClipText(_) | Event::ClipFiles(_)) {
            held.clip = held.clip.max(Some((at, id.author)));
        }
    }

    /// Whether a message that arrived here may go on to its agent. One by a
    /// machine that left never would otherwise.
    pub(crate) fn may_route(&self, author: MachineId) -> bool {
        self.releases.standing(author) == Standing::Same || !self.members.contains(author)
    }

    /// Whether another machine may tell this one to do something that needs the
    /// same version.
    pub(crate) fn may_order(&self, event: &Event, author: MachineId) -> bool {
        event.passage() == Passage::Passes || self.releases.standing(author) == Standing::Same
    }

    /// From when on the time counts in which a message has to be delivered.
    /// `None` while it waits for a version, however long that takes.
    pub(crate) fn delivers_since(&self, id: EntryId, receiver: MachineId) -> Option<u64> {
        let other = if id.author == self.id() {
            receiver
        } else {
            id.author
        };
        if self.has_other_version(other) && self.members.contains(other) {
            return None;
        }
        let agreed = self.releases.heard(other).map_or(0, |heard| heard.agreed);
        Some(agreed.max(self.releases.since))
    }

    /// Notes when this machine was first seen with its version.
    pub(crate) fn date_release(&mut self, now: u64) -> Result<(), EngineError> {
        if self.releases.since == 0 && !self.releases.own.is_empty() {
            self.releases.since = now;
            self.keep_releases()?;
        }
        Ok(())
    }
}
