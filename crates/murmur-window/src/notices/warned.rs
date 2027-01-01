//! What machines warn of. It is no failure, and goes away when the machine says that it is
//! better there.

use murmur_core::Label;
use murmur_proto::{Failure, Status};

/// The status can be a little older than the warning. In milliseconds.
const STATUS_LAGS: u64 = 30_000;

#[derive(Clone)]
pub struct Warned {
    pub title: String,
    pub fix: String,
    pub machine: Option<Label>,
    /// The message, to find it in the status.
    failure: Failure,
    /// The status had it.
    is_known: bool,
    at: u64,
}

impl Warned {
    pub fn new(title: String, failure: Failure, status: Option<&Status>, at: u64) -> Self {
        let machine = status.and_then(|status| machine_of(&failure, status));
        Self {
            title,
            fix: failure.fix.clone(),
            machine,
            failure,
            is_known: false,
            at,
        }
    }

    /// Whether both are about the same thing on the same machine.
    pub fn is_same(&self, other: &Self) -> bool {
        // How hot it is comes last, and changes.
        let about = |one: &Self| {
            let words = one.failure.message.split(" is too hot").next();
            words.unwrap_or_default().to_owned()
        };
        self.failure.code == other.failure.code && about(self) == about(other)
    }

    /// Whether its machine still warns of it.
    pub fn lasts(&mut self, status: &Status, now: u64) -> bool {
        let is_there = told(&self.failure, status).is_some();
        let lasts = match (is_there, self.is_known) {
            (true, _) => true,
            (false, true) => false,
            (false, false) => now.saturating_sub(self.at) < STATUS_LAGS,
        };
        self.is_known |= is_there;
        lasts
    }
}

/// The machine whose warning this is.
fn told<'a>(failure: &Failure, status: &'a Status) -> Option<&'a Label> {
    let mut all = status.machines.iter().flat_map(|machine| {
        let facts = machine.facts.iter();
        let warnings = facts.flat_map(|facts| &facts.warnings);
        warnings.map(move |warning| (&machine.name, warning))
    });
    let found = all.find(|(name, warning)| warning.is_told_by(name.as_str(), failure));
    found.map(|(name, _)| name)
}

fn machine_of(failure: &Failure, status: &Status) -> Option<Label> {
    let named = || {
        let mut names = status.machines.iter().map(|machine| &machine.name);
        names.find(|name| {
            let mut words = failure.message.split(' ');
            words.any(|word| word == name.as_str())
        })
    };
    told(failure, status).or_else(named).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hot(heat: &str) -> Warned {
        let failure = Failure {
            code: "machine.too_hot".into(),
            message: format!("the processor of alpha is too hot: {heat} °C"),
            why: String::new(),
            fix: String::new(),
        };
        Warned::new(String::new(), failure, None, 1_000)
    }

    #[test]
    fn the_same_part_is_one_warning_whatever_its_heat() {
        assert!(hot("99").is_same(&hot("104")));
        let mut other = hot("99");
        other.failure.message = "the disk of alpha is too hot: 99 °C".into();
        assert!(!hot("99").is_same(&other));
    }

    #[test]
    fn a_warning_that_the_status_never_had_ends_by_itself() {
        let status = Status::default();
        let mut one = hot("99");
        assert!(one.lasts(&status, 2_000));
        assert!(!one.lasts(&status, 1_000 + STATUS_LAGS));
    }
}
