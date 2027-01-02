//! Changes that wait for the Human's yes.

use std::sync::Arc;

use murmur_proto::{ChangeAsk, Reply};

use crate::{DaemonError, changes, clients::By, house::House, hub::Hub, ssh};

pub(super) async fn handle(
    house: &House,
    hub: &Arc<Hub>,
    ask: ChangeAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        ChangeAsk::Ask { from, change, why } => {
            let change = ssh::complete(hub, changes::typed(house, change)?).await?;
            changes::ask(house, hub, changes::sender(from, by), change, &why)
        }
        ChangeAsk::Preview { change } => {
            let change = ssh::complete(hub, changes::typed(house, change)?).await?;
            changes::preview(hub, change)
        }
        ChangeAsk::Answer {
            id,
            allow,
            seen,
            note,
        } => {
            if allow {
                // The machine that is to run it waits for the yes that follows.
                ssh::announce(hub, by, id, &seen).await?;
            }
            match allow {
                true => changes::answer(house, hub, by, id, &seen).await,
                false => changes::refuse(hub, id, &note),
            }
        }
    }
}
