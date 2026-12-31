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

mod known;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{MachineId, Timestamp};
use murmur_proto::{EntryId, Event, Passage, decode, encode};
use serde::{Deserialize, Serialize};

use crate::{Engine, EngineError, kinds::is_lasting};

const RELEASES: &str = "releases";
/// Longer than any version of murmur.
pub(crate) const MAX_VERSION: usize = 64;
/// How much of the work of another Human's machine is kept until it counts.
const MAX_FOREIGN: u32 = 1_000;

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
    /// Which version it had before this one.
    #[serde(default)]
    before: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Releases {
    /// The version of this machine. Empty: all may work together, whatever
    /// they have.
    own: String,
    /// Which one it had before.
    before: String,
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
    /// What must still be there once it counts. An old clip need not.
    needed: BTreeSet<EntryId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    Same,
    /// It has not said it yet.
    Unknown,
    Other,
}

impl Releases {
    /// Whether an entry waits, so that it must not be deleted yet.
    pub(crate) fn is_needed(&self, id: EntryId) -> bool {
        self.held.needed.contains(&id)
    }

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

/// What an entry says, also if it was written to wait for a version. An answer comes
/// without what it was for, which `Engine` has checked.
pub fn read_event(body: &[u8]) -> Option<Event> {
    let event = decode(body).ok()?;
    Some(match inside(&event).unwrap_or(event) {
        Event::Settled(settled) => settled.plain(),
        event => event,
    })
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
        self.releases.before = before;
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
        let before = releases.heard(machine).map(|known| known.version.clone());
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
            before: before.unwrap_or_default(),
        });
        if releases.since == 0 {
            releases.since = now;
        }
        // Some of its entries count from now on, or no longer.
        self.outdated |= from < seen;
        self.keep_releases()
    }

    /// The form in which an event is written. Whoever has the same version reads
    /// it at once in either.
    pub(crate) fn written(&self, event: &Event) -> Result<Option<Event>, EngineError> {
        if event.passage() != Passage::Waits || self.releases.own.is_empty() {
            return Ok(None);
        }
        let is_sure = match event {
            Event::Message(message) | Event::ToSubagent { message, .. } => {
                self.is_sure_of(message.machine)
            }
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
        // Another Human's machine must not fill the disk of this one.
        let is_own = self.is_same_human(id.author);
        let held = &mut self.releases.held;
        let count = held.count.entry(id.author).or_default();
        *count += 1;
        // Without one act, a task would be another one here for ever.
        let is_task = matches!(event, Event::Task(_)) && *count <= MAX_FOREIGN;
        if matches!(event, Event::ClipText(_) | Event::ClipFiles(_)) {
            held.clip = held.clip.max(Some((at, id.author)));
        } else if is_own || is_task {
            held.needed.insert(id);
        }
    }

    /// Whether a message that arrived here may go on to its agent. One by a
    /// machine that left never would otherwise.
    pub(crate) fn may_route(&self, author: MachineId) -> bool {
        // This machine never hears its own version.
        author == self.id()
            || self.releases.standing(author) == Standing::Same
            || !self.members.contains(author)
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
