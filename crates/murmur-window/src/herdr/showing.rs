//! What the arrangement of the shown room has, and how an agent gets a place
//! in it.

use murmur_core::{Address, Recipient};
use murmur_proto::{InboxItem, Waiting};

use super::{
    dialogs::Dialog,
    spaces::{Sort, Space, Tab},
    states::sorted,
    tree::{Pane, Shown},
};
use crate::{
    app::{App, View},
    inbox::{answerer, key_of},
    whose::Named,
};

impl App {
    /// The arrangement of the shown room.
    pub(crate) fn space(&mut self) -> &mut Space {
        let id = self.space_id();
        self.herdr.spaces.open(&id)
    }

    pub(crate) fn tab(&mut self) -> &mut Tab {
        let space = self.space();
        let index = space.tab;
        &mut space.tabs[index]
    }

    /// Calls a workspace something else in this window only.
    pub(crate) fn name_space(&mut self, id: &str, name: String) {
        let spaces = &mut self.herdr.spaces.all;
        spaces.entry(id.to_owned()).or_default().label = name;
    }

    pub(crate) fn pane_now(&mut self) -> Option<Pane> {
        let tab = self.tab();
        tab.root.pane(tab.focus).cloned()
    }

    /// Fills the first pane with the agent that matters most, once, and keeps
    /// every pane with its agent when that gets another name.
    pub(crate) fn arrange(&mut self) {
        let id = self.space_id();
        if self.space().is_fresh {
            let agents = self.herdr.agents.clone();
            let first = sorted(&agents, Sort::Priority)
                .into_iter()
                .find(|agent| agent.room == id);
            if let Some(first) = first {
                let shown = first.shown.clone();
                let space = self.space();
                space.is_fresh = false;
                let tab = &mut space.tabs[0];
                tab.root.change(tab.focus, |pane| pane.shows = Some(shown));
            }
        }
        let names = &self.model.names;
        let Some(space) = self.herdr.spaces.all.get_mut(&id) else {
            return;
        };
        for tab in &mut space.tabs {
            tab.root.for_each(&mut |pane| {
                if let Some(shown) = &mut pane.shows {
                    shown.agent = names.now(shown.machine, &shown.agent);
                }
            });
        }
    }

    /// Shows another workspace, in the next frame.
    pub(crate) fn go_space(&mut self, id: &str) {
        if id != self.space_id() {
            if let Some(reason) = self.must_stay() {
                return self.notices.done(reason.into(), None);
            }
            self.herdr.goes = Some(id.to_owned());
        }
        self.herdr.is_drawer = false;
        self.shifted();
    }

    /// Shows an agent: where it already is, in the pane that is empty, or in a
    /// new tab.
    pub(crate) fn show_in_herdr(&mut self, space: &str, who: &Address) {
        if space != self.space_id() {
            if self.must_stay().is_none() {
                self.herdr.want = Some((space.to_owned(), who.clone()));
            }
            return self.go_space(space);
        }
        let Some((machine, agent)) = self.model.agent(who) else {
            let gone = format!("{who} is not enabled now");
            return self.notices.done(gone, None);
        };
        let shown = Shown {
            machine: machine.id,
            agent: agent.name.clone(),
        };
        self.herdr.is_drawer = false;
        let space = self.space();
        let now = space.tab;
        if let Some((index, pane)) = space.place_of(&shown) {
            if index != now {
                self.go_tab(index);
            }
            // A zoomed tab goes on showing one pane, as in herdr.
            self.focus_pane(pane, true);
        } else if let Some(pane) = self.pane_now().filter(Pane::is_empty) {
            self.fill_pane(pane.id, shown);
        } else {
            let pane = self.herdr.spaces.pane(Some(shown));
            self.add_tab(pane);
        }
    }

    /// Shows the agent for which another room had to open first.
    pub(crate) fn show_wanted(&mut self) {
        if self.model.status.is_none() {
            return;
        }
        let here = self.space_id();
        if let Some((_, who)) = self.herdr.want.take_if(|(space, _)| *space == here) {
            self.show_in_herdr(&here, &who);
        }
    }

    /// Goes to the oldest thing that waits, wherever it is.
    pub(crate) fn open_waiting(&mut self) {
        if let Some(entry) = self.inbox.open().first() {
            return self.open_entry(entry);
        }
        let answers = self.inbox.new_answers();
        if answers.first().is_some_and(InboxItem::is_of_router) {
            return self.go(View::Router);
        }
        let first = answers.first().and_then(|entry| {
            let Recipient::Agent(who) = answerer(self, entry)?.0 else {
                return None;
            };
            Some((self.space_of(entry), who))
        });
        match first {
            Some((space, who)) => self.show_in_herdr(&space, &who),
            None => self.notices.done("Nothing waits for you".into(), None),
        }
    }

    pub(crate) fn space_of(&self, entry: &InboxItem) -> String {
        match self.is_here(&entry.room) {
            true => self.space_id(),
            false => entry.room.clone(),
        }
    }

    pub(crate) fn open_entry(&mut self, entry: &InboxItem) {
        let who = match &entry.what {
            Waiting::Leaderless { .. } => None,
            _ => self.concerns(entry),
        };
        let is_known =
            |who: &Address| !self.is_here(&entry.room) || self.model.agent(who).is_some();
        match who.filter(is_known) {
            Some(who) => self.show_in_herdr(&self.space_of(entry), &who),
            None => self.open_dialog(Dialog::Card(key_of(entry))),
        }
    }

    /// The title of what a pane shows, or the name that it was given.
    pub(crate) fn pane_title(&self, pane: &Pane) -> String {
        if !pane.name.is_empty() {
            return pane.name.clone();
        }
        if let Some(place) = &pane.place {
            return self.title_of_place(place);
        }
        self.who_in(pane)
            .map_or_else(|| "empty".into(), |who| self.model.words(&who))
    }

    /// The same as it is written over the pane: the title and the machine.
    pub(crate) fn pane_named(&self, pane: &Pane) -> Named {
        let mut named = match self.who_in(pane) {
            Some(who) => self.model.named(&who),
            None => Named {
                title: self.pane_title(pane),
                place: None,
            },
        };
        if !pane.name.is_empty() {
            named.title = pane.name.clone();
        }
        named
    }

    /// Who is in a pane.
    pub(crate) fn who_in(&self, pane: &Pane) -> Option<Address> {
        let shown = pane.shows.as_ref()?;
        let known = self.model.machine(shown.machine);
        let machine = match known {
            Some(machine) => machine.name.clone(),
            None => "gone".parse().ok()?,
        };
        Some(Address {
            agent: shown.agent.clone(),
            machine,
        })
    }

    /// Whether only one pane can be seen.
    pub(crate) fn is_single(&mut self) -> bool {
        let is_small = self.herdr.is_small;
        let tab = self.tab();
        is_small || tab.zoom || tab.root.panes().len() == 1
    }

    pub(crate) fn visible_panes(&mut self) -> Vec<Pane> {
        match self.is_single() {
            true => self.pane_now().into_iter().collect(),
            false => self.tab().root.panes().into_iter().cloned().collect(),
        }
    }

    /// The agents that an empty pane can show, by their place among all. Those
    /// without a pane come first.
    pub(crate) fn choices(&mut self) -> Vec<usize> {
        let agents = self.herdr.agents.clone();
        let id = self.space_id();
        let space = self.space();
        let mut all: Vec<_> = agents
            .iter()
            .enumerate()
            .filter(|(_, agent)| agent.room == id)
            .map(|(index, agent)| {
                let is_shown = space.place_of(&agent.shown).is_some();
                (is_shown, std::cmp::Reverse(agent.state), index)
            })
            .collect();
        all.sort();
        all.into_iter().map(|(.., index)| index).collect()
    }
}
