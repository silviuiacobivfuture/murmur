//! Changes that wait for the Human's yes.

use murmur_proto::{ChangeAsk, Refused, Reply};

use crate::{DaemonError, clients::By, house::House, hub::Hub};

pub(super) async fn handle(
    _house: &House,
    _hub: &Hub,
    ask: ChangeAsk,
    _by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        // Nothing can be asked for yet, so there is nothing to answer.
        ChangeAsk::Answer { .. } => Err(Refused::ChangeUnknown.into()),
        ChangeAsk::Ask { .. } | ChangeAsk::Preview { .. } => Err(Refused::NotBuilt.into()),
    }
}
