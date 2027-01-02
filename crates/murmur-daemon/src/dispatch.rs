//! Requests about roles, dialogs, the inbox and the work of agents. The rest is
//! in `requests`.

use std::sync::Arc;

use murmur_engine::EngineError;
use murmur_proto::{AppAsk, LogAsk, Reply, Request};

use crate::{
    DaemonError,
    clients::By,
    dialogs,
    house::House,
    hub::{Hub, now},
    human::Shown,
    inbox, machine, main_role, phones, router, start, takeover, trust, upkeep, work,
};

pub(crate) async fn handle(
    house: &House,
    hub: &Arc<Hub>,
    request: Request,
    by: &By,
) -> Result<Reply, DaemonError> {
    let is_page = by.is_page;
    match request {
        Request::AskRole { role, to } => takeover::ask(house, hub, role, &to)?,
        Request::AnswerRole { id, allow } => takeover::answer(house, hub, id, allow, is_page)?,
        Request::CancelRole { id } => takeover::cancel(house, hub, id)?,
        Request::SetMainOrder { order } => main_role::set_order(house, hub, &order)?,
        Request::SetWeb { enabled } => main_role::set_page(house, hub, enabled).await?,
        Request::WaitForLead => start::wait(hub)?,
        Request::AllowStart { allowed: true } => {
            start::allow(house, hub, Shown::Here(by), None, None).await?;
        }
        Request::AllowStart { allowed: false } => start::forbid(house)?,
        Request::Start(ask) => return start::handle(house, hub, ask, by).await,
        // With the codes, whoever asks could get into every page.
        Request::PhonePasses { .. } if !is_page => return Err(DaemonError::Locked),
        Request::PhonePasses { phone, held } => {
            let passes = phones::passes(house, phone, &held)?;
            return Ok(Reply::Passes { passes });
        }
        Request::DialogDone {
            claude_session,
            ask,
            answers,
        } => dialogs::done(hub, &claude_session, &ask, &answers)?,
        Request::AnswerDialog { dialog, reply } => dialogs::answer(hub, dialog, reply)?,
        Request::Inbox => return inbox::list(house, by.reads),
        Request::MarkRead { answers } => {
            // Those of the router are in no room.
            if !router::mark(house, &answers)? {
                inbox::mark(hub, &answers)?;
            }
        }
        Request::Transcript {
            claude_session,
            path,
        } => work::remember(hub, &claude_session, &path)?,
        Request::Title(ask) => {
            let title = hub.with(|active| active.engine.give_title(&ask.claude_session, now()))?;
            return Ok(Reply::Title {
                title: title.map(Into::into),
            });
        }
        Request::Work(ask) => return Ok(Reply::Work(work::page(hub, ask).await?)),
        Request::Block(ask) => return Ok(Reply::Block(work::block(hub, ask).await?)),
        Request::Machine(ask) => return machine::reply(hub, ask).await,
        Request::App(AppAsk::Set { enabled }) => trust::set(house, hub, enabled)?,
        Request::SetLimits { limits } => upkeep::set_limits(hub, limits)?,
        Request::SetFileLimits { limits } => upkeep::set_file_limits(hub, limits)?,
        // `requests` names those that come here.
        _ => return Err(EngineError::Internal.into()),
    }
    Ok(Reply::Done)
}

/// The Claude instance that a request is about, if it is about one.
pub(crate) fn instance(request: &Request) -> Option<&str> {
    match request {
        Request::EnableAgent { claude_session, .. }
        | Request::DisableAgent { claude_session }
        | Request::FindAgent { claude_session }
        | Request::AgentOffline { claude_session }
        | Request::AskUser { claude_session, .. }
        | Request::Turn { claude_session, .. }
        | Request::Subagent { claude_session, .. }
        | Request::Launched { claude_session, .. }
        | Request::Receive { claude_session }
        | Request::Wait { claude_session }
        | Request::Handover { claude_session, .. }
        | Request::OpenDialog { claude_session, .. }
        | Request::DialogDone { claude_session, .. }
        | Request::Transcript { claude_session, .. } => Some(claude_session),
        Request::Title(ask) => Some(&ask.claude_session),
        Request::Subagents(ask) => ask.claude_session(),
        Request::Route(ask) => ask.claude_session(),
        Request::Log(LogAsk::ByAgent { claude_session, .. }) => Some(claude_session),
        Request::Drive(ask) => ask.claude_session(),
        _ => None,
    }
}
