//! The requests that are new in 0.4.0, one file for each group. What is not
//! built yet says so, or answers as if nothing was set up.

mod arrange;
mod change;
mod claudes;
mod plane;
mod room;
mod task;
mod updates;

pub(crate) use arrange::{check_room_name, room_name};
pub(crate) use claudes::find as find_claudes;
use murmur_engine::EngineError;
use murmur_proto::{Reply, Request};

use std::sync::Arc;

use crate::{DaemonError, clients::By, contexts, house::House, hub::Hub};

pub(crate) async fn handle(
    house: &House,
    hub: &Arc<Hub>,
    request: Request,
    by: &By,
) -> Result<Reply, DaemonError> {
    match request {
        Request::Room(ask) => room::handle(hub, ask, by),
        Request::Change(ask) => change::handle(house, hub, ask, by).await,
        Request::Task(ask) => task::handle(house, hub, ask, by).await,
        Request::Plane(ask) => plane::handle(house, hub, ask, by).await,
        Request::Arrange(ask) => arrange::handle(house, hub, ask, by).await,
        Request::Context(ask) => contexts::handle(house, hub, ask, by).await,
        Request::Updates(ask) => updates::handle(house, hub, ask, by).await,
        // `requests` names those that come here.
        _ => Err(EngineError::Internal.into()),
    }
}
