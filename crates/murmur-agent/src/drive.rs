//! For the part of murmur's plugin that runs inside of Claude Code (`hooks/drive.js`). One
//! hook brings it the orders of the Human for this Claude, for as long as it is an agent.
//! The other one takes back what came of them.

use std::{io::Write, time::Duration};

use murmur_client::Client;
use murmur_proto::{DriveAsk, DriveReply, Reply, Request, RunEnd, Told};
use serde::Deserialize;

use crate::{AgentError, Context, Output, context::within, instances};

const LIMIT: Duration = Duration::from_secs(5);
/// The plugin tries again after this code. After 0 it waits for the next turn.
const AGAIN: u8 = 1;

#[derive(Deserialize)]
struct Begin {
    session_id: String,
    #[serde(flatten)]
    told: Told,
}

#[derive(Deserialize)]
struct Came {
    session_id: String,
    #[serde(default)]
    tell: Option<Told>,
    #[serde(default)]
    ran: Option<Ended>,
}

#[derive(Deserialize)]
struct Ended {
    id: String,
    #[serde(flatten)]
    how: RunEnd,
}

fn code(code: u8) -> Output {
    Output {
        code,
        ..Output::default()
    }
}

/// `murmur hook drive` and `murmur hook driven`. `None` if it is another hook.
pub(crate) async fn hook(
    event: &str,
    input: &[u8],
    context: &Context,
    out: &mut impl Write,
) -> Option<Output> {
    match event {
        "drive" => Some(listen(input, context, out).await),
        "driven" => Some(came(input, context).await),
        _ => None,
    }
}

/// Writes each order as a line, until the daemon or the Claude ends.
pub async fn listen(input: &[u8], context: &Context, out: &mut impl Write) -> Output {
    let Ok(Begin { session_id, told }) = serde_json::from_slice(input) else {
        return Output::default();
    };
    let orders = async {
        let Ok(mut client) = Client::connect(&context.socket).await else {
            // Where murmur never was, nobody waits for it.
            return code(instances::read(context).map_or(0, |_| AGAIN));
        };
        let request = Request::Drive(DriveAsk::Listen {
            claude_session: session_id,
            told,
        });
        let mut next = client.take(&request).await;
        loop {
            let order = match next {
                Ok(Reply::Drive(DriveReply::Order(order))) => order,
                Ok(_) => return Output::default(),
                Err(murmur_client::ClientError::Refused(_)) => return Output::default(),
                Err(_) => return code(AGAIN),
            };
            let Ok(line) = serde_json::to_string(&order) else {
                return code(AGAIN);
            };
            if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                return code(AGAIN);
            }
            next = client.next().await;
        }
    };
    tokio::select! {
        ended = orders => ended,
        () = instances::claude_ended(context) => Output::default(),
    }
}

async fn came(input: &[u8], context: &Context) -> Output {
    let Ok(came) = serde_json::from_slice::<Came>(input) else {
        return Output::default();
    };
    let claude_session = came.session_id;
    let tell = came.tell.map(|told| DriveAsk::Tell {
        claude_session: claude_session.clone(),
        told,
    });
    let ran = came.ran.map(|Ended { id, how }| DriveAsk::Ran {
        claude_session: claude_session.clone(),
        id,
        how,
    });
    let said = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        for ask in tell.into_iter().chain(ran) {
            client.request(&Request::Drive(ask)).await?;
        }
        Ok(())
    });
    match said.await {
        // A daemon that refuses will refuse the same again.
        Ok(()) | Err(AgentError::Client(murmur_client::ClientError::Refused(_))) => {
            Output::default()
        }
        Err(_) => code(AGAIN),
    }
}
