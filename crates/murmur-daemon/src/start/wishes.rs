//! Somebody asks for an agent on this machine: another Human in the room, or an
//! agent. Nothing starts without the yes of the owner, who also says where.

use std::time::Duration;

use murmur_core::{Label, MachineId};
use murmur_proto::{MAX_WHY, StartInfo, StartStep, StartWish};
use tokio::time::Instant;

use super::{State, claude};
use crate::{
    DaemonError, StartError,
    hub::{lock, now},
};

const LASTS: Duration = Duration::from_secs(24 * 60 * 60);
/// Of one machine.
const MOST: usize = 3;

pub(crate) struct Wish {
    id: String,
    /// Whose room it is, by the key of this machine there.
    machine: MachineId,
    /// The machine that asked.
    asker: MachineId,
    name: Option<Label>,
    by: String,
    why: String,
    since: u64,
    at: Instant,
}

impl Wish {
    pub(super) fn info(&self, machine: MachineId) -> Option<StartInfo> {
        let is_open = self.machine == machine && self.at.elapsed() < LASTS;
        is_open.then(|| StartInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            lead: false,
            window: true,
            folder: String::new(),
            step: StartStep::Wished,
            since: self.since,
            failure: None,
            hint: None,
            wish: Some(StartWish {
                by: self.by.clone(),
                why: self.why.clone(),
            }),
        })
    }
}

impl State {
    pub(super) fn wish(
        &self,
        (machine, asker): (MachineId, MachineId),
        name: Option<Label>,
        by: String,
        why: &str,
    ) -> Result<String, DaemonError> {
        let id = claude::letters::<4>()?;
        let mut wishes = lock(&self.wishes);
        wishes.retain(|one| one.at.elapsed() < LASTS);
        let of_asker = wishes.iter().filter(|one| one.asker == asker);
        if of_asker.count() >= MOST {
            return Err(StartError::WishLimit.into());
        }
        // The owner must see what they allow.
        let is_shown = |c: &char| !c.is_control() && !murmur_core::is_hidden(*c);
        wishes.push(Wish {
            id: id.clone(),
            machine,
            asker,
            name,
            by,
            why: why.chars().filter(is_shown).take(MAX_WHY).collect(),
            since: now(),
            at: Instant::now(),
        });
        Ok(id)
    }

    pub(super) fn end_wish(&self, machine: MachineId, id: &str) -> Result<(), StartError> {
        let mut wishes = lock(&self.wishes);
        let before = wishes.len();
        wishes.retain(|one| one.at.elapsed() < LASTS && !(one.machine == machine && one.id == id));
        match wishes.len() < before {
            true => Ok(()),
            false => Err(StartError::WishUnknown),
        }
    }
}
