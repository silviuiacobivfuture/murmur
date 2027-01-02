//! Agents that people ask each other for: the list of a room, and what the Human does.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use murmur_core::{Address, Label};
use murmur_proto::{EntryId, Failure, PeopleAsk, PeopleReply, Reply, Request, WishInfo};

use super::{Meeting, Read};
use crate::{action::Action, app::App, overlays::Overlay};

/// A failed look is not repeated at once.
const AGAIN: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Wishing {
    Ask(Label),
    /// Proves who lends, right before it is done.
    Password(String),
    Lend(String, Address),
    Refuse(String),
    /// What ended, in words.
    End(String),
}

impl Wishing {
    pub fn failed(&self) -> String {
        match self {
            Self::Ask(who) => format!("{who} did not get your request"),
            Self::Password(who) | Self::Lend(who, _) => format!("{who} did not get the agent"),
            Self::Refuse(who) => format!("{who} did not get your answer"),
            Self::End(_) => "It did not end".into(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Ask(who) => format!("You asked {who} for an agent. They have 7 days to answer"),
            Self::Password(_) => String::new(),
            Self::Lend(who, agent) => format!("{who} can use {agent} now"),
            Self::Refuse(who) => format!("You said no to {who}"),
            Self::End(done) => done.clone(),
        }
    }
}

impl From<Wishing> for Action {
    fn from(wishing: Wishing) -> Self {
        Meeting::Wish(wishing).into()
    }
}

#[derive(Default)]
struct Listed {
    all: Vec<WishInfo>,
    failure: Option<Failure>,
    is_fresh: bool,
    is_asked: bool,
    at: Option<Instant>,
}

/// By the ID of the room.
#[derive(Default)]
pub struct Wishes(HashMap<String, Listed>);

impl Wishes {
    pub fn stale(&mut self) {
        self.0.values_mut().for_each(|one| one.is_fresh = false);
    }

    pub fn of(&self, room: &str) -> (&[WishInfo], Option<&Failure>) {
        let found = self.0.get(room);
        found.map_or((&[], None), |one| (&one.all, one.failure.as_ref()))
    }

    pub(super) fn came(&mut self, room: String, result: Result<Reply, Failure>) {
        let one = self.0.entry(room).or_default();
        one.is_asked = false;
        match result {
            Ok(Reply::People(PeopleReply::Wishes(all))) => (one.all, one.failure) = (all, None),
            Ok(_) => {}
            // What was known stays.
            Err(failure) => (one.failure, one.is_fresh) = (Some(failure), false),
        }
    }
}

impl App {
    /// Asks for the list of the shown room, while it is looked at.
    pub(crate) fn want_wishes(&mut self) {
        let room = self.here();
        let one = self.persons.wishes.0.entry(room.clone()).or_default();
        let is_early = one.failure.is_some() && one.at.is_some_and(|at| at.elapsed() < AGAIN);
        if one.is_fresh || one.is_asked || is_early || !self.model.is_online() {
            return;
        }
        let request = Request::People(PeopleAsk::Wishes);
        if let Some(id) = self.link.ask_in(None, request) {
            (one.is_fresh, one.is_asked, one.at) = (true, true, Some(Instant::now()));
            self.persons.reads.insert(id, Read::Wishes(room));
        }
    }

    pub(crate) fn end_wish(&mut self, wish: EntryId, done: String) {
        let request = Request::People(PeopleAsk::End { wish });
        self.act(Wishing::End(done).into(), request);
    }

    /// Returns the failure if it still has to be shown.
    pub(crate) fn wish_refused(&mut self, failure: Failure) -> Option<Failure> {
        if let Some(Overlay::Wish(sheet)) = &mut self.overlay {
            sheet.refused(failure);
            return None;
        }
        Some(failure)
    }

    /// Returns whether it is to be said that it was done.
    pub(crate) fn wished(&mut self, wishing: &Wishing) -> bool {
        self.persons.wishes.stale();
        if matches!(wishing, Wishing::Password(_)) {
            crate::overlays::wish::proved(self);
            return false;
        }
        if !matches!(wishing, Wishing::End(_)) {
            let is_it = |open: &mut Overlay| matches!(open, Overlay::Wish(_));
            self.overlay.take_if(is_it);
        }
        true
    }
}
