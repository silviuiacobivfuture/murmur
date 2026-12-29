//! New versions of murmur, and what the Human said about them.

use murmur_proto::{Refused, Reply, UpdateAsk};

use crate::{
    DaemonError,
    clients::By,
    house::House,
    hub::{Hub, now},
};

pub(super) async fn handle(
    _house: &House,
    hub: &Hub,
    ask: UpdateAsk,
    _by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        UpdateAsk::Answer { version, answer } => {
            hub.update(|engine| engine.answer_update(version, answer, now()))?;
            Ok(Reply::Done)
        }
        UpdateAsk::Check | UpdateAsk::Look { .. } => Err(Refused::NotBuilt.into()),
    }
}
