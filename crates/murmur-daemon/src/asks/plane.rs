//! The connection to Plane.

use murmur_proto::{PlaneAsk, Refused, Reply};

use crate::{DaemonError, clients::By, house::House, hub::Hub};

pub(super) async fn handle(
    _house: &House,
    _hub: &Hub,
    ask: PlaneAsk,
    _by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        PlaneAsk::Check { .. } | PlaneAsk::Connect { .. } => Err(Refused::NotBuilt.into()),
        PlaneAsk::Disconnect | PlaneAsk::Projects => Err(Refused::PlaneNotConnected.into()),
    }
}
