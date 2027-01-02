//! What is arranged: a workspace for each room, its tabs and their panes.
//! Closing any of it ends nothing.

use std::collections::BTreeMap;

use murmur_core::MachineId;

use super::tree::{Cut, Id, Node, Pane, Shown};

/// How wide the sidebar is, in letters.
pub const LEAST_WIDTH: f32 = 18.0;
pub const USUAL_WIDTH: f32 = 26.0;
pub const MOST_WIDTH: f32 = 36.0;

/// How the states of agents are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marks {
    #[default]
    Dots,
    Symbols,
}

/// How the agents are sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Grouped,
    Priority,
}

impl Sort {
    pub fn word(self) -> &'static str {
        match self {
            Self::Grouped => "grouped",
            Self::Priority => "priority",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub name: String,
    pub root: Node,
    pub focus: Id,
    pub zoom: bool,
}

impl Tab {
    pub fn new(pane: Pane) -> Self {
        Self {
            name: String::new(),
            focus: pane.id,
            root: Node::Pane(pane),
            zoom: false,
        }
    }

    /// Its name, or else its place.
    pub fn label(&self, index: usize) -> String {
        match self.name.is_empty() {
            true => (index + 1).to_string(),
            false => self.name.clone(),
        }
    }

    pub fn shows(&self, agent: &Shown) -> Option<Id> {
        let panes = self.root.panes();
        let found = panes.iter().find(|pane| pane.shows.as_ref() == Some(agent));
        found.map(|pane| pane.id)
    }
}

/// The arrangement of one room.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    /// What the Human calls it here, or nothing.
    pub label: String,
    pub tab: usize,
    pub tabs: Vec<Tab>,
    /// Nothing was arranged yet, so the first agent goes in by itself.
    pub is_fresh: bool,
}

impl Space {
    /// Where an agent is shown: the tab and the pane. The open tab counts first.
    pub fn place_of(&self, agent: &Shown) -> Option<(usize, Id)> {
        let order = std::iter::once(self.tab).chain(0..self.tabs.len());
        order
            .filter_map(|index| Some((index, self.tabs.get(index)?.shows(agent)?)))
            .next()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spaces {
    pub width: f32,
    pub has_sidebar: bool,
    /// Whether the sidebar lists the views.
    pub has_views: bool,
    /// How much of the sidebar the workspaces get.
    pub share: f32,
    pub marks: Marks,
    pub sort: Sort,
    /// By room.
    pub all: BTreeMap<String, Space>,
    last: Id,
}

impl Default for Spaces {
    fn default() -> Self {
        Self {
            width: USUAL_WIDTH,
            has_sidebar: true,
            has_views: true,
            share: 0.5,
            marks: Marks::default(),
            sort: Sort::default(),
            all: BTreeMap::new(),
            last: 0,
        }
    }
}

impl Spaces {
    pub fn next_id(&mut self) -> Id {
        self.last += 1;
        self.last
    }

    pub fn pane(&mut self, shows: Option<Shown>) -> Pane {
        Pane {
            id: self.next_id(),
            shows,
            place: None,
            name: String::new(),
        }
    }

    /// Makes sure that a room has a tab, and returns its arrangement.
    pub fn open(&mut self, room: &str) -> &mut Space {
        let is_empty = self.all.get(room).is_none_or(|s| s.tabs.is_empty());
        let tab = is_empty.then(|| Tab::new(self.pane(None)));
        let space = self.all.entry(room.to_owned()).or_default();
        if let Some(tab) = tab {
            space.tabs.push(tab);
            space.is_fresh = true;
        }
        space.tab = space.tab.min(space.tabs.len() - 1);
        space
    }

    /// Splits a pane, and returns the new one.
    pub fn split(&mut self, room: &str, id: Id, cut: Cut) -> Id {
        let (split, fresh) = (self.next_id(), self.pane(None));
        let space = self.open(room);
        let index = space.tab;
        if let Some(tab) = space.tabs.get_mut(index) {
            tab.root.split_at(id, cut, split, &fresh);
            tab.zoom = false;
            tab.focus = fresh.id;
        }
        fresh.id
    }
}

pub fn hex(machine: &MachineId) -> String {
    machine.0.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn from_hex(text: &str) -> Option<MachineId> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut id = [0; 32];
    for (byte, at) in id.iter_mut().zip((0..64).step_by(2)) {
        *byte = u8::from_str_radix(&text[at..at + 2], 16).ok()?;
    }
    Some(MachineId(id))
}
