//! What the Human has open and written in one room.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use murmur_core::Recipient;
use murmur_proto::EntryId;

use super::{cards::Cards, messages};
use crate::names::Renames;

/// A message being written.
#[derive(Default, Clone)]
pub struct Draft {
    pub text: String,
    pub files: Vec<PathBuf>,
    /// The message it answers, and the start of its text.
    pub reply: Option<(EntryId, String)>,
    pub sending: bool,
    /// Whether the Human wants to approve each message this one leads to.
    pub ask_each: bool,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
    }
}

/// What the Human has open and written.
#[derive(Default)]
pub struct Talk {
    pub selected: Option<Recipient>,
    pub filter: String,
    /// The list shows those too of whom only messages are left.
    pub with_removed: bool,
    pub drafts: HashMap<Recipient, Draft>,
    /// For the cards of what Claude Code asks and of the lead.
    pub cards: Cards,
    pub expanded: HashSet<EntryId>,
    pub layout: messages::Heights,
    /// Whether it was opened from another view, where going back leads.
    pub direct: bool,
    /// The composer takes the focus in the next frame.
    pub focus: bool,
    /// The list scrolls to the conversation that is open.
    pub reveal: bool,
}

impl Talk {
    pub fn open(&mut self, with: Recipient) {
        if self.selected.as_ref() != Some(&with) {
            self.layout = messages::Heights::default();
            self.expanded.clear();
        }
        self.selected = Some(with);
        self.focus = true;
    }

    pub fn attach(&mut self, to: &Recipient, files: Vec<PathBuf>) {
        let draft = self.drafts.entry(to.clone()).or_default();
        for file in files {
            if !draft.files.contains(&file) {
                draft.files.push(file);
            }
        }
    }

    /// Adds what was written to what is there for somebody.
    pub fn give(&mut self, to: &Recipient, more: Draft) {
        let draft = self.drafts.entry(to.clone()).or_default();
        if draft.is_empty() {
            *draft = more;
        } else {
            draft.text = format!("{}\n{}", draft.text, more.text);
            draft.files.extend(more.files);
        }
    }

    /// A message was sent, or failed and stays to be sent again.
    pub fn sent(&mut self, to: &Recipient, ok: bool) {
        if ok {
            self.drafts.remove(to);
        } else if let Some(draft) = self.drafts.get_mut(to) {
            draft.sending = false;
        }
    }

    /// A message is on its way again.
    pub fn sending(&mut self, to: &Recipient) {
        if let Some(draft) = self.drafts.get_mut(to) {
            draft.sending = true;
        }
    }

    pub fn unsent(&self) -> usize {
        let drafts = self.drafts.values();
        drafts
            .filter(|draft| !draft.sending && !draft.is_empty())
            .count()
    }

    pub fn renamed(&mut self, renames: &Renames) {
        if let Some(selected) = &mut self.selected {
            *selected = renames.recipient(selected);
        }
        for (with, old) in std::mem::take(&mut self.drafts) {
            self.give(&renames.recipient(&with), old);
        }
    }
}
