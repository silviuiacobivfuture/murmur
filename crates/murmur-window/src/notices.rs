//! What the window tells about results and errors.

use std::path::PathBuf;

use murmur_proto::Failure;

use crate::text;

/// The result of an action or a problem in the background.
#[derive(Clone)]
pub struct Problem {
    pub title: String,
    pub failure: Failure,
}

/// The last result, and every error until it is dismissed.
#[derive(Default)]
pub struct Notices {
    pub done: Option<Done>,
    pub problems: Vec<Problem>,
}

pub struct Done {
    pub text: String,
    pub at: u64,
    /// A saved file, so that its path can be copied.
    pub path: Option<PathBuf>,
}

const MAX_PROBLEMS: usize = 20;

impl Notices {
    pub fn done(&mut self, text: String, path: Option<PathBuf>) {
        self.done = Some(Done {
            text,
            at: text::now(),
            path,
        });
    }

    pub fn problem(&mut self, title: String, failure: Failure) {
        // The same problem again says nothing new.
        self.problems
            .retain(|known| known.failure != failure || known.title != title);
        self.problems.insert(0, Problem { title, failure });
        self.problems.truncate(MAX_PROBLEMS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_problems_are_listed_once() {
        let failure = Failure {
            code: "a.b".into(),
            message: "m".into(),
            why: "w".into(),
            fix: "f".into(),
        };
        let mut notices = Notices::default();
        notices.problem("one".into(), failure.clone());
        notices.problem("one".into(), failure.clone());
        notices.problem("two".into(), failure);
        assert_eq!(notices.problems.len(), 2);
    }
}
