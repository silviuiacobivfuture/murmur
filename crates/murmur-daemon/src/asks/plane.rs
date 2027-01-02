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
            name,
            account,
            switch,
        } => {
            let wanted = plane::Wanted {
                address,
                workspace,
                key,
                you,
                own_account,
                name,
                account,
                switch,
            };
            plane::connect(house, hub, by, wanted).await?;
            Ok(Reply::Done)
        }
        PlaneAsk::Disconnect { account } => {
            plane::disconnect(house, hub, by, account).map(|()| Reply::Done)
        }
        PlaneAsk::Projects { account } => {
            let projects = plane::projects(house, hub, account).await?;
            Ok(Reply::PlaneProjects { projects })
        }
        PlaneAsk::Accounts => Ok(Reply::PlaneAccounts {
            accounts: plane::list_accounts(house, hub),
        }),
        PlaneAsk::Rename { account, name } => {
            plane::rename(house, (hub, by), &account, name).map(|()| Reply::Done)
        }
        PlaneAsk::Use { account } => {
            plane::use_here(hub, by, account.as_ref()).map(|()| Reply::Done)
        }
    }
}
