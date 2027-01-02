//! When a task is due and how long it should take, as the Human types it.

use eframe::egui::Ui;
use murmur_proto::{TaskTime, day_end, day_of, length_of, length_typed};

use crate::kit::{Checked, Refused};

const NO_DAY: &str = "Write a day such as 2027-01-05";
const NO_LENGTH: &str = "Write a time such as 90m, 2h or 1d";

#[derive(Default)]
pub struct Times {
    due: String,
    expect: String,
}

/// What is sent: nothing if it is as before, and 0 if it was taken away.
fn changed(next: Option<u64>, before: Option<u64>) -> Option<u64> {
    (next != before).then(|| next.unwrap_or(0))
}

impl Times {
    pub fn of(time: &TaskTime) -> Self {
        Self {
            due: time.due.map(day_of).unwrap_or_default(),
            expect: time.expect.map(length_typed).unwrap_or_default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.due.trim().is_empty() && self.expect.trim().is_empty()
    }

    pub fn due(&self, before: Option<&TaskTime>) -> Option<u64> {
        changed(day_end(&self.due), before.and_then(|time| time.due))
    }

    pub fn expect(&self, before: Option<&TaskTime>) -> Option<u64> {
        changed(length_of(&self.expect), before.and_then(|time| time.expect))
    }

    pub fn lacks(&self) -> Option<&'static str> {
        if !self.due.trim().is_empty() && day_end(&self.due).is_none() {
            return Some(NO_DAY);
        }
        (!self.expect.trim().is_empty() && length_of(&self.expect).is_none()).then_some(NO_LENGTH)
    }

    pub fn show(&mut self, ui: &mut Ui, is_goal: bool) {
        let refused = |is_wrong: bool, what: &str| {
            is_wrong.then(|| Refused {
                what: what.to_owned(),
                why: String::new(),
                instead: None,
            })
        };
        let wrong = refused(day_end(&self.due).is_none(), NO_DAY);
        Checked::new("task due", "When has it to be done?")
            .hint("2027-01-05")
            .help(Some("Optional. Your agents see how much time is left."))
            .refused(wrong.as_ref().filter(|_| !self.due.trim().is_empty()))
            .show(ui, &mut self.due);
        if is_goal {
            self.expect.clear();
            return;
        }
        let wrong = refused(length_of(&self.expect).is_none(), NO_LENGTH);
        Checked::new("task expect", "How long should it take?")
            .hint("2h")
            .help(Some("Optional. Without it, murmur takes what is usual."))
            .refused(wrong.as_ref().filter(|_| !self.expect.trim().is_empty()))
            .show(ui, &mut self.expect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_change_is_sent_and_what_was_taken_away() {
        let day = day_end("2027-01-05");
        let before = TaskTime {
            due: day,
            expect: Some(7_200_000),
            ..TaskTime::default()
        };
        let mut times = Times::of(&before);
        assert_eq!(
            (times.due.as_str(), times.expect.as_str()),
            ("2027-01-05", "2h")
        );
        assert_eq!(
            (times.due(Some(&before)), times.expect(Some(&before))),
            (None, None)
        );
        times.due.clear();
        times.expect = "90m".into();
        assert_eq!(times.due(Some(&before)), Some(0));
        assert_eq!(times.expect(Some(&before)), Some(5_400_000));
        assert_eq!(times.due(None), None);
        times.due = "tomorrow".into();
        assert_eq!(times.lacks(), Some(NO_DAY));
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/views/task-time.js");
        for words in [
            NO_DAY,
            NO_LENGTH,
            "When has it to be done?",
            "How long should it take?",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
