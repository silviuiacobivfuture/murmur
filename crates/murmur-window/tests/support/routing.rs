//! Finds who gets a message that was written without an address.

use murmur_proto::{
    EntryId, Failure, Handed, HandedOn, Item, Reply, RouteAsk, RoutePlace, RouteTarget, Routed,
    RouterInfo, RouterState,
};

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
    pub router: RouterInfo,
    /// Newest first.
    pub chat: Vec<Item>,
    /// What was written to the router, and who got something else than it chose.
    pub said: Vec<String>,
    pub moved: Vec<String>,
}

pub fn handed(message: EntryId, room: &str, to: &str, note: &str) -> Handed {
    Handed {
        message,
        room: room.into(),
        room_name: if room == HOME { "home" } else { "office" }
            .parse()
            .unwrap(),
        to: to.parse().unwrap(),
        note: note.into(),
        entry: message,
        by_human: note.is_empty(),
    }
}

/// The same agents as in `places`, as the router has them.
pub fn targets() -> Vec<RouteTarget> {
    let target = |one: RoutePlace| RouteTarget {
        room: one.room,
        room_name: one.room_name,
        to: one.to,
        leads: one.leads,
        is_open: true,
        project: one.project,
        purpose: String::new(),
        role: String::new(),
        title: String::new(),
        activity: String::new(),
        since: 0,
    };
    places().into_iter().map(target).collect()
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
                router: self.router.clone(),
            },
            RouteAsk::Tune { tune } => {
                self.tune = tune.clone();
                Reply::Done
            }
            RouteAsk::Set { always_ask } => {
                self.always_ask = *always_ask;
                Reply::Done
            }
            RouteAsk::Turn { on } => {
                self.router.state = match on {
                    true => RouterState::Ready,
                    false => RouterState::Off,
                };
                Reply::Router {
                    always_ask: self.always_ask,
                    tune: self.tune.clone(),
                    router: self.router.clone(),
                }
            }
            RouteAsk::Say { text, .. } => {
                self.said.push(text.clone());
                Reply::Sent {
                    messages: Vec::new(),
                }
            }
            RouteAsk::Chat { .. } => Reply::Items {
                items: self.chat.clone(),
            },
            RouteAsk::Places { .. } => Reply::RouteTargets { targets: targets() },
            RouteAsk::HandOn { .. } => failure(
                "route.not_router",
                "only the router hands messages on",
                "there is only one",
                "write it yourself",
            ),
            RouteAsk::Elsewhere { message, room, to } => {
                self.moved.push(to.to_string());
                Reply::Handed(HandedOn {
                    handed: handed(*message, room, &to.to_string(), ""),
                    taken_back: true,
                    kept_by: None,
                })
            }
        }
    }
}
