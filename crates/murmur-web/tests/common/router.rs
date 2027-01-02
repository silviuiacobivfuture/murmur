//! Who gets a message without an address. The test says who, as Claude would.

use murmur_proto::{Failure, Reply, RouteAsk, RoutePlace, Routed, RouterInfo, RouterState};

use super::{
    data::label,
    people::{HOME, OFFICE},
};

#[derive(Default)]
pub struct Router {
    pub always_ask: bool,
    pub unsure: bool,
    pub tune: murmur_proto::Tune,
    pub failure: Option<Failure>,
    pub info: RouterInfo,
}

fn place(room: (&str, &str), to: &str, leads: bool, project: Option<&str>) -> RoutePlace {
    RoutePlace {
        room: room.0.into(),
        room_name: label(room.1),
        to: to.parse().unwrap(),
        leads,
        project: project.map(Into::into),
    }
}

/// The best one is in the other room.
pub fn answer(router: &mut Router, ask: &RouteAsk) -> Reply {
    match ask {
        RouteAsk::Show => Reply::Router {
            always_ask: router.always_ask,
            tune: router.tune.clone(),
            router: router.info.clone(),
        },
        RouteAsk::Tune { tune } => {
            router.tune = tune.clone();
            Reply::Done
        }
        RouteAsk::Set { always_ask } => {
            router.always_ask = *always_ask;
            Reply::Done
        }
        RouteAsk::Find { .. } => Reply::Routed(Routed {
            places: vec![
                place((OFFICE, "office"), "reports@station", true, None),
                place(
                    (HOME, "home"),
                    "api-review@station",
                    false,
                    Some("Web shop"),
                ),
            ],
            sure: !router.always_ask && !router.unsure && router.failure.is_none(),
            failure: router.failure.clone(),
        }),
        RouteAsk::Turn { on } => {
            router.info.state = match on {
                true => RouterState::Ready,
                false => RouterState::Off,
            };
            Reply::Router {
                always_ask: router.always_ask,
                tune: router.tune.clone(),
                router: router.info.clone(),
            }
        }
        RouteAsk::Say { .. } => Reply::Sent {
            messages: Vec::new(),
        },
        RouteAsk::Chat { .. } => Reply::Items { items: Vec::new() },
        RouteAsk::Places { .. } => Reply::RouteTargets {
            targets: Vec::new(),
        },
        RouteAsk::HandOn { .. } | RouteAsk::Elsewhere { .. } => Reply::Done,
    }
}
