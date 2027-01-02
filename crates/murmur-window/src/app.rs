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
    given::Given,
    herdr::Herdr,
    inbox::Inbox,
    keys,
    kit::marks,
    link::{Link, Update},
    loaded::Loaded,
    machines::Machines,
    manage::Managing,
    model::{Follow, Model},
    moving::Moving,
    names::Renames,
    notices::Notices,
    overlays::Overlay,
    place::{Place, Spot},
    prefs::Prefs,
    reads::Reads,
    results::Pending,
    router::Router,
    seek::Seek,
    share::Shares,
    shell,
    sounds::Presence,
    text,
    texts::Texts,
    theme,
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
    /// What was read in each conversation, in every room.
    pub(crate) reads: Reads,
    pub(crate) overlay: Option<Overlay>,
    pub(crate) prefs: Prefs,
    pub(crate) options: Options,
    pub(crate) talk: Talk,
    pub(crate) router: Router,
    pub(crate) presence: Presence,
    pub(crate) clips: Clips,
    pub(crate) work: Work,
    pub(crate) machines: Machines,
    pub(crate) logs: crate::logs::Logs,
    pub(crate) board: Board,
    pub(crate) seek: Seek,
    pub(crate) shares: Shares,
    pub(crate) texts: Texts,
    pub(crate) herdr: Herdr,
    pub(crate) drag: Drag,
    pub(crate) given: Given,
    pub(crate) moving: Moving,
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
        ctx.add_plugin(crate::icons::Copies);
        let prefs = Prefs::load(options.preferences.as_deref());
        ctx.set_theme(prefs.theme);
        let kept = options.preferences.as_deref();
        let mut elsewhere = kept.map(drafts::take).unwrap_or_default();
        let place = Place::load(kept);
        let talk = place.open(&mut elsewhere);
        let router = kept.map(Router::load).unwrap_or_default();
        let texts = kept.map(Texts::take).unwrap_or_default();
        let room = place.room.clone();
        let given = Given::new(kept);
        let drafts = elsewhere.values().chain([&talk]);
        let drafts = drafts.flat_map(|talk| talk.drafts.values());
        let drafts = drafts.chain([&router.draft]);
        given.clean(drafts.flat_map(|draft| draft.files.clone()).collect());
        crate::viewer::clean(crate::viewer::folder(kept));
        Ok(Self {
            link: Link::start(&options, room.clone(), ctx.clone())?,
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
                View::Machine => View::Machines,
                View::Shared => View::Rooms,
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
            reads: Reads::load(kept),
            overlay: None,
            prefs,
            options,
            talk,
            router,
            presence: Presence::default(),
            clips: Clips::default(),
            work: Work::default(),
            machines: Machines::default(),
            logs: crate::logs::Logs::default(),
            board: Board::default(),
            seek: Seek::default(),
            shares: Shares::default(),
            texts,
            herdr: Herdr::default(),
            drag: Drag::default(),
            given,
            moving: Moving::default(),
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
                    && let Some(result) = self.seek_answered(id, result)
                    && let Some(result) = self.machine_answered(id, result)
                    && let Some(result) = self.logs_answered(id, result)
                    && let Some(result) = self.viewer_answered(ctx, id, result)
                    && let Some(result) = self.share_answered(id, result)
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
                Follow::Report(failure) => {
                    let status = self.model.status.as_deref();
                    self.notices.reported(failure, status);
                }
                Follow::Renamed(renames) => self.renamed(&renames),
            }
            if let Some(status) = &self.model.status {
                self.notices.settle(status);
            }
            self.note_room();
            self.note_visit();
            cards::settle(self);
            self.share_is_stale();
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
        self.reads.renamed(&self.here(), renames);
        self.work_renamed(renames);
        self.places_renamed(renames);
        let here = self.here();
        for spot in self.recent.iter_mut().filter(|spot| spot.room == here) {
            spot.who = spot.who.as_ref().map(|who| renames.recipient(who));
        }
        if let Some(overlay) = &mut self.overlay {
            overlay.renamed(renames);
        }
        for action in self.pending.values_mut() {
            if let Action::Send(recipient) | Action::Reword(recipient) = &mut action.action {
                *recipient = renames.recipient(recipient);
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.update(ui.ctx());
        self.note_input(ui.ctx());
        self.tell_presence(ui.ctx());
        self.watch_drag(ui.ctx());
        self.watch_moving(ui.ctx());
        self.watch_tasks(ui.ctx());
        let already_open = self.overlay.is_some();
        let before = self.view;
        marks::turn(ui.ctx());
        theme::fit(ui.ctx());
        self.begin_herdr(ui);
        self.fit_keys(ui.ctx());
        keys::act(self, ui.ctx());
        theme::set_width(ui.ctx(), None);
        self.tend_work(ui.ctx());
        self.tend_board();
        self.tend_machines(ui.ctx());
        self.tend_shares(ui.ctx());
        shell::show(self, ui);
        if self.view != before {
            marks::forget(ui.ctx());
        }
        dropping::hint(self, ui.ctx());
        self.show_moving(ui.ctx());
        self.show_lifted(ui.ctx());
        // The key that opened a dialog must not also act in it.
        if already_open || self.overlay.is_none() {
            crate::overlays::show(self, ui.ctx());
        } else {
            crate::overlays::opens(self, ui.ctx());
            ui.ctx().request_repaint();
        }
        self.finish_drop(ui.ctx());
        self.loaded.ask(&mut self.link);
        if let Some(copy) = self.talk.copy.take() {
            ui.ctx().copy_text(copy);
        }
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

    /// Attaches files to the message being written to somebody.
    pub(crate) fn attach(&mut self, to: Recipient, files: Vec<PathBuf>) {
        if self.tell_closed(&to) {
            return;
        }
        self.talk.attach(&to, files);
        self.write_to(to);
    }

    /// Opens the place where the Human writes to somebody.
    pub(crate) fn write_to(&mut self, to: Recipient) {
        match to {
            // There every agent has a line to write in, but an open chat stays.
            Recipient::Agent(who) if self.herdr.is_open && !self.has_chat(&who) => {
                self.open_agent(who);
            }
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
}

#[cfg(test)]
mod tests;
