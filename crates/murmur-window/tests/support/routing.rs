//! Finds who gets a message that was written without an address.

use murmur_proto::{Failure, Reply, RouteAsk, RoutePlace, Routed};

use super::{
    data, failure,
    people::{HOME, OFFICE},
};

#[derive(Default)]
pub struct Routing {
    pub always_ask: bool,
    pub tune: murmur_proto::Tune,
    /// What is found, whatever was written.
    pub found: Option<Routed>,
}

pub fn place(room: &str, to: &str, leads: bool, project: Option<&str>) -> RoutePlace {
    let name = if room == HOME { "home" } else { "office" };
    RoutePlace {
        room: room.into(),
        room_name: name.parse().unwrap(),
        to: to.parse().unwrap(),
        leads,
        project: project.map(Into::into),
    }
}

/// The office comes first, which is not the room that is shown.
pub fn places() -> Vec<RoutePlace> {
    vec![
        place(OFFICE, "reports@desk", true, Some("Reports")),
        place(HOME, "reviewer@desk", false, Some("Website")),
        place(HOME, "docs@desk", false, None),
    ]
}

pub fn found(sure: bool) -> Option<Routed> {
    Some(Routed {
        places: places(),
        sure,
        failure: None,
    })
}

pub fn helpless() -> Option<Routed> {
    let why: Failure = data::failure(
        "route.no_answer",
        "murmur could not choose who gets this",
        "Claude did not answer in time",
        "choose somebody yourself",
    );
    found(false).map(|found| Routed {
        failure: Some(why),
        ..found
    })
}

impl Routing {
    pub fn answer(&mut self, ask: &RouteAsk) -> Reply {
        match ask {
            RouteAsk::Find { .. } => match &self.found {
                Some(found) => Reply::Routed(found.clone()),
                None => failure(
                    "route.nobody",
                    "no agent can get this",
                    "no agent has joined a room of this machine",
                    "run /murmur in a Claude session",
                ),
            },
            RouteAsk::Show => Reply::Router {
                always_ask: self.always_ask,
                tune: self.tune.clone(),
            },
            RouteAsk::Tune { tune } => {
                self.tune = tune.clone();
                Reply::Done
            }
            RouteAsk::Set { always_ask } => {
                self.always_ask = *always_ask;
                Reply::Done
            }
        }
    }
}
