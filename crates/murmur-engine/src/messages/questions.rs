//! Questions of agents to the Human. Only those that may still be open are looked at again
//! and again, since a busy room has thousands that were answered.

use murmur_proto::EntryId;

use super::Messages;

impl Messages {
    /// `is_answered`: the answer came first, as when the log is read.
    pub(crate) fn ask(&mut self, question: EntryId, is_answered: bool) {
        self.questions.insert(question);
        if !is_answered {
            self.unanswered.insert(question);
        }
    }

    /// The Human answered this one, if it is a question.
    pub(crate) fn answered(&mut self, question: EntryId) {
        self.unanswered.remove(&question);
    }

    /// An answer to this one was deleted, so it has to be looked at again.
    pub(crate) fn lost_answer(&mut self, question: EntryId) {
        if self.questions.contains(&question) {
            self.unanswered.insert(question);
        }
    }

    pub(crate) fn is_question(&self, id: EntryId) -> bool {
        self.questions.contains(&id)
    }

    /// All that can still be open. Some of them may have an answer.
    pub(crate) fn unanswered(&self) -> impl Iterator<Item = EntryId> + '_ {
        self.unanswered.iter().copied()
    }
}
