//! The layout herdr: many agents side by side, in workspaces, tabs and panes,
//! with the keys of the terminal program of that name. It only imitates how that
//! looks and is used. Nothing here is a terminal, and nothing runs a command: a
//! pane shows the work of an agent and what it asks, and what is typed is a
//! message to it.

pub mod actions;
mod bars;
mod chooser;
mod commands;
pub mod dialogs;
mod drawer;
pub mod entry;
mod feed_keys;
mod frame;
mod goto;
mod kept;
mod keys;
pub mod look;
pub use look::use_own_fonts_only;
mod menus;
mod moves;
mod panes;
mod parts;
mod prompt;
mod showing;
mod sidebar;
mod spaces;
pub mod states;
mod tree;
mod views;
mod ways;

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::{Context, Pos2, Ui, vec2};
use murmur_core::Address;
use murmur_proto::{Failure, Reply, Request, Status};

use self::{menus::Menu, spaces::Spaces, states::Agent, tree::Id};
use crate::{
    app::{App, View},
    prefs::Layout,
    theme,
    work::panes::Feeds,
};

pub use frame::show;

/// Which keys count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Usual,
    /// After Ctrl+B.
    Prefix,
    Navigate,
    Resize,
    Copy,
}

/// What of a pane gets the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// The line to write in, or the choices.
    Best,
    /// The work itself, so that nothing is typed.
    Feed,
}

#[derive(Default)]
pub struct Herdr {
    pub is_open: bool,
    spaces: Spaces,
    /// What was kept last.
    saved: Spaces,
    /// Everybody, as of this frame.
    agents: Arc<[Agent]>,
    mode: Mode,
    /// The workspace that is chosen while navigating.
    aim: Option<String>,
    menu: Option<Menu>,
    /// Where a menu opens that a key asked for.
    middle: Pos2,
    /// The window is as small as a phone, where one pane is shown at a time.
    is_small: bool,
    /// The sidebar covers such a window.
    is_drawer: bool,
    /// An agent to show once its room is here.
    want: Option<(String, Address)>,
    /// A room to show in the next frame.
    goes: Option<String>,
    /// The pane that gets the keyboard next.
    wants: Option<(Id, Where)>,
    /// The tab that is open has to be scrolled to.
    shows_tab: bool,
    /// How far the tabs are scrolled.
    tabs_at: f32,
    /// How high the cards and the prompt of a pane were.
    heights: HashMap<Id, (f32, f32)>,
    /// What decides where the buttons of the cards are.
    places: u64,
    had_overlay: bool,
    /// The open dialog has been drawn before.
    has_dialog: bool,
    /// An empty pane had the keyboard in the last frame.
    is_choosing: bool,
    /// The pane whose view is open.
    live: Option<Id>,
    /// How wide that was drawn.
    view_width: f32,
    /// A view to open once the room is here.
    want_view: Option<View>,
    /// The pane of an agent is drawn now.
    draws_agent: bool,
    pub feeds: Feeds,
    others: Others,
}

/// The status of the rooms that are not shown.
#[derive(Default)]
struct Others {
    known: HashMap<String, Arc<Status>>,
    /// Those that are still to be asked in this round.
    left: Vec<String>,
    asked: Option<(u64, String)>,
    next: Option<Instant>,
}

const OTHERS_EVERY: Duration = Duration::from_secs(20);

impl Herdr {
    /// Whether the lists of a small window are over its pane.
    pub fn is_covered(&self) -> bool {
        self.is_small && self.is_drawer
    }

    /// Whether a pane gets the keyboard now, and what of it. A click takes it
    /// from everything else, so it is given only after that.
    fn takes_keys(&mut self, ui: &Ui, pane: Id) -> Option<(Id, Where)> {
        if ui.input(|input| input.pointer.any_click()) {
            ui.ctx().request_repaint();
            return None;
        }
        self.wants.take_if(|(wants, _)| *wants == pane)
    }
}

impl App {
    /// Called once, when the window opens.
    pub(crate) fn start_herdr(mut self, ctx: &Context) -> Self {
        ctx.add_plugin(keys::Grabber::default());
        self.herdr.spaces = kept::load(self.options.preferences.as_deref());
        self.herdr.saved = self.herdr.spaces.clone();
        if self.prefs.layout == Layout::Herdr {
            self.view = View::Home;
            self.opening = None;
            self.herdr.is_open = true;
            look::install(ctx);
            self.give_keys();
        }
        self
    }

    /// Runs before anything of a frame is drawn.
    pub(crate) fn begin_herdr(&mut self, ui: &mut Ui) {
        let is_open = self.prefs.layout == Layout::Herdr;
        if self.herdr.is_open != is_open {
            self.herdr.is_open = is_open;
            match is_open {
                true => look::install(ui.ctx()),
                false => theme::install(ui.ctx()),
            }
            ui.set_style(ui.ctx().global_style());
        }
        if !is_open {
            return;
        }
        self.herdr.is_small = theme::is_small(ui);
        let all = ui.ctx().content_rect();
        self.herdr.middle = all.min + all.size() * vec2(0.33, 0.25);
        if let Some(goes) = self.herdr.goes.take() {
            self.remember_status();
            self.switch(ui.ctx(), &goes);
        }
        if self.model.status.is_some() {
            self.herdr.agents = self.every_agent().into();
            self.arrange();
            self.show_wanted();
            self.tend_views();
            self.keep_keys();
        } else {
            self.herdr.agents = Arc::default();
        }
        let had_overlay = std::mem::replace(&mut self.herdr.had_overlay, self.overlay.is_some());
        if had_overlay && self.overlay.is_none() && self.herdr.wants.is_none() {
            self.give_keys();
        }
        self.herdr.has_dialog &= self.overlay.is_some();
        self.herdr_keys(ui.ctx());
        self.herdr_shortcuts(ui.ctx());
        self.herdr.is_choosing = false;
    }

    /// Runs after everything is drawn.
    pub(crate) fn end_herdr(&mut self, ctx: &Context) {
        if self.herdr.is_open && self.prefs.layout == Layout::Herdr {
            self.keep_place();
        }
        self.note_grabbing(ctx);
        let is_open = self.prefs.layout == Layout::Herdr;
        if self.herdr.is_open != is_open || self.herdr.goes.is_some() {
            ctx.request_repaint();
        }
        if !self.herdr.is_open {
            return;
        }
        self.keep_spaces();
        self.look_at_others(ctx);
    }

    /// Notes every change at once, since the window can end at any time.
    fn keep_spaces(&mut self) {
        let known: Vec<_> = self.rooms().iter().map(|s| s.id.clone()).collect();
        if !known.is_empty() {
            self.herdr.spaces.all.retain(|id, _| known.contains(id));
        }
        // A border that is being dragged changes with every movement.
        if self.herdr.spaces != self.herdr.saved {
            self.herdr.saved = self.herdr.spaces.clone();
            if let Some(preferences) = &self.options.preferences {
                // It is a convenience, so a full disk is no reason to complain.
                let _ = kept::save(preferences, &self.herdr.spaces);
            }
        }
    }

    /// Nothing of the agents stays when the layout is left. The open view stays.
    pub(crate) fn leave_herdr(&mut self) {
        self.keep_place();
        self.herdr.live = None;
        self.herdr.feeds = Feeds::default();
        self.herdr.mode = Mode::Usual;
        self.herdr.menu = None;
        self.herdr.is_drawer = false;
        self.link.control.work.show(false);
    }

    /// So that the workspace that is left keeps the states of its agents.
    fn remember_status(&mut self) {
        if let Some(status) = self.model.status.clone() {
            let left = self.space_id();
            self.herdr.others.known.insert(left, status);
        }
    }

    /// Asks the rooms that are not shown, one after the other.
    fn look_at_others(&mut self, ctx: &Context) {
        if !self.model.is_online() || self.herdr.others.asked.is_some() {
            return;
        }
        let now = Instant::now();
        if self.herdr.others.left.is_empty() {
            if self.herdr.others.next.is_some_and(|next| now < next) {
                return;
            }
            let others = self.rooms().iter().filter(|room| !room.is_shown);
            let others: Vec<_> = others.map(|room| room.id.clone()).collect();
            let here = self.space_id();
            let known = &mut self.herdr.others.known;
            known.retain(|id, _| others.contains(id) || *id == here);
            self.herdr.others.left = others;
            self.herdr.others.next = Some(now + OTHERS_EVERY);
            ctx.request_repaint_after(OTHERS_EVERY);
        }
        if let Some(id) = self.herdr.others.left.pop() {
            let asked = self.link.ask_in(Some(id.clone()), Request::Status);
            self.herdr.others.asked = asked.map(|asked| (asked, id));
        }
    }

    /// Takes an answer about another room. Gives back what is not one.
    pub(crate) fn others_answered(
        &mut self,
        ctx: &Context,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let others = &mut self.herdr.others;
        let Some((_, room)) = others.asked.take_if(|(asked, _)| *asked == id) else {
            return Some(result);
        };
        // The last known state stays, and the next round asks again.
        if let Ok(Reply::Status(status)) = result {
            others.known.insert(room, Arc::new(status));
        }
        ctx.request_repaint();
        None
    }

    /// Another room is shown, so what was asked before gets no answer.
    pub(crate) fn herdr_reconnected(&mut self) {
        self.herdr.feeds = Feeds::default();
        self.herdr.others.asked = None;
        self.herdr.others.left.clear();
        self.herdr.others.next = None;
        self.give_keys();
    }
}
