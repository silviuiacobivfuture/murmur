//! What the Human can do with workspaces, tabs and panes. All of it only
//! changes what is shown: agents and rooms go on, whatever is closed here.

use super::{
    Mode,
    dialogs::Dialog,
    moves::stepped,
    states::SpaceInfo,
    tree::{Cut, Id},
    views,
};
use murmur_core::Recipient;

use crate::{
    app::{App, View},
    overlays::{Overlay, finder::Finder},
    prefs::Layout,
    views::agent_acts::Menu,
};

/// Everything that a key, a menu or the list of keys can do. Without a place it
/// is about what is open.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Keys,
    Settings,
    Detach,
    Reload,
    Waiting,
    Sidebar,
    Enter(Mode),
    Goto,
    NewSpace,
    RenameSpace(Option<String>),
    CloseSpace(Option<String>),
    NewTab,
    RenameTab(Option<usize>),
    StepTab(bool),
    CloseTab(Option<usize>),
    Split(Cut, Option<Id>),
    Cycle(bool),
    Zoom(Option<Id>),
    Resize(Id),
    RenamePane(Option<Id>),
    ClearName(Id),
    Another(Id),
    SwapWith(Id),
    ClosePane(Option<Id>),
    /// Opens the page of the agent of a pane.
    Page(Option<Id>),
    /// The menu of that agent.
    More(Id),
    Find,
    Views,
    View(View),
    Lock,
}

impl App {
    pub(crate) fn herdr_act(&mut self, act: Act) {
        match act {
            Act::Keys => self.open_dialog(Dialog::keys()),
            Act::Settings => self.open_dialog(Dialog::Settings),
            Act::Detach => self.set_layout(Layout::Murmur),
            Act::Reload if self.model.is_online() => {
                let words = "murmur is connected. Nothing has to be loaded again";
                self.notices.refused(words.into());
            }
            Act::Reload => self.link.retry(),
            Act::Waiting => self.open_waiting(),
            Act::Sidebar => self.toggle_sidebar(),
            Act::Enter(mode) => self.set_mode(mode),
            Act::Goto => self.open_dialog(Dialog::goto()),
            Act::NewSpace => self.open_dialog(Dialog::NewSpace),
            Act::RenameSpace(id) => {
                if let Some(space) = self.space_info(id) {
                    self.open_dialog(Dialog::rename_space(&space));
                }
            }
            Act::CloseSpace(id) => {
                if let Some(space) = self.space_info(id) {
                    let kept = self.herdr.spaces.all.get(&space.id);
                    let tabs = kept.map_or(&[][..], |space| &space.tabs);
                    let panes = tabs.iter().map(|tab| tab.root.panes().len()).sum();
                    self.open_dialog(Dialog::close_space(&space, panes));
                }
            }
            Act::NewTab => {
                let pane = self.herdr.spaces.pane(None);
                self.add_tab(pane);
            }
            Act::RenameTab(index) => {
                let space = self.space();
                let index = index.unwrap_or(space.tab);
                if let Some(tab) = space.tabs.get(index) {
                    let dialog = Dialog::rename_tab(index, &tab.name);
                    self.open_dialog(dialog);
                }
            }
            Act::StepTab(is_next) => {
                let space = self.space();
                let (now, count) = (space.tab, space.tabs.len());
                self.go_tab(stepped(now, count, is_next));
            }
            Act::CloseTab(index) => self.close_tab(index),
            Act::Split(cut, id) => self.split_pane(cut, id),
            Act::Cycle(is_next) => {
                let tab = self.tab();
                let panes: Vec<_> = tab.root.panes().iter().map(|pane| pane.id).collect();
                let now = panes.iter().position(|id| *id == tab.focus).unwrap_or(0);
                if let Some(id) = panes.get(stepped(now, panes.len(), is_next)) {
                    self.focus_pane(*id, true);
                }
            }
            Act::Zoom(id) => self.zoom_pane(id),
            Act::Resize(id) => {
                self.focus_pane(id, false);
                self.set_mode(Mode::Resize);
            }
            Act::RenamePane(id) => {
                let id = id.unwrap_or(self.tab().focus);
                if let Some(pane) = self.tab().root.pane(id) {
                    let dialog = Dialog::rename_pane(id, &pane.name);
                    self.open_dialog(dialog);
                }
            }
            Act::ClearName(id) => self.tab().root.change(id, |pane| pane.name.clear()),
            Act::Another(id) => {
                self.tab()
                    .root
                    .change(id, |pane| (pane.shows, pane.place) = (None, None));
                self.focus_pane(id, true);
                self.shifted();
            }
            Act::SwapWith(id) => self.swap_panes(Some(id)),
            Act::ClosePane(id) => self.close_pane(id),
            Act::Page(id) => {
                if let Some(id) = id {
                    self.focus_pane(id, false);
                }
                match self.pane_now().and_then(|pane| self.who_in(&pane)) {
                    Some(who) => self.open_work(who),
                    None => self.notices.refused("This pane has no agent".into()),
                }
            }
            Act::More(id) => {
                let pane = self.tab().root.pane(id).cloned();
                if let Some(who) = pane.and_then(|pane| self.who_in(&pane)) {
                    self.moving.menu = Some(Menu::at(Recipient::Agent(who), self.herdr.middle));
                }
            }
            Act::Find => self.overlay = Some(Overlay::Finder(Finder::go_to())),
            Act::Views => {
                let (all, at) = (views::menu(self), self.herdr.middle);
                self.open_menu(all, at);
            }
            Act::View(view) => self.go_to_tab(view),
            Act::Lock => self.toggle_lock(),
        }
    }

    pub(crate) fn open_dialog(&mut self, dialog: Dialog) {
        self.herdr.mode = Mode::Usual;
        self.overlay = Some(Overlay::Herdr(dialog));
    }

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        self.herdr.aim = (mode == Mode::Navigate).then(|| self.space_id());
        self.herdr.mode = mode;
    }

    fn space_info(&self, id: Option<String>) -> Option<SpaceInfo> {
        let id = id.unwrap_or_else(|| self.space_id());
        self.all_spaces().into_iter().find(|space| space.id == id)
    }

    fn toggle_sidebar(&mut self) {
        if self.herdr.is_small {
            self.herdr.is_drawer = !self.herdr.is_drawer;
        } else {
            self.herdr.spaces.has_sidebar = !self.herdr.spaces.has_sidebar;
        }
        self.shifted();
    }

    /// Opens one of the two layouts, and the window opens in it again.
    pub(crate) fn set_layout(&mut self, layout: Layout) {
        if self.prefs.layout == layout {
            return;
        }
        self.prefs.layout = layout;
        self.save_prefs();
        self.leave_herdr();
        if layout == Layout::Herdr {
            self.view = View::Home;
            self.trail.clear();
            self.give_keys();
        }
    }
}
