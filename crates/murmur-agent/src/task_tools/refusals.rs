//! Remembers which texts were refused, so that `sure` is an answer to a reason.

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Mutex, MutexGuard, PoisonError},
};

use murmur_client::ClientError;
use murmur_proto::Language;

use crate::{AgentError, form::Fault};

/// Texts that were refused in this Claude. `sure` helps only with one of these,
/// or agents would say it from the start and never read why.
#[derive(Default)]
pub(crate) struct Refusals(Mutex<HashSet<u64>>);

impl Refusals {
    fn known(&self) -> MutexGuard<'_, HashSet<u64>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the form is right, or was insisted on. Returns whether to insist
    /// at the daemon too, which looks for tasks that say the same.
    pub(super) fn judge(
        &self,
        texts: u64,
        result: Result<(), Fault>,
        sure: bool,
        language: Option<Language>,
    ) -> Result<bool, AgentError> {
        let insists = sure && self.known().contains(&texts);
        match result {
            Ok(()) => Ok(insists),
            Err(Fault::Unsure(_)) if insists => Ok(true),
            Err(Fault::Unsure(refused) | Fault::Never(refused)) => {
                self.known().insert(texts);
                Err(AgentError::Form { refused, language })
            }
        }
    }

    /// The daemon can refuse a text once as well.
    pub(super) fn note(&self, texts: u64, answer: &Result<String, AgentError>) {
        if let Err(AgentError::Client(ClientError::Refused(failure))) = answer
            && matches!(failure.code.as_str(), "task.form" | "task.alike")
        {
            self.known().insert(texts);
        }
    }
}

pub(super) fn number(texts: &[&str]) -> u64 {
    let mut hasher = DefaultHasher::new();
    texts.hash(&mut hasher);
    hasher.finish()
}
