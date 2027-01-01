//! What was picked and written for a question.

use murmur_proto::Pick;
use serde::{Deserialize, Serialize};

/// An answer to one question that is not sent yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub options: Vec<u8>,
    /// Answered in one's own words, alone or besides the choices.
    pub own: bool,
    pub other: String,
    pub noted: bool,
    pub notes: String,
}

impl Draft {
    pub fn is_touched(&self) -> bool {
        let is_written = |text: &str| !text.trim().is_empty();
        !self.options.is_empty() || is_written(&self.other) || is_written(&self.notes)
    }

    pub fn is_answer(&self) -> bool {
        match self.own {
            true => !self.other.trim().is_empty(),
            false => !self.options.is_empty(),
        }
    }

    pub fn pick(&self) -> Pick {
        let mut options = self.options.clone();
        options.sort_unstable();
        let said = |given: bool, text: &str| match given {
            true => text.trim().to_owned(),
            false => String::new(),
        };
        Pick {
            options,
            other: said(self.own, &self.other),
            notes: said(self.noted, &self.notes),
        }
    }

    pub fn toggle(&mut self, option: u8, several: bool) {
        if !several {
            (self.options, self.own) = (vec![option], false);
        } else if self.options.contains(&option) {
            self.options.retain(|other| *other != option);
        } else {
            self.options.push(option);
        }
    }

    pub fn toggle_own(&mut self, several: bool) {
        self.own = !several || !self.own;
        if !several {
            self.options.clear();
        }
    }
}
