//! Changes that wait for the Human's yes.

use murmur_proto::{ChangeAsk, Reply};

use crate::{DaemonError, changes, clients::By, house::House, hub::Hub};

pub(super) async fn handle(
    house: &House,
    hub: &Hub,
    ask: ChangeAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        ChangeAsk::Ask { from, change, why } => {
            let change = changes::with_room(house, change)?;
            changes::ask(house, hub, changes::sender(from, by), change, &why)
        }
        ChangeAsk::Preview { change } => changes::preview(hub, changes::with_room(house, change)?),
        ChangeAsk::Answer { id, allow, seen } => {
            changes::answer(house, hub, by, (id, allow), &seen)
        }
    }
}
