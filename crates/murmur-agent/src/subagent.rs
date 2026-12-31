//! The hooks that run inside of subagents. They take what the Human wrote to exactly
//! this one. What they print reaches only this one, and never its agent.

use std::time::Duration;

use murmur_client::Client;
use murmur_proto::{Item, Reply, Request, SubagentAsk};
use serde_json::Value;

use crate::{
    AgentError, Context, Output,
    context::{Answer, within},
    frame,
    hook::{Input, add_context},
    task_hook::hold_back,
};

/// Claude waits for these hooks, one after every tool.
const LIMIT: Duration = Duration::from_secs(1);

/// Whether the input can be from a subagent. The input of a tool can be large, and
/// most tools are used by agents, so it is not read for that.
pub(crate) fn may_be_in_one(input: &[u8]) -> bool {
    const FIELD: &[u8] = b"\"agent_id\"";
    input.windows(FIELD.len()).any(|part| part == FIELD)
}

/// `PostToolUse`: shows what waits together with the result of the tool.
pub(crate) async fn used_tool(input: &Input, context: &Context) -> Answer {
    if input.agent_id.is_empty() {
        return Answer::default();
    }
    let ask = SubagentAsk::Take {
        claude_session: input.session_id.clone(),
        id: input.agent_id.clone(),
        kind: input.agent_type.clone(),
    };
    take(ask, context, |said| add_context("PostToolUse", said)).await
}

/// `SubagentStop`: goes on with what waits. Never twice in a row, so that it cannot go
/// round in circles. What comes later is reported as too late.
pub(crate) async fn stop(input: &Input, context: &Context) -> Answer {
    let ends = input.stop_hook_active == Value::Bool(true);
    take(ended(input, ends, false), context, hold_back).await
}

/// `StopFailure` in a subagent, which says nothing about its agent.
pub(crate) async fn failed(input: &Input, context: &Context) -> Answer {
    take(ended(input, true, true), context, hold_back).await
}

fn ended(input: &Input, ends: bool, failed: bool) -> SubagentAsk {
    SubagentAsk::Stop {
        claude_session: input.session_id.clone(),
        id: input.agent_id.clone(),
        kind: input.agent_type.clone(),
        said: input.last_assistant_message.clone().unwrap_or_default(),
        ends,
        failed,
    }
}

async fn take(ask: SubagentAsk, context: &Context, show: impl Fn(&str) -> Output) -> Answer {
    let Ok((items, handing)) = within(LIMIT, ask_daemon(ask, context)).await else {
        return Answer::default();
    };
    let said = frame::to_subagent(&items);
    match said.is_empty() {
        true => Answer::default(),
        false => Answer::with_messages(show(&said), handing),
    }
}

async fn ask_daemon(
    ask: SubagentAsk,
    context: &Context,
) -> Result<(Vec<Item>, Client), AgentError> {
    let mut client = Client::connect(&context.socket).await?;
    match client.take(&Request::Subagents(ask)).await? {
        Reply::Items { items } => Ok((items, client)),
        _ => Err(AgentError::UnexpectedReply),
    }
}
