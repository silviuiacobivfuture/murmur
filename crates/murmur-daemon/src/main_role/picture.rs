//! How the roles look from this machine, for screens.

use std::{collections::BTreeMap, time::Instant};

use murmur_core::{Label, MachineId};
use murmur_proto::{Holder, Holding, RoleFacts, Roles};
use murmur_web::Signpost;

use super::{
    around::{Around, Reach, machines, reach},
    rule::{Part, View},
};
use crate::{
    DaemonError,
    hub::{Active, Hub},
};

#[derive(Debug, Default, PartialEq)]
pub(super) struct Picture {
    /// This machine's key in the room that keeps the page.
    pub(super) own: Option<MachineId>,
    /// Since when it runs without a longer break and heard another machine.
    pub(super) met: Option<Instant>,
    /// The main machine and the one that serves the page, by their keys in the
    /// room that keeps the page.
    pub(super) main: Option<MachineId>,
    pub(super) holder: Option<MachineId>,
    /// Who serves the page, if it is not this machine.
    pub(super) elsewhere: Option<Label>,
    pub(super) shown: Option<Holder>,
    pub(super) page_url: Option<String>,
    secure_url: Option<String>,
    order: Vec<Label>,
    /// By the ID of the room.
    pub(super) places: BTreeMap<[u8; 16], Holder>,
}

impl Picture {
    pub(super) fn new(around: &Around, view: &View<'_>, part: Part) -> Self {
        let is_here = matches!(part, Part::Serve { .. });
        let serves = |id: &MachineId| {
            let seen = view.others.get(id);
            seen.is_some_and(|seen| seen.is_good && seen.serves.is_some())
        };
        let others = view.order.iter().copied().filter(serves);
        // During a change there can be two.
        let holder = match is_here {
            true => Some(around.own),
            false => view.stand_in().filter(serves).or(others.min_by_key(|id| {
                let mut order = view.order.iter();
                order.position(|other| other == id)
            })),
        };
        // If the one that was chosen left, whoever serves is it for now.
        let first = view.order.first().copied();
        let main = match around.choice {
            Some(_) => around.chosen().or(holder).or(first),
            None => first,
        };
        let name = |id: MachineId| around.names.get(&id).cloned();
        let elsewhere = holder.filter(|id| *id != around.own).and_then(name);
        let state = main.map_or(Holding::Unknown, |main| state(main, holder, view, part));
        let shown = main.and_then(|main| {
            let is_replaced = matches!(state, Holding::Replaced | Holding::Returning);
            let other = holder.filter(|id| is_replaced && *id != main);
            Some(Holder {
                machine: name(main)?,
                is_chosen: around.chosen() == Some(main),
                state,
                standing_in: other.and_then(name),
            })
        });
        let knows = |id: &&MachineId| {
            let reach = around.others.get(*id);
            Some(**id) != main && !matches!(reach, Some(Reach::Direct(None)))
        };
        let order = view.order.iter().filter(knows);
        let facts = |id: &MachineId| around.others.get(id)?.facts();
        let is_wanted = part != Part::Off && (around.choice.is_some() || holder.is_some());
        let at = holder.or(main).filter(|_| is_wanted);
        Self {
            own: Some(around.own),
            met: None,
            main,
            holder,
            elsewhere,
            shown,
            page_url: at.as_ref().and_then(|at| facts(at)?.page_url.clone()),
            secure_url: at.as_ref().and_then(|at| facts(at)?.secure_url.clone()),
            order: order.filter_map(|id| name(*id)).collect(),
            places: BTreeMap::new(),
        }
    }

    /// Where somebody goes who looks for the page here.
    pub(super) fn signpost(&self) -> Option<Signpost> {
        let main = self.shown.as_ref().map(|main| &main.machine);
        Some(Signpost {
            machine: self.elsewhere.as_ref().or(main)?.clone(),
            url: self.page_url.clone().filter(|_| self.holder.is_some()),
            secure_url: self.secure_url.clone().filter(|_| self.holder.is_some()),
        })
    }

    /// Adds what became of the page here.
    pub(super) fn settle(&mut self, around: &Around, own: &RoleFacts, is_shown: bool) {
        if self.holder != Some(around.own) {
            return;
        }
        if is_shown {
            self.page_url.clone_from(&own.page_url);
        } else {
            self.holder = None;
            self.page_url = None;
        }
    }

    pub(super) fn roles(&self, room: &[u8; 16]) -> Roles {
        Roles {
            main: self.shown.clone(),
            page_url: self.page_url.clone(),
            order: self.order.clone(),
            lead_on: self.places.get(room).cloned(),
            ..Roles::default()
        }
    }
}

fn state(main: MachineId, holder: Option<MachineId>, view: &View<'_>, part: Part) -> Holding {
    let other = holder.filter(|id| *id != main);
    let stands_in = other.is_some() && (other == view.stand_in() || is_own_stand_in(view, part));
    if main == view.own {
        return match part {
            Part::Idle if stands_in => Holding::Returning,
            _ => Holding::Here,
        };
    }
    let is_there = view.others.get(&main).is_some_and(|seen| seen.is_good);
    match (is_there, other) {
        (true, Some(_)) if stands_in => Holding::Returning,
        // Whoever has the page keeps it until the new one is there.
        (true, Some(_)) if view.choice.is_some() => Holding::Moving,
        (true, _) => Holding::Here,
        (false, Some(_)) => Holding::Replaced,
        (false, None) if view.own_net.is_none() => Holding::Unknown,
        (false, None) => Holding::Missing,
    }
}

/// Whether this machine itself serves for the present choice.
fn is_own_stand_in(view: &View<'_>, part: Part) -> bool {
    matches!(part, Part::Serve { under, .. } if under == view.choice)
}

/// The machine that is the usual place for a room's lead.
pub(super) struct Place {
    pub(super) id: MachineId,
    name: Label,
    is_chosen: bool,
    /// The owner's other machines that can be reached, by key.
    others: Vec<Label>,
}

/// On which machine new leads of a room start, and whether the Human chose it.
pub(crate) fn lead_place(active: &Active) -> Option<(MachineId, bool)> {
    let engine = &active.engine;
    let names = machines(active);
    let founder = active.enrolment.founder;
    let founder = names.contains_key(&founder).then_some(founder);
    let chosen = engine.lead_place();
    let place = chosen.or(founder).or(names.keys().next().copied());
    let place = place.filter(|_| engine.is_owners())?;
    Some((place, chosen.is_some()))
}

/// With the ID of the room, and whether it can be reached. `None` in the
/// rooms of others, who do not tell.
pub(super) fn place_of(hub: &Hub) -> Option<([u8; 16], Place, bool)> {
    let found = hub.with(|active| {
        let (room, own) = (active.enrolment.room, active.engine.id());
        let names = machines(active);
        let place = lead_place(active);
        Ok::<_, DaemonError>(place.map(|(id, is_chosen)| (room, own, id, is_chosen, names)))
    });
    let (room, own, id, is_chosen, mut names) = found.ok()??;
    let name = names.remove(&id)?;
    let is_there = |id: MachineId| id == own || reach(hub, id).is_there();
    let others = names.into_iter().filter(|(id, _)| is_there(*id));
    let place = Place {
        id,
        name,
        is_chosen,
        others: others.map(|(_, name)| name).collect(),
    };
    Some((room, place, is_there(id)))
}

impl Place {
    /// The main machine stands in if it is in the room, else the next one. A
    /// machine has another key in each room, so its name has to do.
    pub(super) fn holder(self, is_here: bool, is_replaced: bool, picture: &Picture) -> Holder {
        let main = picture.shown.as_ref().map(|main| &main.machine);
        let main = self.others.iter().find(|name| Some(*name) == main);
        let next = main.or(self.others.first()).cloned();
        let standing_in = next.filter(|_| is_replaced);
        let state = match (is_here, &standing_in) {
            (true, _) => Holding::Here,
            (false, Some(_)) => Holding::Replaced,
            (false, None) => Holding::Missing,
        };
        Holder {
            machine: self.name,
            is_chosen: self.is_chosen,
            state,
            standing_in,
        }
    }
}
