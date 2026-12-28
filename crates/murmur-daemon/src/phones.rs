//! Phones that every page of this Human lets in, and the passes with which a
//! phone gets into the page of another machine.

use murmur_engine::EngineError;
use murmur_proto::{Pass, PhoneId};

use crate::{DaemonError, house::House, hub::Hub};

/// Makes a new pass for each machine that may stand in, for a phone that the
/// page here knows. Only the phone gets the codes; the log has their hashes.
pub(crate) fn passes(house: &House, hub: &Hub, phone: PhoneId) -> Result<Vec<Pass>, DaemonError> {
    let _ = (house, hub, phone);
    Err(EngineError::Unfinished.into())
}
