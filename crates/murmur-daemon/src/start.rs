//! Notices that the orchestrator is gone, and starts a new one if the Human
//! wants that.

use std::sync::Arc;

use murmur_core::Label;
use murmur_engine::EngineError;
use murmur_proto::{EntryId, Leading};

use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub},
};

/// The Claude that is being started here, if there is one. In `Fleet`, since
/// orders from other machines arrive without a `House`.
#[derive(Default)]
pub(crate) struct State {}

/// Ends a Claude that was started and stayed silent, and keeps
/// `RoleFacts::{start_allowed, start, asks_permission}` up to date.
pub(crate) async fn run(house: Arc<House>) {
    let _ = &house.timing;
}

/// How the orchestrator is doing, for screens. The Human is asked only after
/// `Timing::missing`, and not again while they want to wait.
pub(crate) fn leading(house: &House, hub: &Hub, active: &Active) -> Leading {
    let _ = (house, hub);
    match active.engine.orchestrator() {
        Some(_) => Leading::Here,
        None => Leading::None,
    }
}

/// Asks `machine`, which can be this one, to start a Claude that leads.
pub(crate) fn start(
    house: &House,
    hub: &Hub,
    machine: &Label,
    folder: Option<String>,
) -> Result<(), DaemonError> {
    let _ = (house, hub, machine, folder);
    Err(EngineError::Unfinished.into())
}

/// Another machine of this Human asks for it. Nothing happens unless that was
/// allowed here, `replaces` is still the newest choice, and the order is young.
pub(crate) fn ordered(
    hub: &Hub,
    folder: Option<String>,
    replaces: Option<EntryId>,
    age_millis: u64,
) {
    let _ = (&hub.fleet.starts, folder, replaces, age_millis);
}

pub(crate) fn wait(hub: &Hub) -> Result<(), DaemonError> {
    hub.update(|engine| engine.wait_for_orchestrator(crate::hub::now()))
}

/// Whether other machines may start a Claude here. Applies to this machine.
pub(crate) fn allow(house: &House, allowed: bool) -> Result<(), DaemonError> {
    let _ = (house, allowed);
    Err(EngineError::Unfinished.into())
}

/// What a Claude that starts has to know. Empty unless murmur started it here
/// to lead. It becomes the orchestrator with this.
pub(crate) fn handover(hub: &Hub, claude_session: &str) -> Result<String, DaemonError> {
    let _ = (hub, claude_session);
    Err(EngineError::Unfinished.into())
}

/// Whether murmur started this Claude as an orchestrator, so that it has no
/// terminal where the Human could allow a tool.
pub(crate) fn is_started(hub: &Hub, claude_session: &str) -> bool {
    let _ = (hub, claude_session);
    false
}
