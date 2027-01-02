//! What the Human has open and written in one room.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use murmur_core::Recipient;
use murmur_proto::EntryId;

use super::{cards::Cards, messages, names_offered::Names};
use crate::{names::Renames, work::Work};

/// A message that gets other words.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Edit {
    /// Its copies that can still be changed.
    pub messages: Vec<EntryId>,
    /// What was in the field, which comes back.
    pub before: String,
    /// How many files it has. They stay.
    pub files: usize,
}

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
    pub edit: Option<Edit>,
    /// What became of the last paste.
    pub note: Option<Note>,
}

/// One line about what was attached, until the message changes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Note {
    /// So many files were there before.
    Already(usize),
    /// So many did not fit.
    LeftOut(usize),
    /// Nothing on the clipboard can be attached.
    Nothing,
    /// The text is a file now, which can still go into the field.
    Long(Option<PathBuf>),
    /// The files of a message that is on its way, or that is changed.
    Fixed,
}

/// As the daemon takes them.
const MOST_FILES: usize = 256;

impl Draft {
    /// Attaches files, each once, and notes what was left out.
    pub fn add(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        let (mut already, mut left_out) = (0, 0);
        for file in files {
            if self.files.contains(&file) {
                already += 1;
            } else if self.files.len() >= MOST_FILES {
                left_out += 1;
            } else {
                self.files.push(file);
            }
        }
        self.note = match (left_out, already) {
            (0, 0) => None,
            (0, already) => Some(Note::Already(already)),
            (left_out, _) => Some(Note::LeftOut(left_out)),
        };
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
    }

    /// Whether there is anything to keep.
    pub fn is_unused(&self) -> bool {
        self.is_empty()
            && self.reply.is_none()
            && !self.ask_each
            && self.edit.is_none()
            && self.note.is_none()
    }
}

/// What the Human has open and written.
#[derive(Default)]
pub struct Talk {
    pub selected: Option<Recipient>,
    pub filter: String,
    /// The list shows those too of whom only messages are left.
    pub with_removed: bool,
    /// The Human opened this one although its agent was removed before. Any other chat is
    /// closed when its agent goes.
    pub past: Option<Recipient>,
    pub drafts: HashMap<Recipient, Draft>,
    /// For the cards of what Claude Code asks and of the lead.
    pub cards: Cards,
    pub expanded: HashSet<EntryId>,
    pub layout: messages::Heights,
    /// Whether it was opened from another view, where going back leads.
    pub direct: bool,
    /// The composer takes the focus in the next frame.
    pub focus: bool,
    /// Names that are offered while the Human writes.
    pub names: Option<Names>,
    /// What is looked for in the open conversation. `None` while the field is closed.
    pub find: Option<String>,
    /// The field for that takes the focus in the next frame.
    pub find_focus: bool,
    /// The message that was gone to, which is marked.
    pub found: Option<EntryId>,
    /// A message to go to, as soon as it is loaded.
    pub seek: Option<EntryId>,
    /// The first new message when it was opened, and how many there were.
    pub fresh: Option<(Option<EntryId>, usize)>,
    /// Goes on the clipboard at the end of this frame.
    pub copy: Option<String>,
    /// The menu of this message opens.
    pub more: Option<EntryId>,
    /// What its agent did, which stands between the messages.
    pub work: Work,
    /// Messages of a long exchange between agents that is not folded.
    pub unfolded: HashSet<EntryId>,
    /// The time of the newest message when it was opened. What comes later is never folded
    /// away while it is read.
    pub opened: u64,
    /// The list scrolls to the conversation that is open.
    pub reveal: bool,
}

impl Talk {
    pub fn open(&mut self, with: Recipient) {
        if self.selected.as_ref() != Some(&with) {
            self.layout = messages::Heights::default();
            self.expanded.clear();
            self.unfolded.clear();
            (self.names, self.find, self.found) = (None, None, None);
            (self.seek, self.fresh, self.more) = (None, None, None);
        }
        self.selected = Some(with);
        self.focus = true;
    }

    pub fn attach(&mut self, to: &Recipient, files: Vec<PathBuf>) {
        let draft = self.drafts.entry(to.clone()).or_default();
        draft.add(files);
    }

    /// Adds what was written to what is there for somebody.
    pub fn give(&mut self, to: &Recipient, more: Draft) {
        let draft = self.drafts.entry(to.clone()).or_default();
        if draft.is_empty() {
            *draft = more;
        } else {
            draft.text = format!("{}\n{}", draft.text, more.text);
            draft.add(more.files);
        }
    }

    /// A message was sent, or failed and stays to be sent again.
    pub fn sent(&mut self, to: &Recipient, ok: bool) {
        if ok {
            self.names = None;
            self.drafts.remove(to);
        } else if let Some(draft) = self.drafts.get_mut(to) {
            draft.sending = false;
        }
    }

    /// Puts a message into the field, to change its words.
    pub fn edit(&mut self, with: &Recipient, text: String, mut edit: Edit) {
        let draft = self.drafts.entry(with.clone()).or_default();
        edit.before = match draft.edit.take() {
            Some(last) => last.before,
            None => std::mem::take(&mut draft.text),
        };
        (draft.text, draft.reply, draft.edit) = (text, None, Some(edit));
        self.focus = true;
    }

    /// Leaves the message as it is, and brings back what was in the field.
    pub fn stop_edit(&mut self, with: &Recipient) {
        let Some(draft) = self.drafts.get_mut(with) else {
            return;
        };
        if let Some(edit) = draft.edit.take() {
            (draft.text, draft.sending) = (edit.before, false);
            self.focus = true;
        }
        if draft.is_unused() {
            self.drafts.remove(with);
        }
    }

    /// A message is on its way again.
    pub fn sending(&mut self, to: &Recipient) {
        if let Some(draft) = self.drafts.get_mut(to) {
            draft.sending = true;
        }
    }

    /// The letters that are looked for, as they are compared.
    pub fn finding(&self) -> String {
        let find = self.find.as_deref().unwrap_or_default().trim();
        match find.chars().count() {
            0 | 1 => String::new(),
            _ => find.to_lowercase(),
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
