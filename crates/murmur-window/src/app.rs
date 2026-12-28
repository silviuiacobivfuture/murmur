//! The window's state, and what happens in each frame.

use std::{collections::HashMap, path::PathBuf, time::Duration};

use eframe::egui::{self, Id, Pos2, Ui};
use murmur_core::Recipient;
use murmur_proto::Failure;
use serde::{Deserialize, Serialize};

use crate::{
    Options, WindowError,
    action::{Action, Notices},
    control, drafts, icons, kit,
    link::{Link, Update},
    loaded::Loaded,
    model::{Follow, Model},
    names::Renames,
    overlays::{Overlay, finder::Finder},
    place::Place,
    prefs::Prefs,
    results::Pending,
    shell, text,
    theme::{self, Palette, Tone},
    views::{clipboard::Clips, conversations::Talk},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum View {
    #[default]
    Overview,
    Conversations,
    Clipboard,
    Transfers,
    Teams,
    Approvals,
    Settings,
}

impl View {
    pub const ALL: [Self; 7] = [
        Self::Overview,
        Self::Conversations,
        Self::Clipboard,
        Self::Transfers,
        Self::Teams,
        Self::Approvals,
        Self::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Conversations => "Conversations",
            Self::Clipboard => "Clipboard",
            Self::Transfers => "Transfers",
            Self::Teams => "Teams",
            Self::Approvals => "Approvals",
            Self::Settings => "Settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Overview => icons::SQUARES_FOUR,
            Self::Conversations => icons::CHAT_TEXT,
            Self::Clipboard => icons::CLIPBOARD_TEXT,
            Self::Transfers => icons::ARROWS_DOWN_UP,
            Self::Teams => icons::USERS_THREE,
            Self::Approvals => icons::SHIELD_CHECK,
            Self::Settings => icons::GEAR,
        }
    }
}

/// Files being dragged over the window.
#[derive(Default)]
pub struct Drag {
    pub active: bool,
    pub position: Option<Pos2>,
    /// The agent or team under the pointer, set by the view that shows it.
    pub target: Option<Recipient>,
}

/// Finds the pointer during a drag, when the window gets no pointer events.
pub type Pointer = Box<dyn Fn(&egui::Context) -> Option<Pos2>>;

/// The whole window. `run` shows it with eframe; tests draw it off-screen.
pub struct App {
    pub(crate) link: Link,
    /// The ID of the one that is shown, once it is known.
    pub(crate) session: Option<String>,
    /// A session that this machine has just joined, to be shown next.
    pub(crate) entered: Option<String>,
    /// What the Human has open and written in the other sessions.
    pub(crate) elsewhere: HashMap<String, Talk>,
    pub(crate) model: Model,
    pub(crate) pending: HashMap<u64, Pending>,
    pub(crate) loaded: Loaded,
    pub(crate) notices: Notices,
    pub(crate) view: View,
    /// What was noted last for the next time the window opens.
    pub(crate) place: Place,
    pub(crate) overlay: Option<Overlay>,
    pub(crate) prefs: Prefs,
    pub(crate) options: Options,
    pub(crate) talk: Talk,
    pub(crate) clips: Clips,
    pub(crate) drag: Drag,
    /// A text field had the focus in the last frame. egui drops the focus on
    /// Escape before the frame starts, so this is remembered.
    pub(crate) typing: bool,
    pointer: Pointer,
}

impl App {
    /// Connects in the background and prepares the look. Nothing blocks.
    pub fn new(ctx: &egui::Context, options: Options) -> Result<Self, WindowError> {
        theme::install(ctx);
        let prefs = Prefs::load(options.preferences.as_deref());
        ctx.set_theme(prefs.theme);
        let kept = options.preferences.as_deref();
        let mut elsewhere = kept.map(drafts::take).unwrap_or_default();
        let place = Place::load(kept);
        let talk = place.open(&mut elsewhere);
        let session = place.session.clone();
        Ok(Self {
            link: Link::start(options.socket.clone(), session.clone(), ctx.clone())?,
            session,
            entered: None,
            elsewhere,
            model: Model::new(),
            pending: HashMap::new(),
            loaded: Loaded::default(),
            notices: Notices::default(),
            view: place.view,
            place,
            overlay: None,
            prefs,
            options,
            talk,
            clips: Clips::default(),
            drag: Drag::default(),
            typing: false,
            pointer: Box::new(egui::Context::pointer_latest_pos),
        })
    }

    pub(crate) fn with_pointer(mut self, pointer: Pointer) -> Self {
        self.pointer = pointer;
        self
    }

    /// Takes everything the background thread has delivered. Also runs while
    /// the window is hidden.
    pub fn update(&mut self, ctx: &egui::Context) {
        while let Some(update) = self.link.next() {
            if let Update::Answer { id, result } = update {
                if let Some(result) = self.loaded.answered(ctx, id, *result) {
                    self.answered(id, result);
                }
                continue;
            }
            if let Update::Gone(failure) = update {
                self.session_gone(ctx, &failure);
                continue;
            }
            match self.model.apply(update) {
                Follow::Nothing => {}
                Follow::LoadOlder(before) => self.model.history.loading = self.link.older(before),
                Follow::Report(failure) => self
                    .notices
                    .problem("A background task failed".into(), failure),
                Follow::Renamed(renames) => self.renamed(&renames),
            }
            self.note_session();
        }
        self.show_entered(ctx);
        if let Some(Overlay::Pair(pair)) = &mut self.overlay
            && let Some(status) = &self.model.status
            && let Some(phone) = pair.newly_paired(&status.phones)
        {
            self.notices
                .done(format!("Paired the device {phone}"), None);
            self.overlay = None;
        }
    }

    /// Keeps whatever the Human has open or written with an agent that has a
    /// new name.
    fn renamed(&mut self, renames: &Renames) {
        self.talk.renamed(renames);
        if let Some(overlay) = &mut self.overlay {
            overlay.renamed(renames);
        }
        for action in self.pending.values_mut() {
            if let Action::Send(recipient) = &mut action.action {
                *recipient = renames.recipient(recipient);
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.update(ui.ctx());
        self.note_input(ui.ctx());
        self.watch_drag(ui.ctx());
        let already_open = self.overlay.is_some();
        shell::shortcuts(self, ui.ctx());
        shell::show(self, ui);
        drop_hint(self, ui.ctx());
        // The key that opened a dialog must not also act in it.
        if already_open {
            crate::overlays::show(self, ui.ctx());
        } else if self.overlay.is_some() {
            ui.ctx().request_repaint();
        }
        self.finish_drop(ui.ctx());
        self.loaded.ask(&mut self.link);
        self.typing = ui.ctx().text_edit_focused();
        self.note_place();
        // Durations on screen are in minutes, so this keeps them right.
        ui.ctx().request_repaint_after(Duration::from_secs(30));
    }

    /// Locks the window after a long pause, before the new input does anything.
    fn note_input(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.raw.events.is_empty()) {
            return;
        }
        if self.link.touch() >= control::IDLE_MILLIS && self.model.unlocked {
            self.toggle_lock();
        }
    }

    pub(crate) fn open(&mut self, with: Recipient) {
        self.view = View::Conversations;
        self.overlay = None;
        self.talk.open(with);
    }

    /// Attaches files to the message being written to somebody.
    pub(crate) fn attach(&mut self, to: Recipient, files: Vec<PathBuf>) {
        self.talk.attach(&to, files);
        self.open(to);
    }

    pub(crate) fn save_folder(&self) -> PathBuf {
        self.prefs
            .folder
            .clone()
            .unwrap_or_else(|| self.options.downloads.clone())
    }

    pub(crate) fn save_prefs(&mut self) {
        let Some(path) = &self.options.preferences else {
            return;
        };
        if let Err(error) = self.prefs.save(path) {
            self.notices.problem(
                "Your window settings apply now but were not saved".into(),
                Failure {
                    code: "window.preferences".into(),
                    message: "the settings file could not be written".into(),
                    why: error.to_string(),
                    fix: format!(
                        "check that you can write to {}",
                        text::one_line(&path.display().to_string(), 200)
                    ),
                },
            );
        }
    }

    /// Closes the window, unless that would lose a message.
    pub(crate) fn close(&mut self, ctx: &egui::Context) {
        match self.unsent() {
            0 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            count => self.overlay = Some(Overlay::discard(count)),
        }
    }

    fn watch_drag(&mut self, ctx: &egui::Context) {
        let (hovering, dropped) = ctx.input(|input| {
            (
                !input.raw.hovered_files.is_empty(),
                !input.raw.dropped_files.is_empty(),
            )
        });
        self.drag.active = (hovering || dropped) && self.overlay.is_none();
        self.drag.target = None;
        self.drag.position = if self.drag.active {
            (self.pointer)(ctx)
        } else {
            None
        };
        if hovering {
            // The pointer moves without telling the window.
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// Whoever is under the pointer, or else the open conversation.
    pub(crate) fn drop_goes_to(&self) -> Option<Recipient> {
        let shown = (self.view == View::Conversations).then_some(&self.talk.selected);
        let shown = shown.and_then(Option::as_ref);
        self.drag.target.as_ref().or(shown).cloned()
    }

    fn finish_drop(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = ctx.input(|input| {
            let dropped = input.raw.dropped_files.iter();
            dropped.map(|file| file.path().to_owned()).collect()
        });
        if files.is_empty() {
            return;
        }
        match self.drop_goes_to() {
            _ if self.overlay.is_some() => {
                self.overlay = Some(Overlay::Finder(Finder::for_files(files)));
            }
            Some(to) => self.attach(to, files),
            None => self.overlay = Some(Overlay::Finder(Finder::for_files(files))),
        }
    }
}

/// Says what letting go of the dragged files will do.
fn drop_hint(app: &App, ctx: &egui::Context) {
    if !app.drag.active {
        return;
    }
    let hint = match app.drop_goes_to() {
        Some(to) => format!(
            "Drop to attach to a message for {}",
            app.model.title_of(&to)
        ),
        None => "Drop to choose who gets the files, or drop on an agent".into(),
    };
    let above = -14.0 - theme::status(ctx);
    egui::Area::new(Id::unique("drop hint"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, above])
        .interactable(false)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            egui::Frame::new()
                .fill(p.card)
                .stroke(egui::Stroke::new(1.0, p.accent))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    kit::line(ui, 20.0, |ui| {
                        kit::icon(ui, icons::PAPERCLIP, theme::ICON_LIST, Tone::Accent);
                        kit::text(ui, hint, theme::medium(theme::BODY), None);
                    });
                });
        });
}

/// Gives a list the focus when nothing else has it, so arrow keys work at once.
pub fn focus_if_free(ctx: &egui::Context, id: Id) {
    ctx.memory_mut(|memory| {
        if memory.focused().is_none() {
            memory.request_focus(id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_after_ten_quiet_minutes_finds_the_window_locked() {
        let ctx = egui::Context::default();
        let folder = tempfile::tempdir().unwrap();
        let options = Options {
            socket: folder.path().join("none.sock"),
            preferences: None,
            downloads: folder.path().into(),
            hotkeys: Vec::new(),
        };
        let mut app = App::new(&ctx, options).unwrap();
        app.model.unlocked = true;
        let key = || egui::RawInput {
            events: vec![egui::Event::Text("a".into())],
            ..Default::default()
        };
        let frame = |app: &mut App, input| {
            let mut output = ctx.run_ui(input, |ui| app.note_input(ui.ctx()));
            output.textures_delta.clear();
        };
        frame(&mut app, key());
        assert!(app.model.unlocked, "just used");
        app.link.rewind(control::IDLE_MILLIS + 1);
        frame(&mut app, egui::RawInput::default());
        assert!(app.model.unlocked, "only input counts here");
        frame(&mut app, key());
        assert!(!app.model.unlocked);
    }
}
