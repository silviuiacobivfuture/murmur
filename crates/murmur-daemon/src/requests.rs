//! Carries out requests from local clients.

use std::sync::Arc;

use murmur_core::Label;
use murmur_engine::{Draft, Engine};
use murmur_proto::{Activity, Invitation, Reply, Request};

use crate::{
    DaemonError, InvitationError, agents,
    clients::By,
    clipboard, dispatch, files, find, fleet, guard,
    handover::{self, Handed},
    house::{House, Room},
    hub::{Active, now},
    invite, join, main_role, nets, phones, preview,
    shared::{self, POPUPS},
    start,
    status::status,
    upkeep, web,
};

const MAX_HISTORY: u16 = 500;

/// What to do once the client has the reply.
pub(crate) enum After {
    Nothing,
    /// Find out whether the messages arrived.
    Handed(Handed),
    /// It is with this session from now on.
    Entered(Arc<Room>),
    /// This machine has left the session.
    Forget,
    /// Open everything again, on another net.
    Reopen,
}

pub(crate) async fn handle(
    house: &House,
    room: &Arc<Room>,
    request: Request,
    by: By,
) -> Result<(Reply, After), DaemonError> {
    let Room { hub, net, .. } = &**room;
    let reply = match request {
        Request::Status => Reply::Status(status(house, hub)?),
        Request::CreateSession {
            session,
            machine,
            password,
            another,
        } => {
            let create = async |room: Arc<Room>, known: Vec<(_, Label)>| {
                if known.iter().any(|(_, name)| *name == session) {
                    return Err(DaemonError::SessionNameTaken(session));
                }
                join::create(&room.hub, &room.net, session, machine, password).await
            };
            let entered = house.enter(another, create).await?;
            // The session is there. If the page cannot start, the Human is told.
            let _ = main_role::begin(house, &entered.hub).await;
            return Ok((Reply::Done, After::Entered(entered)));
        }
        Request::Nets => Reply::Nets(nets::nets(hub).await?),
        Request::ChangeNets { change, password } => {
            if nets::change(hub, change, password).await? {
                return Ok((Reply::Done, After::Reopen));
            }
            Reply::Done
        }
        Request::FindSessions => find::find(hub, net).await?,
        Request::Join {
            through,
            machine,
            password,
            session,
            another,
        } => {
            let to = join::Destination { through, session };
            let join = async |room: Arc<Room>, known: Vec<([u8; 16], _)>| {
                let known = known.into_iter().map(|(id, _)| id).collect();
                join::join(&room.hub, &room.net, to, machine, password, known).await
            };
            let entered = house.enter(another, join).await?;
            return Ok((Reply::Done, After::Entered(entered)));
        }
        Request::Invite {
            human,
            owner,
            password,
        } => invite::create(room, human, owner, password).await?,
        Request::CancelInvitation { human } => {
            invite::cancel(hub, &human)?;
            Reply::Done
        }
        Request::AcceptInvitation {
            code,
            machine,
            another,
            own,
        } => {
            let invitation = code.0.parse::<Invitation>();
            let invitation = invitation.map_err(|_| InvitationError::Invalid)?;
            if invitation.is_own && !own {
                return Err(InvitationError::JoinsInviter.into());
            }
            let accept = async |room: Arc<Room>, known: Vec<([u8; 16], _)>| {
                let known = known.into_iter().map(|(id, _)| id).collect();
                join::accept(&room.hub, &room.net, invitation, machine, known).await
            };
            let entered = house.enter(another, accept).await?;
            return Ok((Reply::Done, After::Entered(entered)));
        }
        Request::NameHuman { name } => {
            hub.update(|engine| engine.name_human(engine.human_of(engine.id()), name, now()))?;
            Reply::Done
        }
        Request::RemoveHuman { human } => {
            hub.update(|engine| engine.remove_human(&human, now()))?;
            Reply::Done
        }
        Request::ChangePassword { password } => {
            join::change_password(hub, password).await?;
            Reply::Done
        }
        Request::SetPin { current, new } => {
            guard::set_pin(hub, current, new).await?;
            Reply::Done
        }
        Request::ResetPin { password, new } => {
            guard::reset_pin(hub, password, new).await?;
            Reply::Done
        }
        Request::RemoveMachine { machine } => {
            hub.update(|engine| engine.remove(&machine, now()))?;
            Reply::Done
        }
        Request::RenameMachine { machine, name } => {
            hub.update(|engine| engine.rename_machine(&machine, name, now()))?;
            Reply::Done
        }
        Request::DismissAgent { agent } => {
            hub.update(|engine| engine.dismiss_agent(&agent, now()))?;
            Reply::Done
        }
        Request::Leave => {
            if !hub.has_session() {
                return Err(DaemonError::NoSession);
            }
            // Leaving must work even for a machine that was already removed.
            let _ = hub.with(|active| active.engine.leave(now()));
            hub.changed();
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            // Only what is on the disk by now can be promised.
            tokio::task::block_in_place(|| hub.profile.begin_erasing())?;
            return Ok((Reply::Done, After::Forget));
        }
        Request::EnableAgent {
            claude_session,
            name,
            title,
            folder,
            switch: _,
        } => {
            let address = agents::enable(house, room, &claude_session, name, title, &folder)?;
            Reply::Enabled { address }
        }
        Request::DisableAgent { claude_session } => {
            hub.update(|engine| engine.disable_agent(&claude_session, now()))?;
            Reply::Done
        }
        Request::FindAgent { claude_session } => Reply::Enabled {
            address: hub.with(|active| active.engine.address(&claude_session))?,
        },
        Request::AgentOffline { claude_session } => {
            hub.update(|engine| engine.agent_offline(&claude_session, now()))?;
            start::ended(hub, &claude_session);
            Reply::Done
        }
        Request::Turn {
            claude_session,
            working,
            by_user,
            activity,
            title,
            answer,
        } => {
            let answered = hub.update(|engine| {
                let answered = match answer.filter(|_| !working) {
                    Some(text) => engine.answer(&claude_session, &text, now())?,
                    None => false,
                };
                engine.turn(
                    &claude_session,
                    working,
                    by_user,
                    activity.as_deref(),
                    title.as_deref(),
                    now(),
                )?;
                Ok::<_, murmur_engine::EngineError>(answered)
            })?;
            if answered {
                hub.tell(Activity::HistoryChanged);
            }
            Reply::Done
        }
        Request::Subagent {
            claude_session,
            id,
            kind,
            running,
        } => {
            hub.update(|engine| engine.subagent(&claude_session, id, &kind, running, now()))?;
            Reply::Done
        }
        Request::Update { machines } => {
            fleet::update(hub, machines)?;
            Reply::Done
        }
        Request::UpdateEnded { failure } => {
            fleet::update_ended(hub, failure);
            Reply::Done
        }
        Request::RestartAgent { agent } => {
            fleet::restart(hub, &agent)?;
            Reply::Done
        }
        Request::Launched {
            claude_session,
            launcher,
        } => {
            fleet::launched(hub, claude_session, launcher);
            Reply::Done
        }
        Request::Send {
            from,
            to,
            text,
            files,
            reply_to,
            why,
            next,
            together,
        } => {
            let attachments = files::import(&*hub.blobs()?, &files)?;
            let draft = Draft {
                text,
                attachments,
                reply_to,
                why,
                next,
                together,
            };
            let messages = hub.update(|engine| engine.send(from, &to, draft, now()))?;
            hub.tell(Activity::HistoryChanged);
            Reply::Sent { messages }
        }
        Request::Receive { claude_session } => {
            let (items, handed) = handover::take(hub, &claude_session, false)?;
            return Ok((Reply::Items { items }, After::Handed(handed)));
        }
        Request::AskUser {
            claude_session,
            text,
            why,
            options,
        } => {
            let ask = |engine: &mut Engine| {
                engine.ask_human(&claude_session, &text, &why, options, now())
            };
            let question = hub.update(ask)?;
            hub.tell(Activity::HistoryChanged);
            Reply::Asked { question }
        }
        Request::SetOrchestrator { agent } => {
            hub.update(|engine| engine.set_orchestrator(&agent, now()))?;
            Reply::Done
        }
        Request::Decide {
            message,
            allow,
            note,
        } => {
            hub.update(|engine| engine.decide_with(message, allow, &note, now()))?;
            Reply::Done
        }
        Request::SetPolicy { scope, policy } => {
            hub.update(|engine| engine.set_policy(&scope, policy, now()))?;
            Reply::Done
        }
        Request::SetTeam {
            team,
            agent,
            member,
        } => {
            hub.update(|engine| engine.set_team(team, agent, member, now()))?;
            Reply::Done
        }
        Request::CopyText { text } => {
            clipboard::copy_text(house, room, text).await?;
            Reply::Done
        }
        Request::CopyFiles { files } => {
            clipboard::copy_files(house, room, files).await?;
            Reply::Done
        }
        Request::AddFiles { files } => Reply::Added {
            files: clipboard::add_files(house, room, files).await?,
        },
        Request::Paste { resume } => Reply::Pasted(clipboard::paste(house, resume).await?),
        Request::ContinuePaste => {
            clipboard::ask_to_continue(house)?;
            Reply::Done
        }
        Request::ForgetPaste => {
            clipboard::forget(house)?;
            Reply::Done
        }
        Request::SaveFile {
            hash,
            folder,
            packed,
        } => {
            let file = files::find(hub, &hash)?.ok_or(DaemonError::FileUnavailable)?;
            files::fetch(hub, &file).await?;
            Reply::Saved {
                path: files::save(hub, &file, &folder, packed)?,
            }
        }
        Request::Preview { hash, side } => Reply::Preview {
            picture: preview::make(hub, &hash, side).await?,
        },
        Request::History {
            before,
            limit,
            with,
        } => {
            let limit = usize::from(limit.min(MAX_HISTORY));
            let page = |active: &mut Active| {
                let engine = &active.engine;
                engine.history_for(by.reads, with.as_ref(), before, limit)
            };
            let items = hub.with(page);
            Reply::Items { items: items? }
        }
        Request::Storage => Reply::Storage(upkeep::storage(hub)?),
        Request::SetLimits { limits } => {
            upkeep::set_limits(hub, limits)?;
            Reply::Done
        }
        Request::SetFileLimits { limits } => {
            upkeep::set_file_limits(hub, limits)?;
            Reply::Done
        }
        Request::SetPopups { popups } => {
            hub.with(|active| shared::save_here(&active.engine, POPUPS, &popups))?;
            hub.changed();
            Reply::Done
        }
        Request::SetFastSending { enabled } => {
            upkeep::set_fast_sending(house, enabled)?;
            Reply::Done
        }
        Request::SetWeb { enabled } => {
            main_role::set_page(house, hub, enabled).await?;
            Reply::Done
        }
        Request::PairPhone => web::pair(house, hub).await?,
        Request::RevokePhone { phone } => {
            phones::remove(&*web::home(house, hub)?, &phone)?;
            Reply::Done
        }
        request @ (Request::AskRole { .. }
        | Request::AnswerRole { .. }
        | Request::CancelRole { .. }
        | Request::SetMainOrder { .. }
        | Request::StartOrchestrator { .. }
        | Request::WaitForOrchestrator
        | Request::AllowStart { .. }
        | Request::Handover { .. }
        | Request::PhonePasses { .. }
        | Request::DialogDone { .. }
        | Request::AnswerDialog { .. }
        | Request::Inbox
        | Request::MarkRead { .. }
        | Request::Transcript { .. }
        | Request::Work(_)
        | Request::Block(_)) => dispatch::handle(house, hub, request, by.is_page).await?,
        // Handled by `clients`, since they use the connection themselves.
        Request::Select { .. }
        | Request::Subscribe
        | Request::Received
        | Request::Wait { .. }
        | Request::Launch { .. }
        | Request::OpenDialog { .. }
        | Request::Unlock { .. } => Reply::Done,
    };
    Ok((reply, After::Nothing))
}
