//! Tasks. They are off, since no room can be connected to Plane yet.

use murmur_proto::{Failure, Refused, Reply, TaskAsk, TaskList};

use crate::{DaemonError, clients::By, house::House, hub::Hub};

pub(super) async fn handle(
    _house: &House,
    _hub: &Hub,
    ask: TaskAsk,
    _by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        TaskAsk::List { .. } => Ok(Reply::Tasks(TaskList {
            problem: Some(Failure::from(&Refused::TasksOff)),
            ..TaskList::default()
        })),
        TaskAsk::Show { .. } | TaskAsk::Act { .. } => Err(Refused::TasksOff.into()),
        TaskAsk::Refresh => Err(Refused::PlaneNotConnected.into()),
    }
}
