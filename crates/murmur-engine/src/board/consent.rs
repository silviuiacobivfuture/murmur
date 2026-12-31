//! Which texts of a task the Human said yes to.

use murmur_proto::TaskEntry;

use super::state::Fold;

impl Fold {
    /// An entry that does not say for which text allows none.
    pub(super) fn allow(&mut self, entry: &TaskEntry, is_human: bool) {
        let text = entry.text.clone().filter(|_| is_human);
        // Murmur repeats a yes for another text, but only one that there was.
        if !entry.murmur || self.cared.contains(&self.seen) {
            self.cared.extend(text.clone());
        }
        self.allowed.extend(text);
    }

    /// The Human knows what they wrote themselves.
    pub(super) fn care_for_own(&mut self, is_human: bool) {
        self.cared.extend(is_human.then(|| self.seen.clone()));
    }

    /// The Human allowed another text than it has now.
    pub(super) fn is_rewritten(&self) -> bool {
        !self.allowed.is_empty() && !self.allowed.contains(&self.seen)
    }
}
