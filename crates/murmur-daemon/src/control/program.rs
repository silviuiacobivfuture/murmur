//! What the murmur program does for the daemon, since only it knows the desktop and its
//! own settings. One thing at a time.

use std::{pin::Pin, sync::Arc, time::Duration};

use murmur_client::ClientError;
use murmur_proto::{Failure, LocalAsk, LocalReply, MAX_KEY_TEST, Reply};
use tokio::{sync::Semaphore, time::timeout};

use super::stream::Keys;
use crate::{ControlError, DaemonError, house::House};

/// Longer than any test of the keys, and than a dialog of the desktop.
const PATIENCE: Duration = Duration::from_secs(50);

type Answer = Pin<Box<dyn Future<Output = Result<LocalReply, Failure>> + Send>>;

/// Carries out what only the program can do. Dropping the answer ends it.
pub type Program = Arc<dyn Fn(LocalAsk) -> Answer + Send + Sync>;

/// In `House`.
pub(crate) struct Runner {
    program: Option<Program>,
    place: Semaphore,
    /// Keys of murmur from a machine that shows this one in a stream.
    pub(super) keys: Keys,
}

impl Runner {
    pub(crate) fn new(program: Option<Program>) -> Self {
        Self {
            program,
            place: Semaphore::new(1),
            keys: Keys::default(),
        }
    }
}

pub(crate) async fn ask(house: &House, ask: LocalAsk) -> Result<LocalReply, DaemonError> {
    let runner = &house.program;
    let program = runner.program.as_ref().ok_or(ControlError::NoProgram)?;
    // To look disturbs nobody, and screens do it at any time.
    let _place = match ask {
        LocalAsk::Look | LocalAsk::InStream { act: None } => None,
        _ => Some(runner.place.try_acquire().map_err(|_| ControlError::Busy)?),
    };
    let ask = match ask {
        LocalAsk::TestKeys { seconds } => LocalAsk::TestKeys {
            seconds: seconds.clamp(1, MAX_KEY_TEST),
        },
        ask => ask,
    };
    let answer = timeout(PATIENCE, program(ask)).await;
    let answer = answer.map_err(|_| ControlError::Silent)?;
    answer.map_err(|failure| ClientError::Refused(failure).into())
}

pub(crate) async fn handle(house: &House, local: LocalAsk) -> Result<Reply, DaemonError> {
    // Only for a machine that shows this one, see `stream`.
    if matches!(local, LocalAsk::InStream { .. }) {
        return Err(ControlError::NotOffered.into());
    }
    ask(house, local).await.map(Reply::Local)
}
