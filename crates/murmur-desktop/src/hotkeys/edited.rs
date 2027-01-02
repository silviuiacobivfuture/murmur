//! Whether the Human changed by hand what murmur wrote into their desktop. Such a change is
//! theirs, so an update leaves all of it as it is.

use super::{Action, Combo, Hotkeys};

/// What an older version may have set up: each is all it would have written.
pub type Sets = [Vec<(Action, Combo)>];

impl Hotkeys {
    /// What a version that kept these keys wrote. 0.8 had a second set beside the first one.
    pub fn written(&self, also: &[(Action, Combo)]) -> Vec<Vec<(Action, Combo)>> {
        let own: Vec<_> = self.all().map(|(it, combo)| (it, combo.clone())).collect();
        let both = own.iter().chain(also).cloned().collect();
        vec![own, both]
    }
}

/// `found` holds each action with its combination, as `form` writes it. Less than a whole set
/// is a change as well: somebody took a key out.
pub(crate) fn differs<T: PartialEq>(
    found: &[(Action, T)],
    sets: &Sets,
    form: impl Fn(&Combo) -> T,
) -> bool {
    let is_same = |set: &Vec<(Action, Combo)>| {
        let set: Vec<_> = set.iter().map(|(it, combo)| (*it, form(combo))).collect();
        set.iter().all(|one| found.contains(one)) && found.iter().all(|one| set.contains(one))
    };
    !sets.iter().any(is_same)
}
