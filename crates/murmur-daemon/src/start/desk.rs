//! The desktop part of murmur, which can open a window. The daemon may have no
//! display, so it asks for one here.
//!
//! What it gets is a number and no key: arguments of programs are not private. The
//! program in the window shows the number to the daemon and gets the rest then.

use std::{collections::HashMap, sync::Mutex, time::Duration};

use murmur_client::ClientError;
use murmur_proto::{Failure, Reply, Request, StartReply};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::{DaemonError, StartError, hub::lock, lines::Lines};

/// Finding and starting a terminal takes a moment on a busy machine.
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Default)]
pub(crate) struct Desk {
    now: Mutex<Option<Part>>,
    waiting: Mutex<HashMap<String, oneshot::Sender<Opened>>>,
}

struct Part {
    terminal: Option<String>,
    ask: mpsc::UnboundedSender<String>,
}

struct Opened {
    locked: bool,
    failure: Option<Failure>,
}

impl Desk {
    /// The terminal of a new window, or why there can be none.
    pub(super) fn terminal(&self) -> Result<String, StartError> {
        let now = lock(&self.now);
        let part = now.as_ref().filter(|part| !part.ask.is_closed());
        let part = part.ok_or(StartError::NoDesktop)?;
        part.terminal.clone().ok_or(StartError::NoTerminal)
    }

    /// Opens a window for the start `id`. Returns whether the screen is locked.
    pub(super) async fn open(&self, id: &str) -> Result<bool, DaemonError> {
        self.terminal()?;
        let (send, receive) = oneshot::channel();
        lock(&self.waiting).insert(id.to_owned(), send);
        let is_asked = lock(&self.now)
            .as_ref()
            .is_some_and(|part| part.ask.send(id.to_owned()).is_ok());
        let answer = match is_asked {
            true => timeout(PATIENCE, receive).await.ok().and_then(Result::ok),
            false => None,
        };
        lock(&self.waiting).remove(id);
        match answer {
            None => Err(StartError::NoDesktop.into()),
            Some(Opened {
                failure: Some(failure),
                ..
            }) => Err(match failure.code.as_str() {
                "start.no_terminal" => StartError::NoTerminal,
                _ => StartError::Window(failure.why),
            }
            .into()),
            Some(opened) => Ok(opened.locked),
        }
    }

    /// The desktop part says how it went.
    pub(super) fn opened(&self, id: &str, locked: bool, failure: Option<Failure>) {
        if let Some(waiting) = lock(&self.waiting).remove(id) {
            // Nobody waits any more if it took too long.
            let _ = waiting.send(Opened { locked, failure });
        }
    }

    /// Serves the desktop part until it goes. A new one takes the place of the old.
    pub(crate) async fn serve(
        &self,
        lines: &mut Lines,
        terminal: Option<String>,
    ) -> Result<(), ClientError> {
        let (ask, mut asked) = mpsc::unbounded_channel();
        *lock(&self.now) = Some(Part { terminal, ask });
        loop {
            tokio::select! {
                id = asked.recv() => {
                    // Another one is there now.
                    let Some(id) = id else {
                        return Err(ClientError::Disconnected);
                    };
                    lines.write(&Reply::Start(StartReply::Open { id })).await?;
                }
                // It says nothing here until it ends.
                _ = lines.read::<Request>() => return Err(ClientError::Disconnected),
            }
        }
    }
}
