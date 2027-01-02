//! The views of the window inside of a pane. They are the window's own, drawn by
//! `views::show`, so whatever is added to one is here as well. The window knows only one
//! open view. So of all panes with a view one is live, and the others keep their place
//! until then.

use eframe::egui::{Context, Id, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use murmur_core::{Address, MachineId, Recipient};
use murmur_proto::ContextOf;

use super::{
    Where,
    actions::Act,
    look,
    menus::About,
    spaces::Tab,
    tree::{Id as PaneId, Pane},
};
use crate::{
    app::{App, View},
    kit::{self, Button},
    names::Renames,
    navigation::Count,
    prefs::Layout,
    share::Open,
    theme::{self, Tone},
    views,
};

/// An open view, and what it is about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub view: View,
    pub trail: Vec<View>,
    /// The agent or group of the chats, and whether it was opened from another view.
    pub talk: Option<Recipient>,
    pub direct: bool,
    pub work: Option<Address>,
    machine: Option<MachineId>,
    task: Option<String>,
    text: Option<ContextOf>,
    shared: Option<Open>,
    /// The page of the room is open, as `Managing` notes it.
    room: Option<bool>,
}

impl Place {
    pub fn of(view: View) -> Self {
        Self {
            view,
            ..Self::default()
        }
    }

    /// What of a place is there again after the window was closed. Of a task or a text
    /// that is its list.
    pub fn checked(view: View, talk: Option<Recipient>, work: Option<Address>) -> Self {
        let is_listed = View::ALL.contains(&view);
        match view {
            View::Work if work.is_some() => Self {
                work,
                ..Self::of(view)
            },
            View::Messages => Self {
                talk,
                ..Self::of(view)
            },
            _ if is_listed => Self::of(view),
            _ => Self::of(view.tab()),
        }
    }

    fn renamed(&mut self, renames: &Renames) {
        self.talk = self.talk.as_ref().map(|who| renames.recipient(who));
        self.work = self.work.as_ref().map(|who| renames.address(who));
    }
}

/// The keyboard of a pane with a view goes here, so that nothing else has it.
fn view_id(pane: PaneId) -> Id {
    Id::unique(("herdr view", pane))
}

impl App {
    /// Whether a view can be seen and not only agents beside each other. While such an
    /// agent is drawn, it is as if there was none.
    pub(crate) fn has_view(&self) -> bool {
        !self.herdr.is_open || (self.herdr.live.is_some() && !self.herdr.draws_agent)
    }

    /// Whether the Inbox is beside the agents, which then has all cards.
    pub(crate) fn has_inbox_beside(&self) -> bool {
        self.herdr.is_open && self.herdr.live.is_some() && self.view == View::Home
    }

    /// Whether an agent of this layout gets the keys. Then only those with Alt are for
    /// the window, since all others are typed.
    pub(crate) fn types_beside(&mut self) -> bool {
        if !self.herdr.is_open || !self.is_arranged() {
            return false;
        }
        let focus = Some(self.tab().focus);
        self.herdr.is_covered() || self.herdr.live != focus
    }

    /// Whether the open view has the line to write to this agent.
    pub(crate) fn has_chat(&self, who: &Address) -> bool {
        let with = Some(Recipient::Agent(who.clone()));
        self.herdr.live.is_some() && self.view == View::Messages && self.talk.selected == with
    }

    /// Whether there is a room, and so a place for panes.
    fn is_arranged(&self) -> bool {
        let status = self.model.status.as_ref();
        status.is_some_and(|status| status.room.is_some())
    }

    fn place_now(&self) -> Place {
        let is = |view| self.view == view;
        Place {
            view: self.view,
            trail: self.trail.clone(),
            talk: self.talk.selected.clone().filter(|_| is(View::Messages)),
            direct: self.talk.direct && is(View::Messages),
            work: self.work.who.clone().filter(|_| is(View::Work)),
            machine: self.machines.open.filter(|_| is(View::Machine)),
            task: self.board.key.clone().filter(|_| is(View::Task)),
            text: is(View::Text).then(|| self.texts.of.clone()),
            shared: self.shares.open.clone().filter(|_| is(View::Shared)),
            room: self.managing.opened(),
        }
    }

    fn apply_place(&mut self, place: Place) {
        (self.view, self.trail) = (place.view, place.trail);
        self.managing.reopen(place.room);
        if self.view == View::Messages {
            self.talk.selected = place.talk;
            self.talk.direct = place.direct;
        }
        match place.work {
            Some(who) => self.turn_work(who),
            None if self.view == View::Work => self.view = View::Agents,
            None => {}
        }
        if place.machine.is_some() {
            self.machines.open = place.machine;
        }
        if place.task.is_some() && place.task != self.board.key {
            self.board.turn(place.task);
        }
        if let Some(of) = place.text {
            self.texts.of = of;
        }
        if place.shared.is_some() {
            self.shares.open = place.shared;
        }
    }

    /// Runs before anything is drawn: the view of the pane with the focus is open, or
    /// else the one that was.
    pub(super) fn tend_views(&mut self) {
        if !self.is_arranged() {
            return;
        }
        if let Some(view) = self.herdr.want_view.take() {
            self.take_view(view);
            self.view = view;
        }
        let focus = self.tab().focus;
        let mut shown = self.visible_panes();
        shown.retain(|pane| pane.place.is_some());
        let find = |id: Option<PaneId>| shown.iter().find(|pane| Some(pane.id) == id);
        let pane = find(Some(focus)).or_else(|| find(self.herdr.live));
        let pane = pane.or_else(|| shown.first());
        let id = pane.map(|pane| pane.id);
        if id == self.herdr.live && (id.is_some() || self.view == View::Home) {
            return;
        }
        self.herdr.live = id;
        let place = pane.and_then(|pane| pane.place.clone());
        self.apply_place(place.unwrap_or_default());
    }

    /// Runs after everything is drawn: the pane knows then what its view shows.
    pub(super) fn keep_place(&mut self) {
        let Some(live) = self.herdr.live.filter(|_| self.is_arranged()) else {
            return;
        };
        let place = self.place_now();
        for tab in &mut self.space().tabs {
            tab.root.change(live, |pane| {
                // It can be empty by now, or have an agent.
                if let Some(kept) = &mut pane.place {
                    *kept = place.clone();
                }
            });
        }
    }

    /// The window opens a view: in the pane that shows one, in an empty one, where that
    /// view already is, or in a new tab. What it is about was chosen by who opens it, and
    /// the pane that was live has its place.
    pub(crate) fn take_view(&mut self, view: View) {
        if std::env::var("ZZ").is_ok() {
            eprintln!(
                "TAKE {view:?} {}",
                std::backtrace::Backtrace::force_capture()
                    .to_string()
                    .lines()
                    .filter(|l| l.contains("murmur_window::"))
                    .take(8)
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        } // ZZ
        if !self.herdr.is_open || self.prefs.layout != Layout::Herdr {
            return;
        }
        if !self.is_arranged() {
            (self.herdr.want_view, self.herdr.live) = (Some(view), None);
            return;
        }
        let live = self.herdr.live;
        let shown = self.visible_panes();
        let now = self.pane_now();
        let has_view = |pane: &&Pane| pane.place.is_some();
        let found = now.iter().find(|pane| pane.is_empty() || has_view(pane));
        let found = found
            .or_else(|| shown.iter().find(|pane| Some(pane.id) == live))
            .or_else(|| shown.iter().find(has_view));
        let id = match found.map(|pane| pane.id) {
            Some(id) => id,
            None => self.tab_for(view),
        };
        self.space().is_fresh = false;
        self.herdr.is_drawer = false;
        let tab = self.tab();
        let is_new = tab.focus != id || live != Some(id);
        tab.focus = id;
        let mut place = Place::of(view);
        tab.root.change(id, |pane| {
            place = pane.place.get_or_insert(place.clone()).clone();
        });
        if live != Some(id) {
            self.herdr.live = Some(id);
            (self.view, self.trail) = (place.view, place.trail);
        }
        if is_new {
            self.give_keys();
            self.shifted();
        }
    }

    /// Goes to the tab that has this view, or to a new one. Returns the pane for it.
    fn tab_for(&mut self, view: View) -> PaneId {
        let in_tab = |tab: &Tab| {
            let panes = tab.root.panes();
            let is_it = |pane: &&&Pane| {
                let place = pane.place.as_ref();
                place.is_some_and(|place| place.view.tab() == view.tab())
            };
            panes.iter().find(is_it).map(|pane| pane.id)
        };
        let tabs = self.space().tabs.iter().enumerate();
        let found = tabs
            .filter_map(|(index, tab)| Some((index, in_tab(tab)?)))
            .next();
        match found {
            Some((index, id)) => {
                self.go_tab(index);
                id
            }
            None => {
                let pane = self.herdr.spaces.pane(None);
                let id = pane.id;
                self.add_tab(pane);
                id
            }
        }
    }

    /// Keeps what panes are about when an agent of the shown room gets another name.
    pub(crate) fn places_renamed(&mut self, renames: &Renames) {
        let id = self.space_id();
        let Some(space) = self.herdr.spaces.all.get_mut(&id) else {
            return;
        };
        for tab in &mut space.tabs {
            tab.root.for_each(&mut |pane| {
                if let Some(place) = &mut pane.place {
                    place.renamed(renames);
                }
            });
        }
    }

    /// What a pane with a view is called, with whom it is about.
    pub(super) fn title_of_place(&self, place: &Place) -> String {
        let name = place.view.name();
        match (&place.talk, &place.work) {
            (Some(Recipient::Agent(who)), _) | (None, Some(who)) => {
                format!("{name}: {}", self.model.words(who))
            }
            (Some(group), _) => format!("{name}: {group}"),
            (None, None) => name.to_owned(),
        }
    }

    /// What is open, for tests: the view, and whether something lies above it.
    #[doc(hidden)]
    pub fn on_screen(&self) -> (View, bool) {
        (self.view, self.overlay.is_some())
    }

    #[doc(hidden)]
    pub fn open_view(&mut self, view: View) {
        self.overlay = None;
        self.go(view);
    }

    /// Everything that the finder offers to do now, and every key, for tests.
    #[doc(hidden)]
    pub fn deeds_and_keys(&self) -> (Vec<&'static str>, Vec<&'static str>) {
        let deeds = crate::actions::now(self).map(|deed| deed.name).collect();
        let keys = crate::keys::all().flat_map(|one| one.presses.split(' '));
        (deeds, keys.collect())
    }

    /// Lets the keys of the window count in its view as it was drawn.
    pub(crate) fn fit_keys(&self, ctx: &Context) {
        // Before it was drawn once, nothing is known.
        let is_drawn = self.herdr.live.is_some() && self.herdr.view_width > 0.0;
        let has_width = self.herdr.is_open && is_drawn;
        theme::set_width(ctx, has_width.then_some(self.herdr.view_width));
    }
}

/// The views that can be opened by themselves, for the list in an empty pane, the
/// sidebar and the menu.
pub fn all() -> impl Iterator<Item = View> {
    View::ALL.into_iter()
}

pub fn menu(app: &App) -> About {
    let one = |view| (Count::of(app, view).label(view), Act::View(view));
    About {
        name: "Views".into(),
        items: all().map(one).collect(),
    }
}

/// Draws the view of a pane.
pub fn show(app: &mut App, ui: &mut Ui, area: Rect, pane: &Pane, title: &str) {
    let is_live = app.herdr.live == Some(pane.id);
    if let Some((id, _)) = app.herdr.takes_keys(ui, pane.id) {
        // What the view has just given it to keeps it, such as the line to write in.
        let focused = ui.ctx().memory(|memory| memory.focused());
        let focused = focused.and_then(|id| ui.ctx().read_response(id));
        if focused.is_none_or(|one| !area.contains_rect(one.rect)) {
            ui.memory_mut(|memory| memory.request_focus(view_id(id)));
        }
        ui.ctx().request_repaint();
    }
    let response = ui.interact(area, view_id(pane.id), Sense::focusable_noninteractive());
    let name = format!("View: {title}");
    response.widget_info(|| WidgetInfo::labeled(Role::Region, true, &name));
    if !is_live {
        return waits(app, ui, area, pane, title);
    }
    let before = theme::set_width(ui.ctx(), Some(area.width()));
    let beside = kit::space_beside(ui, area.width());
    app.width = area.width() - 2.0 * beside;
    app.herdr.view_width = area.width();
    let builder = UiBuilder::new()
        .id_salt("herdr view")
        .max_rect(area.shrink2(vec2(beside, 4.0)));
    let mut inner = ui.new_child(builder);
    inner.set_clip_rect(area.intersect(ui.clip_rect()));
    views::shared::owner::line(app, &mut inner);
    views::show(app, &mut inner);
    theme::set_width(ui.ctx(), before);
}

/// Another pane has the open view.
fn waits(app: &mut App, ui: &mut Ui, area: Rect, pane: &Pane, title: &str) {
    let area = area.shrink2(vec2(look::ch(ui), 4.0));
    let builder = UiBuilder::new().id_salt("waiting view").max_rect(area);
    let mut ui = ui.new_child(builder);
    kit::text(&mut ui, title, theme::medium(theme::BODY), Some(Tone::Warn));
    kit::note(&mut ui, "One view is open at a time. This one waits here.");
    let name = format!("Open {title} here");
    if ui.add(Button::new("Open it here").named(&name)).clicked() {
        app.focus_pane(pane.id, true);
        app.herdr.wants = Some((pane.id, Where::Best));
    }
}
