//! Requests about roles, dialogs, the inbox and the work of agents. The rest is
//! in `requests`.

use murmur_engine::EngineError;
use murmur_proto::{Reply, Request};

use crate::{
    DaemonError, dialogs, house::House, hub::Hub, inbox, main_role, phones, start, takeover, work,
};

/// `is_page`: the client showed the pass of this machine's page.
pub(crate) async fn handle(
    house: &House,
    hub: &Hub,
    request: Request,
    is_page: bool,
) -> Result<Reply, DaemonError> {
    match request {
        Request::AskRole { role, to } => takeover::ask(house, hub, role, &to)?,
        Request::AnswerRole { id, allow } => takeover::answer(house, hub, id, allow, is_page)?,
        Request::CancelRole { id } => takeover::cancel(house, hub, id)?,
        Request::SetMainOrder { order } => main_role::set_order(house, hub, &order)?,
        Request::StartOrchestrator { machine, folder } => {
            start::start(house, hub, &machine, folder)?;
        }
        Request::WaitForOrchestrator => start::wait(hub)?,
        Request::AllowStart { allowed } => start::allow(house, hub, allowed)?,
        Request::Handover {
            claude_session,
            key,
        } => {
            let text = start::handover(house, &claude_session, &key)?;
            return Ok(Reply::Handover { text });
        }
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
        Request::Inbox => return inbox::list(house),
        Request::MarkRead { answers } => inbox::mark(hub, &answers)?,
        Request::Transcript {
            claude_session,
            path,
        } => work::remember(hub, &claude_session, &path)?,
        Request::Work(ask) => return Ok(Reply::Work(work::page(hub, ask).await?)),
        Request::Block(ask) => return Ok(Reply::Block(work::block(hub, ask).await?)),
        // `requests` names those that come here.
        _ => return Err(EngineError::Internal.into()),
    }
    Ok(Reply::Done)
}
