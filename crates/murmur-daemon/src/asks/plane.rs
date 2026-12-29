//! The connection to Plane.

use murmur_proto::{PlaneAsk, Reply};

use crate::{DaemonError, clients::By, house::House, hub::Hub, plane};

pub(super) async fn handle(
    house: &House,
    hub: &Hub,
    ask: PlaneAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        PlaneAsk::Check {
            address,
            key,
            workspace,
        } => {
            let human = hub.with(|active| {
                let name = active.engine.human_name(None);
                Ok::<_, DaemonError>(name.map(|name| name.to_string()))
            })?;
            let found = plane::check(house, address, key, workspace, human).await?;
            Ok(Reply::PlaneCheck(found))
        }
        PlaneAsk::Connect {
            address,
            workspace,
            key,
            you,
            own_account,
        } => {
            let typed = (address, workspace, key);
            plane::connect(house, hub, by, typed, you, own_account).await?;
            Ok(Reply::Done)
        }
        PlaneAsk::Disconnect => plane::disconnect(hub).await.map(|()| Reply::Done),
        PlaneAsk::Projects => {
            let projects = plane::projects(house, hub).await?;
            Ok(Reply::PlaneProjects { projects })
        }
    }
}
