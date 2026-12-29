//! New versions of murmur, and what the Human said about them.

use murmur_proto::{Reply, UpdateAsk};

use crate::{
    DaemonError,
    clients::By,
    house::House,
    hub::{Hub, now},
    news,
};

pub(super) async fn handle(
    house: &House,
    hub: &Hub,
    ask: UpdateAsk,
    _by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        UpdateAsk::Answer { version, answer } => {
            hub.update(|engine| engine.answer_update(version.clone(), answer, now()))?;
            // Machines that are only in one of them have to know it as well.
            for room in house.rooms() {
                if !std::ptr::eq(&*room.hub, hub) {
                    let version = version.clone();
                    let _ = room
                        .hub
                        .update(|engine| engine.answer_update(version, answer, now()));
                }
            }
            Ok(Reply::Done)
        }
        // With the reason as the update itself would give it.
        UpdateAsk::Check => Ok(match news::check(house).await {
            Ok(release) => Reply::Release { release },
            Err(failure) => Reply::Failed(failure),
        }),
        UpdateAsk::Look { enabled } => {
            news::set(house, enabled)?;
            Ok(Reply::Done)
        }
    }
}
