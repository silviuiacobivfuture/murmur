//! Who serves the page. The Human chose a main machine, or a rule names one.
//! When it is away, the first machine in the order that can stands in, and
//! gives the page back only when the Human accepts that (`takeover`).

use std::sync::Arc;

use murmur_core::Label;
use murmur_engine::EngineError;
use murmur_proto::Roles;

use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub},
};

/// Since when each machine is seen or missing. It belongs to this machine only.
#[derive(Default)]
pub(crate) struct State {}

/// Looks every `Timing::look`, and at once when a machine comes or goes:
/// compares who should serve the page with who does, turns the page here on or
/// into a signpost, and keeps `Fleet::roles` up to date (`page_url`, `serving`
/// and `able`).
///
/// A machine without any connection judges nobody, unless it is the main one.
pub(crate) async fn run(house: Arc<House>) {
    let _ = (&house.main_role, &house.timing);
}

/// Whether this machine serves the page with the sessions now. An answer given
/// on the page counts for both sides only then.
pub(crate) fn is_serving(house: &House, hub: &Hub) -> bool {
    let _ = (house, hub);
    false
}

/// For screens: the main machine, the order, and the home, with how they are.
pub(crate) fn roles(house: &House, hub: &Hub, active: &Active) -> Roles {
    let _ = (house, hub, active);
    Roles::default()
}

/// Chooses who stands in, by name, for `Request::SetMainOrder`.
pub(crate) fn set_order(house: &House, hub: &Hub, order: &[Label]) -> Result<(), DaemonError> {
    let _ = (house, hub, order);
    Err(EngineError::Unfinished.into())
}
