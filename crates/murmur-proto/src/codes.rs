//! Error codes that have another name since 0.4.0, when a session became a room
//! and the orchestrator the lead. Pages and windows compare some of them, so a
//! program that says it is older gets the names that it knows. Machines always
//! use the old ones between them.

use crate::{Activity, Facts, Failure, Leading, Reply, Start, Status, Update};

/// Clients that read this much know the new names. See `READS`.
const NEW_SINCE: u16 = 2;
/// Old and new. All that begin with `session.` begin with `room.` now.
const SINGLE: [(&str, &str); 3] = [
    ("orchestrator.away", "lead.away"),
    ("main.not_in_session", "main.not_in_room"),
    ("ui.no_session", "ui.no_room"),
];

/// Which names a failure is to have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codes {
    Old,
    New,
}

impl Codes {
    /// Those that a client knows, by its `Asked::reads`.
    pub fn for_client(reads: u16) -> Self {
        match reads < NEW_SINCE {
            true => Self::Old,
            false => Self::New,
        }
    }

    /// The name of a code, whichever of the two it has.
    pub fn name(self, code: &str) -> String {
        let is_it = |(old, new): &&(&str, &str)| *old == code || *new == code;
        if let Some((old, new)) = SINGLE.iter().find(is_it) {
            return match self {
                Self::Old => (*old).into(),
                Self::New => (*new).into(),
            };
        }
        let (from, to) = match self {
            Self::Old => ("room.", "session."),
            Self::New => ("session.", "room."),
        };
        match code.strip_prefix(from) {
            Some(rest) => format!("{to}{rest}"),
            None => code.into(),
        }
    }
}

impl Failure {
    pub fn use_codes(&mut self, codes: Codes) {
        self.code = codes.name(&self.code);
    }
}

impl Facts {
    pub fn use_codes(&mut self, codes: Codes) {
        if let Some(Update::Failed(failure)) = &mut self.update {
            failure.use_codes(codes);
        }
        let start = self.roles.as_mut().and_then(|roles| roles.start.as_mut());
        if let Some(Start::Failed(failure)) = start {
            failure.use_codes(codes);
        }
    }
}

impl Status {
    pub fn use_codes(&mut self, codes: Codes) {
        for failure in &mut self.problems {
            failure.use_codes(codes);
        }
        let machines = self.machines.iter_mut();
        for facts in machines.filter_map(|machine| machine.facts.as_mut()) {
            facts.use_codes(codes);
        }
        if let Some(problem) = self.plane.as_mut().and_then(|plane| plane.problem.as_mut()) {
            problem.use_codes(codes);
        }
        if let Leading::Away { failure, .. } = &mut self.roles.leading {
            failure.iter_mut().for_each(|one| one.use_codes(codes));
        }
    }
}

impl Activity {
    pub fn use_codes(&mut self, codes: Codes) {
        if let Self::Problem(failure) = self {
            failure.use_codes(codes);
        }
    }
}

impl Reply {
    pub fn use_codes(&mut self, codes: Codes) {
        match self {
            Self::Failed(failure) => failure.use_codes(codes),
            Self::Status(status) => status.use_codes(codes),
            Self::Activity(activity) => activity.use_codes(codes),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_has_the_name_that_a_client_knows() {
        for (old, new) in [
            ("session.unknown", "room.unknown"),
            ("orchestrator.away", "lead.away"),
            ("main.not_in_session", "main.not_in_room"),
            ("ui.no_session", "ui.no_room"),
            ("net.lost", "net.lost"),
            ("web.no_room", "web.no_room"),
        ] {
            for code in [old, new] {
                assert_eq!(Codes::for_client(0).name(code), old);
                assert_eq!(Codes::for_client(1).name(code), old);
                assert_eq!(Codes::for_client(crate::READS).name(code), new);
            }
        }
    }

    #[test]
    fn every_failure_in_a_reply_is_translated() {
        let failure = r#"{"code":"room.removed","message":"m","why":"w","fix":"f"}"#;
        let facts = format!(
            r#"{{"update":{{"failed":{failure}}},"roles":{{"start":{{"failed":{failure}}}}}}}"#
        );
        let mut facts: Facts = serde_json::from_str(&facts).unwrap();
        let mut told: Activity =
            serde_json::from_str(&failure.replacen('{', r#"{"activity":"problem","#, 1)).unwrap();
        let mut failed: Failure = serde_json::from_str(failure).unwrap();
        facts.use_codes(Codes::Old);
        told.use_codes(Codes::Old);
        failed.use_codes(Codes::Old);
        assert_eq!(failed.code, "session.removed");
        for json in [
            serde_json::to_string(&facts).unwrap(),
            serde_json::to_string(&told).unwrap(),
        ] {
            assert!(!json.contains("room.removed"), "{json}");
            assert!(json.contains("session.removed"), "{json}");
        }
    }
}
