//! What the Human allowed and a machine then does itself, and the limits of what somebody
//! typed in a Claude.

use murmur_proto::{Change, EntryId, MAX_OPEN_TYPED, MAX_TYPED_AN_HOUR, Refused, TYPED_MILLIS};

use crate::{Engine, EngineError, room_log::Asked};

/// What was allowed is carried out by the machine concerned, within this time.
const CARRY_OUT_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// The requests that this machine has carried out itself. The newest ones stay.
const CARRIED: &str = "changes_carried";
const MAX_CARRIED: usize = 200;

/// Something typed counts only as a question of the machine that is to run it. Else one
/// machine could ask for what another one never saw.
pub(crate) fn is_by_its_machine(id: &EntryId, asked: &Asked) -> bool {
    match asked.change.change() {
        Some(Change::Typed { machine, .. }) => *machine == id.author,
        Some(Change::ForGuest { agent, .. }) => agent.machine == id.author,
        _ => true,
    }
}

/// Whether it was typed too long ago.
pub(crate) fn is_over(asked: &Asked, now: u64) -> bool {
    let is_typed = matches!(asked.change.change(), Some(Change::Typed { .. }));
    is_typed && now >= asked.at.saturating_add(TYPED_MILLIS)
}

impl Engine {
    /// An agent can choose in whose name it types, so all of this machine count together.
    pub(crate) fn check_flood(&self, now: u64) -> Result<(), EngineError> {
        let own = self.id();
        let asked = self.room_log.folded().asked.iter();
        let typed = asked.filter(|(id, asked)| {
            let is_typed = matches!(asked.change.change(), Some(Change::Typed { .. }));
            is_typed && id.author == own && !is_over(asked, now)
        });
        let (mut all, mut open) = (0, 0);
        for (_, asked) in typed {
            all += 1;
            open += usize::from(asked.answer.is_none());
        }
        match all >= MAX_TYPED_AN_HOUR || open >= MAX_OPEN_TYPED {
            true => Err(Refused::TypedFull.into()),
            false => Ok(()),
        }
    }

    /// What the Human allowed and this machine has to do itself: moving an agent to
    /// another room, or leaving this one. Until `note_carried`.
    pub fn granted(&self, now: u64) -> Result<Vec<(EntryId, Change)>, EngineError> {
        let own = self.id();
        let asked = self.room_log.folded().asked.iter();
        let granted = asked.filter_map(|(id, asked)| {
            let (allow, at) = asked.answer?;
            let is_due = allow && now < at.saturating_add(CARRY_OUT_MILLIS) && !is_over(asked, now);
            let change = asked.change.change().cloned().filter(|_| is_due)?;
            let is_ours = match &change {
                Change::MoveAgent { agent, .. } => agent.machine == own,
                // The others hear of it from this one.
                Change::StartModel { .. } => id.author == own,
                Change::Leave { machine } => *machine == own,
                Change::Typed { machine, .. } => *machine == own && id.author == own,
                Change::ForGuest { agent, .. } => agent.machine == own && id.author == own,
                _ => false,
            };
            is_ours.then_some((*id, change))
        });
        let mut granted: Vec<_> = granted.collect();
        if !granted.is_empty() {
            let done: Vec<EntryId> = self.load(CARRIED)?;
            granted.retain(|(id, _)| !done.contains(id));
        }
        Ok(granted)
    }

    /// Before it is done, so that it is never done twice.
    pub fn note_carried(&mut self, id: EntryId) -> Result<(), EngineError> {
        let mut done: Vec<EntryId> = self.load(CARRIED)?;
        done.push(id);
        let surplus = done.len().saturating_sub(MAX_CARRIED);
        done.drain(..surplus);
        let json = serde_json::to_vec(&done).map_err(|_| EngineError::Internal)?;
        self.set_setting(CARRIED, &json)
    }
}
