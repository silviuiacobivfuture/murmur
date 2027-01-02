//! Moves the focus, splits and closes panes, and goes from tab to tab.

use super::{
    Where,
    spaces::Tab,
    tree::{Cut, Id, MOST_PANES, Pane, Shown, Way},
};
use crate::app::App;

impl App {
    /// After panes moved, a card can be under the pointer that was meant for
    /// something else.
    pub(crate) fn shifted(&mut self) {
        self.talk.cards.moved();
    }

    pub(crate) fn focus_pane(&mut self, id: Id, wants_keys: bool) {
        let is_single = self.is_single();
        let tab = self.tab();
        if tab.focus != id && tab.root.pane(id).is_some() {
            tab.focus = id;
            // Zoomed, or on a small window, another pane takes the place.
            if is_single {
                self.shifted();
            }
        }
        if wants_keys {
            self.give_keys();
        }
    }

    /// Gives the keyboard to the pane: to its line to write in, or its choices.
    pub(crate) fn give_keys(&mut self) {
        self.herdr.wants = Some((self.tab().focus, Where::Best));
    }

    /// The pane that was to get the keyboard can be gone, such as the one from
    /// before the room was known.
    pub(crate) fn keep_keys(&mut self) {
        let wanted = self.herdr.wants;
        if wanted.is_some_and(|(id, _)| self.tab().root.pane(id).is_none()) {
            self.give_keys();
        }
    }

    pub(crate) fn split_pane(&mut self, cut: Cut, id: Option<Id>) {
        let tab = self.tab();
        let id = id.unwrap_or(tab.focus);
        if tab.root.panes().len() >= MOST_PANES {
            let full = format!("A tab has room for {MOST_PANES} panes. Open a new tab");
            return self.notices.done(full, None);
        }
        let space = self.space_id();
        self.herdr.spaces.split(&space, id, cut);
        self.give_keys();
        self.shifted();
    }

    pub(crate) fn focus_way(&mut self, way: Way) {
        if self.is_single() {
            return;
        }
        let tab = self.tab();
        if let Some(next) = tab.root.neighbour(tab.focus, way) {
            self.focus_pane(next, true);
        }
    }

    pub(crate) fn swap_way(&mut self, way: Way) {
        let tab = self.tab();
        let other = tab.root.neighbour(tab.focus, way);
        self.swap_panes(other);
    }

    pub(crate) fn swap_panes(&mut self, other: Option<Id>) {
        let tab = self.tab();
        if let Some(other) = other {
            tab.root.swap(tab.focus, other);
            self.shifted();
        }
    }

    pub(crate) fn resize_way(&mut self, way: Way) {
        let tab = self.tab();
        tab.root.resize(tab.focus, way);
        self.shifted();
    }

    pub(crate) fn zoom_pane(&mut self, id: Option<Id>) {
        let tab = self.tab();
        if tab.root.panes().len() < 2 {
            return;
        }
        let id = id.unwrap_or(tab.focus);
        tab.zoom = tab.focus != id || !tab.zoom;
        tab.focus = id;
        self.give_keys();
        self.shifted();
    }

    /// Says who goes on, since closing looks like ending.
    fn goes_on(&mut self, panes: &[Pane]) {
        let who = panes.iter().filter_map(|pane| self.who_in(pane));
        let names: Vec<_> = who
            .filter(|who| self.model.agent(who).is_some())
            .map(|who| self.model.words(&who))
            .collect();
        let who = match &names[..] {
            [] => return,
            [name] => format!("{name} goes on"),
            names => format!("{} agents go on", names.len()),
        };
        let done = format!("Closed only the view. {who}");
        self.notices.done(done, None);
    }

    pub(crate) fn close_pane(&mut self, id: Option<Id>) {
        let tab = self.tab();
        let id = id.unwrap_or(tab.focus);
        let panes: Vec<_> = tab.root.panes().into_iter().cloned().collect();
        let Some(place) = panes.iter().position(|pane| pane.id == id) else {
            return;
        };
        if panes.len() == 1 {
            return self.close_tab(None);
        }
        if let Some(root) = tab.root.clone().without(id) {
            tab.root = root;
        }
        tab.zoom &= panes.len() > 2;
        if tab.focus == id {
            tab.focus = panes[if place == 0 { 1 } else { place - 1 }].id;
        }
        self.goes_on(&panes[place..=place]);
        self.give_keys();
        self.shifted();
    }

    pub(crate) fn fill_pane(&mut self, id: Id, agent: Shown) {
        let tab = self.tab();
        tab.root
            .change(id, |pane| (pane.shows, pane.place) = (Some(agent), None));
        tab.focus = id;
        self.herdr.is_drawer = false;
        self.give_keys();
        self.shifted();
    }

    pub(crate) fn go_tab(&mut self, index: usize) {
        let space = self.space();
        if index >= space.tabs.len() {
            return;
        }
        space.tab = index;
        self.herdr.shows_tab = true;
        self.herdr.is_drawer = false;
        self.give_keys();
        self.shifted();
    }

    pub(crate) fn add_tab(&mut self, pane: Pane) {
        let space = self.space();
        let index = space.tab + 1;
        space.tabs.insert(index, Tab::new(pane));
        self.go_tab(index);
    }

    pub(crate) fn close_tab(&mut self, index: Option<usize>) {
        let space = self.space();
        let index = index.unwrap_or(space.tab);
        if index >= space.tabs.len() {
            return;
        }
        let tab = space.tabs.remove(index);
        let now = if space.tab > index {
            space.tab - 1
        } else {
            space.tab
        };
        // A workspace always has a tab, as its room goes on.
        if space.tabs.is_empty() {
            let pane = self.herdr.spaces.pane(None);
            self.herdr
                .spaces
                .all
                .entry(self.space_id())
                .or_default()
                .tabs = vec![Tab::new(pane)];
        }
        let panes: Vec<_> = tab.root.panes().into_iter().cloned().collect();
        self.goes_on(&panes);
        let last = self.space().tabs.len() - 1;
        self.go_tab(now.min(last));
    }

    /// Forgets how a workspace is arranged, and nothing else.
    pub(crate) fn close_space(&mut self, id: &str) {
        self.herdr.spaces.all.remove(id);
        self.arrange();
        self.give_keys();
        self.shifted();
    }
}

/// The next place or the one before, around the ends.
pub fn stepped(now: usize, count: usize, is_next: bool) -> usize {
    let count = count.max(1);
    match is_next {
        true => (now + 1) % count,
        false => (now + count - 1) % count,
    }
}
