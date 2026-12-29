//! Teams: their texts, templates, and which approval setting counts.

use murmur_proto::{Change, Refused, Reply, TeamAsk};

use crate::{DaemonError, changes, clients::By, house::House, hub::Hub};

pub(super) async fn handle(
    house: &House,
    hub: &Hub,
    ask: TeamAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        TeamAsk::Why { from, to } => {
            let verdict = hub.with(|active| active.engine.why(&from, &to))?;
            Ok(Reply::Why(verdict))
        }
        TeamAsk::Templates => Ok(Reply::Templates {
            templates: Vec::new(),
        }),
        TeamAsk::Change {
            from,
            team,
            patch,
            why,
        } => {
            let change = Change::Team { team, patch };
            changes::ask(house, hub, changes::sender(from, by), change, &why)
        }
        TeamAsk::FromTemplate { .. }
        | TeamAsk::SaveTemplate { .. }
        | TeamAsk::DeleteTemplate { .. } => Err(Refused::NotBuilt.into()),
    }
}
