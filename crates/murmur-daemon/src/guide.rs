//! What the guide has to know: whether agents talked already, what the Human does not
//! want to see, and what this machine has for agents. See `murmur_proto::Guide`.
//!
//! `net.rs` finds out how this machine is on its net, and where the Human's room is.

mod net;

use std::{sync::Arc, time::Duration};

use murmur_engine::Engine;
use murmur_proto::{ClaudeThere, GuideFacts, SetupState, Step, Tools};
use tokio::time::sleep;

use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock},
    shared::{self, GUIDE},
};

pub(crate) use net::{Around, watch};

/// Looks at what is installed. It may take a moment.
pub type FindTools = Arc<dyn Fn() -> Tools + Send + Sync>;

/// The Human may be installing something now, and looks at the list.
const SOON: Duration = Duration::from_secs(30);
/// Everything is there, or only what many do without.
const LATER: Duration = Duration::from_secs(5 * 60);

pub(crate) fn facts(house: &House, engine: &Engine) -> GuideFacts {
    // Damage only shows the list again.
    let kept = shared::load::<(bool, Vec<Step>)>(engine, GUIDE)
        .ok()
        .flatten();
    let (hidden, skipped) = kept.map(|(_, kept)| kept).unwrap_or_default();
    GuideFacts {
        talked: engine.has_talked(),
        hidden,
        skipped,
        // Only without a room it matters who else is there.
        elsewhere: Vec::new(),
        looked: false,
        ..alone(house)
    }
}

/// Of a machine that is in no room.
pub(crate) fn alone(house: &House) -> GuideFacts {
    let around = lock(&house.found).clone();
    GuideFacts {
        net: around.net,
        net_name: around.net_name,
        elsewhere: around.elsewhere,
        looked: around.looked,
        ..GuideFacts::default()
    }
}

pub(crate) fn set(hub: &Hub, hidden: bool, mut skipped: Vec<Step>) -> Result<(), DaemonError> {
    skipped.retain(|step| step.can_skip());
    skipped.sort_unstable();
    skipped.dedup();
    hub.with(|active| shared::save_here(&active.engine, GUIDE, &(hidden, skipped)))?;
    hub.changed();
    Ok(())
}

/// Keeps what this machine tells about its tools up to date.
pub(crate) async fn run(house: Arc<House>) {
    house.spawn(crate::moving::run(house.clone()));
    let Some(find) = house.find_tools.clone() else {
        return;
    };
    loop {
        let look = find.clone();
        let Ok(found) = tokio::task::spawn_blocking(move || look()).await else {
            return;
        };
        let before = lock(&house.first().hub.fleet.tools).replace(found);
        if before != Some(found) {
            for room in house.rooms() {
                room.hub.changed();
            }
            // Once an agent talked, this is no step of setup any more.
            let lacks = match found.claude {
                ClaudeThere::Missing => Some(SetupState::NoClaude),
                ClaudeThere::NoPlugin => Some(SetupState::NoPlugin),
                ClaudeThere::Ready => None,
            };
            if let Some(state) = lacks.filter(|_| !net::has_talked(&house)) {
                house.first().hub.fleet.journal.setup(state);
            }
        }
        sleep(match found.claude {
            ClaudeThere::Ready => LATER,
            _ => SOON,
        })
        .await;
    }
}
