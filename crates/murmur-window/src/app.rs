//! The window's state, and what happens in each frame.

use std::{collections::HashMap, path::PathBuf, time::Duration};

use eframe::egui::{self, Ui};
use murmur_core::{Address, Recipient};
use murmur_proto::Failure;

use crate::{
    Options, WindowError,
    action::Action,
    board::Board,
    chrome::Chrome,
    control, drafts,
    dropping::{self, Drag, Pointer},
    herdr::Herdr,
    inbox::Inbox,
    keys,
    kit::marks,
    link::{Link, Update},
    loaded::Loaded,
    manage::Managing,
    model::{Follow, Model},
    names::Renames,
    notices::Notices,
    overlays::Overlay,
    place::{Place, Spot},
    prefs::Prefs,
    results::Pending,
    router::Router,
    shell, text, theme,
    views::{cards, clipboard::Clips, home::Home, talk::Talk},
    work::Work,
};

pub use crate::view::View;

/// The whole window. `run` shows it with eframe; tests draw it off-screen.
pub struct App {
    pub(crate) link: Link,
    /// The ID of the one that is shown, once it is known.
    pub(crate) room: Option<String>,
    /// A room that this machine has just joined, to be shown next.
    pub(crate) entered: Option<String>,
    /// What the Human has open and written in the other rooms.
    pub(crate) elsewhere: HashMap<String, Talk>,
    pub(crate) model: Model,
    pub(crate) pending: HashMap<u64, Pending>,
    pub(crate) loaded: Loaded,
    pub(crate) notices: Notices,
    pub(crate) view: View,
    /// The views before this one, to go back to.
    pub(crate) trail: Vec<View>,
    /// An agent to open as soon as the agents of the room are known.
    pub(crate) opening: Option<Address>,
    /// Whom the Human had open last, in any room.
    pub(crate) recent: Vec<Spot>,
    pub(crate) inbox: Inbox,
    pub(crate) home: Home,
    pub(crate) managing: Managing,
    /// The width that a view has.
    pub(crate) width: f32,
    /// What was noted last for the next time the window opens.
    pub(crate) place: Place,
    pub(crate) overlay: Option<Overlay>,
    pub(crate) prefs: Prefs,
    pub(crate) options: Options,
    pub(crate) talk: Talk,
    pub(crate) router: Router,
    pub(crate) clips: Clips,
    pub(crate) work: Work,
    pub(crate) board: Board,
    pub(crate) herdr: Herdr,
    pub(crate) drag: Drag,
    /// A text field had the focus in the last frame. egui drops the focus on
    /// Escape before the frame starts, so this is remembered.
    pub(crate) typing: bool,
    pub(crate) asked: keys::Asked,
    /// What is around the views.
    pub(crate) chrome: Chrome,
    /// i3 decides where the window is.
    pub(crate) in_i3: bool,
    pub(crate) pointer: Pointer,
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
        let router = kept.map(Router::load).unwrap_or_default();
        let room = place.room.clone();
        Ok(Self {
            link: Link::start(options.socket.clone(), room.clone(), ctx.clone())?,
            room,
            entered: None,
            elsewhere,
            model: Model::new(),
            pending: HashMap::new(),
            loaded: Loaded::default(),
            notices: Notices::default(),
            view: match place.view {
                // They open with what they are about.
                View::Work => View::Agents,
                View::Task => View::Tasks,
                view => view,
            },
            trail: Vec::new(),
            opening: place.opening(),
            recent: place.recent(),
            inbox: Inbox::default(),
            home: Home::default(),
            managing: Managing::default(),
            width: 0.0,
            place,
            overlay: None,
            prefs,
            options,
            talk,
            router,
            clips: Clips::default(),
            work: Work::default(),
            board: Board::default(),
            herdr: Herdr::default(),
            drag: Drag::default(),
            typing: false,
            asked: keys::Asked::default(),
            chrome: Chrome::default(),
            in_i3: false,
            pointer: Box::new(egui::Context::pointer_latest_pos),
        }
        .start_herdr(ctx))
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
                if let Some(result) = self.loaded.answered(ctx, id, *result)
                    && let Some(result) = self.work_answered(ctx, id, result)
                    && let Some(result) = self.board_answered(id, result)
                {
                    self.answered(id, result);
                }
                continue;
            }
            if let Update::Gone(failure) = update {
                self.room_gone(ctx, &failure);
                continue;
            }
            let update = match self.apply(ctx, update) {
                Some(update) => update,
                None => continue,
            };
            match self.model.apply(update) {
                Follow::Nothing => {}
                Follow::LoadOlder(before) => self.model.history.loading = self.link.older(before),
                Follow::Report(failure) => self
                    .notices
                    .problem("A background task failed".into(), failure),
                Follow::Renamed(renames) => self.renamed(&renames),
            }
            self.note_room();
            cards::settle(self);
        }
        self.guard_work();
        self.open_waited();
        self.sort_inbox(ctx);
        self.show_entered(ctx);
        self.leave_room(ctx);
        if let Some(Overlay::Pair(pair)) = &mut self.overlay
            && let Some(status) = &self.model.status
            && let Some(phone) = pair.newly_paired(&status.phones)
        {
            self.notices
                .done(format!("Paired the device {phone}"), None);
            self.overlay = None;
        }
    }

    /// Takes what is about all rooms, and leaves what is about this one.
    fn apply(&mut self, ctx: &egui::Context, update: Update) -> Option<Update> {
        match update {
            Update::Inbox { mut items, more } => {
                // The status names no room if there is only one.
                if self.rooms().is_empty() {
                    items.iter_mut().for_each(|entry| entry.room.clear());
                }
                self.inbox.fill(items, more);
                if let Some(open) = self.inbox.keys() {
                    cards::settle_elsewhere(self, &open);
                }
            }
            Update::InboxFailed(failure) => self.inbox.failure = Some(failure),
            Update::NotRead(mark, failure) => {
                self.inbox.not_read(&mark);
                if mark.asked {
                    let title = "The answers still count as new".into();
                    self.notices.problem(title, failure);
                }
            }
            other => return Some(other),
        }
        ctx.request_repaint();
        None
    }

    /// Keeps whatever the Human has open or written with an agent that has a
    /// new name.
    fn renamed(&mut self, renames: &Renames) {
        self.talk.renamed(renames);
        self.work_renamed(renames);
        let here = self.here();
        for spot in self.recent.iter_mut().filter(|spot| spot.room == here) {
            spot.who = spot.who.as_ref().map(|who| renames.recipient(who));
        }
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
        let before = self.view;
        marks::turn(ui.ctx());
        if !self.begin_herdr(ui) {
            keys::act(self, ui.ctx());
        }
        self.tend_work(ui.ctx());
        self.tend_board();
        shell::show(self, ui);
        if self.view != before {
            marks::forget(ui.ctx());
        }
        dropping::hint(self, ui.ctx());
        // The key that opened a dialog must not also act in it.
        if already_open {
            crate::overlays::show(self, ui.ctx());
        } else if self.overlay.is_some() {
            ui.ctx().request_repaint();
        }
        self.finish_drop(ui.ctx());
        self.loaded.ask(&mut self.link);
        self.typing = ui.ctx().text_edit_focused();
        self.note_recent();
        self.note_place();
        self.note_read(ui.ctx());
        self.send_marks();
        self.end_herdr(ui.ctx());
        // Durations on screen are in minutes, so this keeps them right.
        ui.ctx().request_repaint_after(Duration::from_secs(30));
    }

    /// Locks the window after a long pause, before the new input does anything.
    fn note_input(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.raw.events.is_empty()) && !self.herdr_keys_came(ctx) {
            return;
        }
        if self.link.touch() >= control::IDLE_MILLIS {
            self.board.setup.leave();
            if self.model.unlocked {
                self.toggle_lock();
            }
        }
    }

    /// Tells the daemon which answers were read.
    fn send_marks(&mut self) {
        for mark in self.inbox.take_marks() {
            if let Err(mark) = self.link.read(mark) {
                self.inbox.keep_marks(vec![mark]);
            }
        }
    }

    /// Attaches files to the message being written to somebody.
    pub(crate) fn attach(&mut self, to: Recipient, files: Vec<PathBuf>) {
        self.talk.attach(&to, files);
        self.write_to(to);
    }

    /// Opens the place where the Human writes to somebody.
    pub(crate) fn write_to(&mut self, to: Recipient) {
        match to {
            // There every agent has a line to write in.
            Recipient::Agent(who) if self.herdr.is_open => self.open_agent(who),
            to => self.open(to),
        }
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
            // A floating window comes and goes with one key. It keeps them.
            _ if self.chrome.is_floating() => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            0 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            count => self.overlay = Some(Overlay::discard(count)),
        }
    }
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

    #[test]
    fn a_floating_window_closes_at_once_and_keeps_what_is_unsent() {
        let ctx = egui::Context::default();
        let folder = tempfile::tempdir().unwrap();
        let options = Options {
            socket: folder.path().join("none.sock"),
            preferences: None,
            downloads: folder.path().into(),
            hotkeys: Vec::new(),
        };
        let mut app = App::new(&ctx, options).unwrap();
        let draft = app.talk.drafts.entry("docs@desk".parse().unwrap());
        draft.or_default().text = "half a thought".into();
        app.close(&ctx);
        assert!(app.overlay.take().is_some(), "asks first");
        app.chrome = Chrome::by_system(false);
        app.close(&ctx);
        assert!(app.overlay.is_none());
    }
}
