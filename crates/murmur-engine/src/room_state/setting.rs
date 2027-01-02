//! Approval settings, and which of them counts.

use std::collections::BTreeSet;

use murmur_core::Policy;
use murmur_proto::{AgentRef, EntryId};

/// One yes to an approval setting. `id` is the request.
#[derive(Debug, Clone)]
pub(crate) struct Setting {
    pub(crate) id: EntryId,
    pub(crate) policy: Option<Policy>,
    pub(crate) named: BTreeSet<AgentRef>,
}

/// What counts between two agents, see the top of `room_state`.
pub(crate) fn between(settings: &[Setting], names: impl Fn(&Setting) -> bool) -> Option<Policy> {
    let mut later: Option<Policy> = None;
    for setting in settings.iter().rev() {
        if names(setting) {
            let policy = setting.policy?;
            return Some(later.map_or(policy, |later| later.stricter(policy)));
        }
        later = match (later, setting.policy) {
            (Some(one), Some(other)) => Some(one.stricter(other)),
            (one, other) => one.or(other),
        };
    }
    None
}
