//! The background hook that wakes an idle Claude when a message arrives.

use std::time::Duration;

use murmur_client::{Client, ClientError};
use murmur_proto::{Event, Item, Reply, Request};
use tokio::time::{Instant, sleep, sleep_until};

use crate::{
    Context, Output,
    context::{Answer, within},
    frame,
    hook::Input,
    instances,
};

/// How long one hook waits. It ends just before the timeout in hooks.json, so
/// that Claude Code never stops it while it is taking a message. Messages that
/// arrive later stay queued for the agent's next turn.
pub const WAIT_LIMIT: Duration = Duration::from_secs(86_400 - 60);

/// Claude Code shows stderr to Claude and starts a turn on this exit code.
const WAKE: u8 = 2;
const STOP_REPORTED: Duration = Duration::from_millis(50);
const FIRST_PAUSE: Duration = Duration::from_millis(250);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
/// Connections that break this quickly, this often, will not get better.
const SHORT_WAIT: Duration = Duration::from_secs(10);
const MAX_SHORT_WAITS: u32 = 20;

pub(crate) async fn wait(input: &Input, context: &Context) -> Answer {
    let started = Instant::now();
    let messages = tokio::select! {
        messages = next_messages(input, context) => messages,
        () = sleep(WAIT_LIMIT) => None,
        // Otherwise it would take messages that no one reads.
        () = instances::claude_ended(context) => None,
    };
    let Some((items, client)) = messages else {
        return Answer::default();
    };
    let shown = frame::messages(&items, frame::HOOK_BUDGET);
    if shown.is_empty() {
        return Answer::with_messages(Output::default(), client);
    }
    // The first Stop hook runs at the same time and must not report last.
    sleep_until(started + STOP_REPORTED).await;
    start_turn(input, context, &items).await;
    let output = Output {
        stderr: format!(
            "murmur woke you because a message arrived.\n{shown}\
             To answer, call murmur's send tool with the sender as `to` and the id as \
             `reply_to`. If no answer is needed, just finish.\n"
        ),
        code: WAKE,
        ..Output::default()
    };
    Answer::with_messages(output, client)
}

/// `None` means there is nothing more to wait for: a newer hook took over, or
/// this instance is not enabled.
async fn next_messages(input: &Input, context: &Context) -> Option<(Vec<Item>, Client)> {
    let request = Request::Wait {
        claude_session: input.session_id.clone(),
    };
    let again = input.turn(false, false, Some(String::new()));
    match keep_asking(context, &request, &again).await.ok()? {
        (Reply::Items { items }, client) if !items.is_empty() => Some((items, client)),
        _ => None,
    }
}

/// As `insist`, for those who do not care why there is no reply.
pub(crate) async fn through_restarts(
    context: &Context,
    request: &Request,
    again: &Request,
) -> Option<Reply> {
    insist(context, request, again).await.ok()
}

/// Makes a request that the daemon answers only when something happens, and
/// makes it again after the daemon restarted. `again` comes before it then, since
/// a restarted daemon takes every agent for offline. Fails if the daemon is not
/// there at first, refuses, or keeps ending the connection.
pub(crate) async fn insist(
    context: &Context,
    request: &Request,
    again: &Request,
) -> Result<Reply, ClientError> {
    let answered = keep_asking(context, request, again).await;
    answered.map(|(reply, _)| reply)
}

/// As `insist`, with the connection on which to confirm messages.
async fn keep_asking(
    context: &Context,
    request: &Request,
    again: &Request,
) -> Result<(Reply, Client), ClientError> {
    let mut was_connected = false;
    let mut short_waits = 0;
    let mut pause = FIRST_PAUSE;
    loop {
        let started = Instant::now();
        match attempt(context, request, again, &mut was_connected).await {
            Ok(answered) => return Ok(answered),
            Err(error @ ClientError::Refused(_)) => return Err(error),
            Err(error) if !was_connected => return Err(error),
            Err(ClientError::NotRunning) => {}
            Err(_) if started.elapsed() >= SHORT_WAIT => {
                short_waits = 0;
                pause = FIRST_PAUSE;
            }
            Err(_) => short_waits += 1,
        }
        if short_waits >= MAX_SHORT_WAITS {
            return Err(ClientError::Disconnected);
        }
        sleep_until(Instant::now() + pause).await;
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

async fn attempt(
    context: &Context,
    request: &Request,
    again: &Request,
    was_connected: &mut bool,
) -> Result<(Reply, Client), ClientError> {
    let mut client = Client::connect(&context.socket).await?;
    if std::mem::replace(was_connected, true) {
        client.request(again).await?;
    }
    Ok((client.take(request).await?, client))
}

/// Being woken is not a prompt, so no other hook reports this turn.
async fn start_turn(input: &Input, context: &Context, items: &[Item]) {
    let sender = items.iter().find_map(|item| match &item.event {
        Event::Message(message) => Some(frame::sender(item, message)),
        _ => None,
    });
    let activity = format!("Reading a message from {}", sender.unwrap_or_default());
    let turn = input.turn(true, false, Some(activity));
    let _ = within(Duration::from_secs(1), async {
        let mut client = Client::connect(&context.socket).await?;
        Ok(client.request(&turn).await?)
    })
    .await;
}
