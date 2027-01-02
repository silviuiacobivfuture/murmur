//! The viewer: one large sheet for all kinds of files, the same everywhere. What it shows
//! is its `content`, and while a file is changed its `edit`. The page has the same one.

mod colours;
mod content;
mod draw;
mod edit;
mod foot;
mod formatted;
mod grid;
mod history;
mod keys;
mod load;
mod marks;
mod pages;
mod paper;
mod picture;
mod plain;
mod prose;
mod raster;
mod sheet;
mod source;
mod stage;
mod table;
mod tall;
mod words;
mod zoom;

use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
};

use eframe::egui::{Context, Ui};
use murmur_core::{Label, Recipient};
use murmur_proto::{Attachment, EntryId, Failure};

use self::{content::Content, edit::Edit, load::Load};
use crate::{app::App, overlays::Overlay, views::ways::Way};

pub use self::{
    sheet::show,
    source::{Source, clean, folder},
};

/// Where a changed file goes.
#[derive(Clone, Debug)]
pub enum Goal {
    /// Into an answer to this message.
    Answer(Recipient, EntryId),
    /// Into the message that is written to somebody.
    Message(Recipient),
    /// Into the message for another person.
    Person(Label),
    /// Into the message that has no address yet.
    Unaddressed,
}

impl Goal {
    fn word(&self) -> &'static str {
        match self {
            Self::Answer(..) => "Attach to answer",
            Self::Message(_) | Self::Person(_) | Self::Unaddressed => "Attach to message",
        }
    }

    /// Why nothing can be attached there now.
    fn blocked(&self, app: &App) -> Option<&'static str> {
        let sends = |to| app.talk.drafts.get(to).is_some_and(|draft| draft.sending);
        match self {
            Self::Answer(to, _) => sends(to).then_some("Your last message is being sent"),
            Self::Message(to) => sends(to).then_some("It is being sent"),
            Self::Person(to) => {
                let draft = app.persons.drafts.get(&(app.here(), to.clone()));
                let is_sending = draft.is_some_and(|draft| draft.sending);
                is_sending.then_some("It is being sent")
            }
            Self::Unaddressed => app.router.is_busy().then_some("It is being sent"),
        }
    }
}

/// The search in a file.
#[derive(Default)]
struct Find {
    words: String,
    /// What was looked for last.
    looked: String,
    /// When the writing has stopped for long enough.
    at: Option<f64>,
    hits: usize,
    hit: usize,
}

/// What the Human wanted, if changes would be lost.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    Close,
    StopEditing,
}

/// What gets the keys as soon as it is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    Find,
    Edit,
    Stay,
}

pub struct Viewer {
    files: Vec<Source>,
    at: usize,
    goal: Option<Goal>,
    /// For what has to be on the disk while it is looked at.
    folder: PathBuf,
    load: Load,
    /// What kind of file it is, and how much is in it.
    kind: String,
    much: Option<String>,
    is_cut: bool,
    content: Option<Content>,
    failure: Option<Failure>,
    edit: Option<Edit>,
    /// The editor opens, or the new file is made.
    is_busy: bool,
    find: Option<Find>,
    asks: Option<Then>,
    wants: Option<Want>,
    /// How high what is below the file was in the last frame.
    below: f32,
    closes: bool,
    tells: Sender<load::Heard>,
    heard: Receiver<load::Heard>,
}

impl Viewer {
    fn new(app: &App, files: Vec<Source>, at: usize, goal: Option<Goal>) -> Self {
        let (tells, heard) = channel();
        Self {
            at: at.min(files.len().saturating_sub(1)),
            files,
            goal,
            folder: folder(app.options.preferences.as_deref()),
            load: Load::Begins,
            kind: "File".into(),
            much: None,
            is_cut: false,
            content: None,
            failure: None,
            edit: None,
            is_busy: false,
            find: None,
            asks: None,
            wants: None,
            below: 57.0,
            closes: false,
            tells,
            heard,
        }
    }

    fn file(&self) -> Option<&Source> {
        self.files.get(self.at)
    }

    fn name(&self) -> String {
        self.file().map(Source::name).unwrap_or_default()
    }

    /// Whether the message without an address is still written.
    pub fn is_part_of_message(&self) -> bool {
        matches!(self.goal, Some(Goal::Unaddressed))
    }

    pub fn is_changed(&self) -> bool {
        self.edit.as_ref().is_some_and(Edit::is_changed)
    }

    /// Shows the same file again, or another one.
    fn begin(&mut self) {
        // What is still on its way is for the one before.
        (self.tells, self.heard) = channel();
        self.load = Load::Begins;
        (self.content, self.edit, self.failure) = (None, None, None);
        (self.find, self.asks, self.is_busy) = (None, None, false);
        (self.kind, self.much, self.is_cut) = ("File".into(), None, false);
    }

    fn step_file(&mut self, by: isize) {
        let count = self.files.len();
        if self.edit.is_some() || self.is_busy || count < 2 {
            return;
        }
        self.at = (self.at as isize + by).rem_euclid(count as isize) as usize;
        self.begin();
    }

    /// Does it now, or asks once if changes would be lost.
    fn leave(&mut self, then: Then) {
        if self.is_changed() {
            (self.asks, self.wants) = (Some(then), Some(Want::Stay));
        } else {
            self.leave_now(then);
        }
    }

    fn leave_now(&mut self, then: Then) {
        (self.edit, self.asks) = (None, None);
        match then {
            Then::Close => self.closes = true,
            Then::StopEditing => self.wants = Some(Want::Edit),
        }
    }

    fn stay(&mut self) {
        self.asks = None;
        if let Some(edit) = &mut self.edit {
            edit.take_keys();
        }
    }

    fn open_find(&mut self) {
        self.find.get_or_insert_default();
        self.wants = Some(Want::Find);
    }

    fn close_find(&mut self, app: &App, ui: &Ui) {
        self.find = None;
        if let Some(content) = &mut self.content {
            content.find(app, ui, "");
        }
    }

    fn find_now(&mut self, app: &App, ui: &Ui) {
        let (Some(find), Some(content)) = (&mut self.find, &mut self.content) else {
            return;
        };
        find.looked.clone_from(&find.words);
        (find.hits, find.hit) = (content.find(app, ui, &find.words), 0);
        if find.hits > 0 {
            content.go_to_hit(0);
        }
        ui.ctx().request_repaint();
    }

    fn step_find(&mut self, by: isize) {
        let (Some(find), Some(content)) = (&mut self.find, &mut self.content) else {
            return;
        };
        if find.hits > 0 {
            find.hit = (find.hit as isize + by).rem_euclid(find.hits as isize) as usize;
            content.go_to_hit(find.hit);
        }
    }
}

impl App {
    fn open_viewer(&mut self, files: Vec<Source>, at: usize, goal: Option<Goal>) {
        let viewer = Viewer::new(self, files, at, goal);
        self.overlay = Some(Overlay::Viewer(Box::new(viewer)));
    }

    /// Opens the files of a message, or of the shared clipboard without one.
    pub(crate) fn view_files(
        &mut self,
        files: &[Attachment],
        at: usize,
        message: Option<(Recipient, EntryId)>,
    ) {
        let files = files.iter().cloned().map(Source::Sent).collect();
        let goal = message.map(|(with, id)| Goal::Answer(with, id));
        self.open_viewer(files, at, goal);
    }

    /// Opens one of the files of a message in the chat with somebody.
    pub(crate) fn view_message(&mut self, with: &Recipient, id: EntryId, at: usize) {
        let thread = self.model.sorted.thread(with);
        let mut entries = thread.iter().flat_map(|thread| &thread.entries);
        let entry = entries.find(|entry| entry.id() == id);
        if let Some(message) = entry.and_then(|entry| entry.message()) {
            let files = message.attachments.clone();
            self.view_files(&files, at, Some((with.clone(), id)));
        }
    }

    /// Opens the files of a message that is not sent yet.
    pub(crate) fn view_given(&mut self, files: &[PathBuf], file: &PathBuf, goal: Goal) {
        let at = files.iter().position(|one| one == file);
        let files = files.iter().cloned().map(Source::Own).collect();
        self.open_viewer(files, at.unwrap_or_default(), Some(goal));
    }

    /// Whether the Human changes a file now, which nothing may take away.
    pub(crate) fn is_changing_file(&self) -> bool {
        matches!(&self.overlay, Some(Overlay::Viewer(viewer)) if viewer.is_changed())
    }

    /// Puts a changed file into the message where it belongs.
    fn take_changed(&mut self, ctx: &Context, goal: &Goal, name: &str, contents: Vec<u8>) {
        let file = self.given.keep_named(ctx, name, contents);
        match goal {
            Goal::Answer(with, id) => {
                let thread = self.model.sorted.thread(with);
                let mut entries = thread.iter().flat_map(|thread| &thread.entries);
                let is_it = |entry: &&crate::threads::Entry| {
                    entry.id() == *id || entry.copies.iter().any(|copy| copy.id == *id)
                };
                if let Some(entry) = entries.find(is_it).cloned() {
                    self.go_way(with, &entry, Way::Reply);
                }
                self.talk.attach(with, vec![file]);
            }
            Goal::Message(with) => self.talk.attach(with, vec![file]),
            Goal::Person(to) => self.attach_person(to.clone(), vec![file]),
            Goal::Unaddressed => self.router.draft.add([file]),
        }
    }
}
