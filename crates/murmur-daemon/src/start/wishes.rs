//! Somebody asks for an agent on this machine: another Human in the room, or an
//! agent. Nothing starts without the yes of the owner, who also says where. Whoever
//! asked learns the answer, and nothing else.

use std::time::Duration;

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{AskedFor, MAX_WHY, StartInfo, StartStep, StartWish, Starts, WishAnswer};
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
    answer: Option<WishAnswer>,
    /// When it was made, or answered.
    at: Instant,
}

impl Wish {
    fn is_kept(&self) -> bool {
        self.at.elapsed() < LASTS
    }

    fn is_open(&self) -> bool {
        self.is_kept() && self.answer.is_none()
    }

    pub(super) fn info(&self, machine: MachineId) -> Option<StartInfo> {
        let is_open = self.is_open() && self.machine == machine;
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
        wishes.retain(Wish::is_kept);
        let of_asker = wishes
            .iter()
            .filter(|one| one.is_open() && one.asker == asker);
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
            answer: None,
            at: Instant::now(),
        });
        Ok(id)
    }

    /// It stays for a while, so that whoever asked learns the answer.
    pub(super) fn end_wish(
        &self,
        machine: MachineId,
        id: &str,
        answer: WishAnswer,
    ) -> Result<(), StartError> {
        let mut wishes = lock(&self.wishes);
        let is_it = |one: &Wish| one.is_open() && one.machine == machine && one.id == id;
        let Some(place) = wishes.iter().position(is_it) else {
            return Err(StartError::WishUnknown);
        };
        let mut one = wishes.remove(place);
        (one.answer, one.at) = (Some(answer), Instant::now());
        // Only the newest answers for each, since they can ask again at once.
        let answered = |old: &Wish| old.answer.is_some() && old.asker == one.asker;
        while wishes.iter().filter(|old| answered(old)).count() >= MOST {
            match wishes.iter().position(&answered) {
                Some(oldest) => _ = wishes.remove(oldest),
                None => break,
            }
        }
        wishes.push(one);
        Ok(())
    }

    /// What another Human learns: what they asked for from any of their machines, and
    /// what the owner said. `None` if there is nothing.
    pub(crate) fn asked_by(&self, engine: &Engine, peer: MachineId) -> Option<Starts> {
        let human = engine.human_of(peer)?;
        let wishes = lock(&self.wishes);
        let theirs = wishes.iter().filter(|one| {
            one.is_kept() && one.machine == engine.id() && engine.human_of(one.asker) == Some(human)
        });
        let asked_for: Vec<_> = theirs
            .map(|one| AskedFor {
                id: one.id.clone(),
                name: one.name.clone(),
                since: one.since,
                answer: one.answer,
            })
            .collect();
        (!asked_for.is_empty()).then(|| Starts {
            asked_for,
            ..Starts::default()
        })
    }
}
