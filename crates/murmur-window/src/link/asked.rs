//! What the window asks the background thread to do.

use std::sync::Arc;

use murmur_client::ClientError;
use murmur_core::Timestamp;
use murmur_proto::{Failure, InboxItem, Item, Reply, Request};

use super::{Out, PAGE, Update};
use crate::{control::Controls, inbox::Mark, target::Target};

pub enum Command {
    Ask {
        id: u64,
        /// One that is not shown.
        session: Option<String>,
        request: Box<Request>,
    },
    History {
        before: Timestamp,
    },
    Look,
    Read(Mark),
    Lock,
}

/// What waits in all sessions, or why that is not known.
#[derive(Clone, PartialEq)]
pub struct Found(Result<(Vec<InboxItem>, bool), Failure>);

impl From<Found> for Update {
    fn from(found: Found) -> Self {
        match found.0 {
            Ok((items, more)) => Self::Inbox { items, more },
            Err(failure) => Self::InboxFailed(failure),
        }
    }
}

/// Everything else works without it, so a failure does not end the connection.
pub async fn inbox(target: &Target) -> Found {
    Found(match target.send(&Request::Inbox).await {
        Ok(Reply::Inbox { items, more }) => Ok((items, more)),
        Ok(_) => Err(ClientError::Malformed.failure()),
        Err(error) => Err(error.failure()),
    })
}

pub async fn answer(target: Arc<Target>, out: Out, control: Arc<Controls>, command: Command) {
    let update = match command {
        Command::Ask {
            id,
            session,
            request,
        } => {
            let is_shown = session.is_none();
            let (result, unlocked) = control.of(session).ask(&request).await;
            // Of another session only the PIN prompt has to know.
            if let Some(unlocked) = unlocked.filter(|_| is_shown)
                && out.send(Update::Unlocked(unlocked)).is_err()
            {
                return;
            }
            let result = result.map_err(|error| error.failure());
            Update::Answer {
                id,
                result: Box::new(result),
            }
        }
        Command::History { before } => match history(&target, Some(before)).await {
            Ok(items) => Update::History {
                before: Some(before),
                items,
            },
            Err(error) => Update::HistoryFailed(error.failure()),
        },
        Command::Look => inbox(&target).await.into(),
        Command::Read(mark) => {
            let answers = mark.answers.clone();
            let request = Request::MarkRead { answers };
            let session = Some(mark.session.clone()).filter(|session| !session.is_empty());
            if let Err(error) = control.of(session).ask(&request).await.0
                && out.send(Update::NotRead(mark, error.failure())).is_err()
            {
                return;
            }
            inbox(&target).await.into()
        }
        Command::Lock => {
            control.lock().await;
            Update::Unlocked(false)
        }
    };
    // Fails only when the window has closed, and then nobody needs the answer.
    let _ = out.send(update);
}

pub async fn history(target: &Target, before: Option<Timestamp>) -> Result<Vec<Item>, ClientError> {
    let ask = Request::History {
        before,
        limit: PAGE,
        with: None,
    };
    match target.send(&ask).await? {
        Reply::Items { items } => Ok(items),
        _ => Err(ClientError::Malformed),
    }
}
