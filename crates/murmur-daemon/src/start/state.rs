//! What is known about the Claude that is being started here.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Mutex,
};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{EntryId, Failure, RoleFacts, Start};
use tokio::{sync::Notify, time::Instant};

use super::{asleep, claude, watch};
use crate::{
    DaemonError,
    hub::{lock, now},
};

/// The Claude that is being started here, if there is one. In `Fleet`, since
/// orders from other machines arrive without a `House`. This machine has another
/// ID in each session, so that ID also names the session.
#[derive(Default)]
pub(crate) struct State {
    pub(super) attempt: Mutex<Option<Attempt>>,
    pub(super) wanted: Mutex<Vec<Wanted>>,
    /// Something above changed, or a Claude may sleep.
    pub(super) look: Notify,
    pub(super) allowed: Mutex<bool>,
    /// The sessions whose PIN was shown for allowing it, and when, while others are
    /// missing.
    pub(super) agreed: Mutex<BTreeMap<MachineId, Instant>>,
    pub(super) folders: Mutex<BTreeMap<MachineId, Vec<String>>>,
    pub(super) seen: Mutex<BTreeMap<MachineId, watch::Seen>>,
    pub(super) care: Mutex<HashMap<String, asleep::Care>>,
}

pub(super) struct Attempt {
    pub(super) machine: MachineId,
    pub(super) replaces: Option<EntryId>,
    pub(super) stage: Stage,
}

pub(super) enum Stage {
    /// Since when, in Unix milliseconds. Whoever shows the key is the new one.
    Running {
        since: u64,
        key: String,
        folder: PathBuf,
    },
    /// The one with this key leads.
    Reported(String),
    Failed(Failure),
}

pub(super) struct Wanted {
    pub(super) machine: MachineId,
    pub(super) folder: Option<String>,
    pub(super) replaces: Option<EntryId>,
}

impl State {
    /// What this machine tells about starting an orchestrator for this session.
    pub(crate) fn describe(&self, engine: &Engine, facts: &mut RoleFacts) {
        facts.start_allowed = *lock(&self.allowed);
        facts.asks_permission = facts.start_allowed;
        facts.folders = lock(&self.folders)
            .get(&engine.id())
            .cloned()
            .unwrap_or_default();
        let attempt = lock(&self.attempt);
        let chosen = engine.lead().map(|lead| lead.chosen);
        facts.start = attempt.as_ref().and_then(|attempt| match &attempt.stage {
            _ if attempt.machine != engine.id() => None,
            Stage::Running { since, .. } => Some(Start::Running(*since)),
            // Of no interest once somebody else was chosen.
            Stage::Failed(failure) if attempt.replaces == chosen => {
                Some(Start::Failed(failure.clone()))
            }
            Stage::Failed(_) | Stage::Reported(_) => None,
        });
    }

    pub(super) fn is_running(&self) -> bool {
        is_running(lock(&self.attempt).as_ref())
    }

    /// Takes the only place there is. `None` if it is taken.
    pub(super) fn claim(
        &self,
        wanted: &Wanted,
        folder: &Path,
    ) -> Result<Option<String>, DaemonError> {
        let key = claude::letters::<16>()?;
        let mut attempt = lock(&self.attempt);
        if is_running(attempt.as_ref()) {
            return Ok(None);
        }
        *attempt = Some(Attempt {
            machine: wanted.machine,
            replaces: wanted.replaces,
            stage: Stage::Running {
                since: now(),
                key: key.clone(),
                folder: folder.to_owned(),
            },
        });
        Ok(Some(key))
    }

    /// Whether the one with this key may still report in.
    pub(super) fn waits_for(&self, key: &str) -> bool {
        let attempt = lock(&self.attempt);
        attempt.as_ref().is_some_and(
            |attempt| matches!(&attempt.stage, Stage::Running { key: own, .. } if own == key),
        )
    }

    pub(super) fn has_reported(&self, key: &str) -> bool {
        let attempt = lock(&self.attempt);
        attempt
            .as_ref()
            .is_some_and(|attempt| matches!(&attempt.stage, Stage::Reported(own) if own == key))
    }

    /// Ends the attempt with this key, unless the new one has reported in.
    pub(super) fn fail(&self, key: &str, error: &DaemonError) -> bool {
        let mut attempt = lock(&self.attempt);
        let Some(Attempt { stage, .. }) = attempt.as_mut() else {
            return false;
        };
        let is_it = matches!(stage, Stage::Running { key: own, .. } if own == key);
        if is_it {
            *stage = Stage::Failed(Failure::from(error));
        }
        is_it
    }

    /// Why nothing was started, unless something is.
    pub(super) fn refuse(&self, wanted: &Wanted, error: &DaemonError) {
        let mut attempt = lock(&self.attempt);
        if is_running(attempt.as_ref()) {
            return;
        }
        *attempt = Some(Attempt {
            machine: wanted.machine,
            replaces: wanted.replaces,
            stage: Stage::Failed(Failure::from(error)),
        });
    }
}

fn is_running(attempt: Option<&Attempt>) -> bool {
    attempt.is_some_and(|attempt| matches!(attempt.stage, Stage::Running { .. }))
}
