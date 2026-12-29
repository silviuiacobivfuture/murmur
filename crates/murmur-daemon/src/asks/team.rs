//! Teams: their texts, templates, and which approval setting counts.

use murmur_proto::{Refused, Reply, TeamAsk};

use crate::{DaemonError, clients::By, house::House, hub::Hub};

pub(super) async fn handle(
    _house: &House,
    hub: &Hub,
    ask: TeamAsk,
    _by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        TeamAsk::Why { from, to } => {
            let verdict = hub.with(|active| active.engine.why(&from, &to))?;
            Ok(Reply::Why(verdict))
        }
        TeamAsk::Templates => Ok(Reply::Templates {
            templates: Vec::new(),
        }),
        TeamAsk::Change { .. }
        | TeamAsk::FromTemplate { .. }
        | TeamAsk::SaveTemplate { .. }
        | TeamAsk::DeleteTemplate { .. } => Err(Refused::NotBuilt.into()),
    }
}
