//! What a machine knows about the Human's other ones at a moment, and how long
//! that has been so.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, MainChoice};
use murmur_proto::{EntryId, FACTS_PROTOCOL, Role, RoleFacts};

use super::{
    may_serve,
    rule::{Seen, Under, rank},
};
use crate::{
    DaemonError,
    hub::{Active, Hub, lock},
};

/// How another machine can be reached.
#[derive(Debug, Clone)]
pub(crate) enum Reach {
    Gone,
    /// Connected, and about to say what it does. That can take minutes, since a
    /// machine that was away for long gets everything else first.
    Silent,
    /// Connected. `None` if its murmur does not know of roles.
    Direct(Option<RoleFacts>),
    /// Only through another machine, with what it said last.
    Through(Option<RoleFacts>),
}

impl Reach {
    pub(crate) fn facts(&self) -> Option<&RoleFacts> {
        match self {
            Self::Direct(facts) | Self::Through(facts) => facts.as_ref(),
            Self::Gone | Self::Silent => None,
        }
    }

    pub(crate) fn is_there(&self) -> bool {
        !matches!(self, Self::Gone)
    }
}

/// The Human's machines in the session that keeps the page.
pub(super) struct Around {
    pub(super) own: MachineId,
    pub(super) names: BTreeMap<MachineId, Label>,
    pub(super) choice: Option<(EntryId, MainChoice)>,
    /// The Human accepted a request that led to this choice. So whoever stood in
    /// gives the role away with it, and does not just insist on what it does.
    pub(super) is_given: bool,
    pub(super) others: BTreeMap<MachineId, Reach>,
    founder: MachineId,
}

/// The Human's machines in a session.
pub(super) fn machines(active: &Active) -> BTreeMap<MachineId, Label> {
    let engine = &active.engine;
    let all = engine.machines().into_iter();
    all.filter(|(id, _)| engine.is_same_human(*id)).collect()
}

/// How `machine` can be reached. Whether it is too old to say what it does shows
/// in the protocol, and never in how long it takes: a slow stand-in would lose
/// the page to a main machine that came back.
pub(crate) fn reach(hub: &Hub, machine: MachineId) -> Reach {
    let facts = || hub.fleet.of(machine).and_then(|facts| facts.roles);
    let links = lock(&hub.links);
    match links.get(&machine).filter(|link| link.greeted) {
        Some(link) if hub.fleet.heard_since(machine, link.since) => Reach::Direct(facts()),
        Some(link) if link.protocol.is_some_and(|spoken| spoken < FACTS_PROTOCOL) => {
            Reach::Direct(None)
        }
        Some(_) => Reach::Silent,
        None => {
            let known = links.values().filter_map(|link| link.known.clone());
            let known: Vec<_> = known.collect();
            // `relay::next_batch` holds what is known while it waits for the
            // engine, and `status` holds the engine while it waits for the links.
            drop(links);
            match known.iter().any(|known| known.reaches_machine(machine)) {
                true => Reach::Through(facts()),
                false => Reach::Gone,
            }
        }
    }
}

impl Around {
    pub(super) fn look(hub: &Hub) -> Result<Self, DaemonError> {
        let mut around = hub.with(|active| {
            let engine = &active.engine;
            Ok::<_, DaemonError>(Self {
                own: engine.id(),
                names: machines(active),
                is_given: is_given(engine),
                choice: engine.main_chosen().zip(engine.main_choice()),
                others: BTreeMap::new(),
                founder: active.enrolment.founder,
            })
        })?;
        let others = around.names.keys().filter(|id| **id != around.own);
        let others = others.map(|id| (*id, reach(hub, *id)));
        around.others = others.collect();
        Ok(around)
    }

    #[cfg(test)]
    pub(super) fn of(
        own: MachineId,
        names: BTreeMap<MachineId, Label>,
        choice: (EntryId, MainChoice),
        other: (MachineId, Reach),
    ) -> Self {
        Self {
            own,
            names,
            choice: Some(choice),
            is_given: false,
            others: BTreeMap::from([other]),
            founder: own,
        }
    }

    pub(super) fn choice_id(&self) -> Option<EntryId> {
        self.choice.as_ref().map(|(id, _)| *id)
    }

    /// The main machine if it was chosen and is still in the session.
    pub(super) fn chosen(&self) -> Option<MachineId> {
        let (_, choice) = self.choice.as_ref()?;
        self.names.contains_key(&choice.main).then_some(choice.main)
    }

    /// The main machine first, or whoever follows it if it left. Then those the
    /// Human named, then all others by their key.
    pub(super) fn order(&self, own: &RoleFacts) -> Vec<MachineId> {
        let named = self.choice.iter().flat_map(|(_, choice)| &choice.order);
        let first = match self.choice {
            Some(_) => self.chosen(),
            None => self.usual(own),
        };
        let all = first.into_iter().chain(named.copied());
        let mut seen = BTreeSet::new();
        all.chain(self.names.keys().copied())
            .filter(|id| self.names.contains_key(id) && seen.insert(*id))
            .collect()
    }

    /// Who is the main machine while nobody chose: the best of those that have
    /// the page on, else the founder, else the one with the lowest key.
    fn usual(&self, own: &RoleFacts) -> Option<MachineId> {
        let others = self.others.iter();
        let others = others.filter_map(|(id, reach)| Some((*id, reach.facts()?)));
        let wanted = others
            .chain([(self.own, own)])
            .filter(|(_, facts)| facts.wanted);
        let best = wanted
            .max_by_key(|(id, facts)| rank(facts.phones, facts.sessions, *id == self.founder, *id));
        let founder = || {
            self.names
                .contains_key(&self.founder)
                .then_some(self.founder)
        };
        best.map(|(id, _)| id)
            .or_else(founder)
            .or_else(|| self.names.keys().next().copied())
    }

    /// Whether this machine should note itself as the main one, because the page
    /// was on here before there were any. One that is too old to tell may have
    /// the page on as well, so the Human's phones could lose it.
    pub(super) fn is_first_main(&self, own: &RoleFacts) -> bool {
        let is_known = |reach: &Reach| {
            matches!(
                reach,
                Reach::Gone | Reach::Direct(Some(_)) | Reach::Through(_)
            )
        };
        self.choice.is_none()
            && own.wanted
            && self.others.values().all(is_known)
            && self.usual(own) == Some(self.own)
    }
}

/// An answer on a page counts only from whoever then wrote the choice, since
/// others could claim to have one.
fn is_given(engine: &Engine) -> bool {
    let Some((id, choice)) = engine.main_chosen().zip(engine.main_choice()) else {
        return false;
    };
    engine.roles_asked().into_iter().any(|asked| {
        let on_both = asked.by_holder == Some(true) && asked.by_receiver == Some(true);
        asked.role == Role::Main
            && asked.to == choice.main
            && asked.moved == Some(choice.main)
            && (on_both || asked.by_page.contains(&(id.author, true)))
    })
}

/// What was seen of another machine until now.
#[derive(Debug, Clone, Copy)]
pub(super) struct Track {
    is_good: bool,
    since: Instant,
    serves: Option<(Under, Instant)>,
}

impl Track {
    /// Nothing is known of a machine that was not seen yet.
    pub(super) fn new(now: Instant) -> Self {
        Self {
            is_good: false,
            since: now,
            serves: None,
        }
    }

    /// `is_main`: the Human chose it, so it knows of roles even if this machine
    /// was never connected to it.
    pub(super) fn note(&mut self, reach: &Reach, is_main: bool, missing: Duration, now: Instant) {
        let is_good = match reach {
            Reach::Silent => return,
            Reach::Gone => false,
            Reach::Direct(facts) => facts.as_ref().is_some_and(may_serve),
            Reach::Through(facts) => facts.as_ref().map_or(is_main, may_serve),
        };
        if is_good != self.is_good {
            (self.is_good, self.since) = (is_good, now);
        }
        match reach {
            Reach::Direct(facts) => {
                let serving = facts.as_ref().filter(|facts| facts.serving);
                let before = self.serves;
                self.serves = serving.map(|facts| match before {
                    Some((under, since)) if under == facts.under => (under, since),
                    _ => (facts.under, now),
                });
            }
            Reach::Gone if now.duration_since(self.since) >= missing => self.serves = None,
            _ => {}
        }
    }

    pub(super) fn seen(&self, now: Instant) -> Seen {
        let lasts = |since| now.duration_since(since);
        Seen {
            is_good: self.is_good,
            lasts: lasts(self.since),
            serves: self.serves.map(|(under, since)| (under, lasts(since))),
        }
    }
}
