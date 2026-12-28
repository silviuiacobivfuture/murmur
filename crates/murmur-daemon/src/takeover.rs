//! Moves the main machine or a session's home, if the Human accepts it.
//!
//! Asking is not accepting. The holder and the receiver each need an answer
//! that was given there, in a window or terminal. One given on the page counts
//! for both, but only if the machine that signed it served the page. The holder
//! judges, writes the choice, and closes the request.

use std::sync::Arc;

use murmur_core::Label;
use murmur_engine::EngineError;
use murmur_proto::{EntryId, Role, RoleRequest};

use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub},
    main_role,
};

/// On the holder: ends requests that are refused, too old, or overtaken, moves
/// the role once both sides are there, and closes the request as done when the
/// receiver reports in through its facts.
pub(crate) async fn run(house: Arc<House>) {
    let _ = &house.timing;
}

/// Open requests that concern this Human, for screens.
pub(crate) fn requests(house: &House, hub: &Hub, active: &Active) -> Vec<RoleRequest> {
    let _ = (house, hub, active);
    Vec::new()
}

/// Records a request. All three machines must be connected and know of roles.
pub(crate) fn ask(house: &House, hub: &Hub, role: Role, to: &Label) -> Result<(), DaemonError> {
    let _ = (house, hub, role, to);
    Err(EngineError::Unfinished.into())
}

/// Records the Human's answer. `is_page` comes from the connection and never
/// from the request.
pub(crate) fn answer(
    house: &House,
    hub: &Hub,
    request: EntryId,
    allow: bool,
    is_page: bool,
) -> Result<(), DaemonError> {
    let for_both = is_page && main_role::is_serving(house, hub);
    let _ = (request, allow, for_both);
    Err(EngineError::Unfinished.into())
}

pub(crate) fn cancel(house: &House, hub: &Hub, request: EntryId) -> Result<(), DaemonError> {
    let _ = (house, hub, request);
    Err(EngineError::Unfinished.into())
}
