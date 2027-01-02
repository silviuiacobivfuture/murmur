//! Carries out requests from local clients.

use std::sync::Arc;

use murmur_core::Label;
use murmur_engine::{Draft, Engine};
use murmur_proto::{Activity, Invitation, Reply, Request, SubagentEnd, TurnEnd};

use crate::{
    DaemonError, InvitationError, agents, asks, backup, changes,
    clients::By,
    clipboard, control, defaults, dispatch, drive, entering, files, find, fleet, guard,
    handover::{self, Handed},
    house::{House, Room},
    hub::{Active, now},
    human, invite, join, log, login, messages, nets, own, preview, route, router, search,
    shared::{self, POPUPS},
    sounds, ssh, start,
    status::status,
    subagents,
    tasks::turns,
    upkeep,
};

const MAX_HISTORY: u16 = 500;

/// What to do once the client has the reply.
pub(crate) enum After {
    Nothing,
    /// Find out whether the messages arrived.
    Handed(Handed),
    /// It is with this room from now on.
    Entered(Arc<Room>),
    /// This machine has left the room.
    Forget,
    /// Begin all connections again, since they keep the way they began with.
    Reconnect,
    /// Open everything again, on another net.
    Reopen,
    /// Try this net, and then open everything again.
    Try(Label),
}

pub(crate) async fn handle(
    house: &House,
    room: &Arc<Room>,
    request: Request,
    by: By,
) -> Result<(Reply, After), DaemonError> {
    let Room { hub, net, .. } = &**room;
    let reply = match request {
        Request::Status => Reply::Status(login::seen(status(house, hub)?, &by)),
        Request::CreateRoom {
            room: name,
            machine,
            password,
            another,
            pin,
        } => {
            let protection = defaults::protection(house, password, pin, &by.compared).await?;
            let entered = entering::create(house, name, machine, another, protection).await?;
            return Ok((Reply::Done, After::Entered(entered)));
        }
        Request::Nets => Reply::Nets(nets::nets(hub).await?),
        Request::ChangeNets { change, password } => {
            if nets::change(hub, change, password).await? {
                return Ok((Reply::Done, After::Reopen));
            }
            Reply::Done
        }
        Request::FindRooms => find::find(hub, net).await?,
        Request::Join {
            through,
            machine,
            password,
            room,
            another,
        } => {
            let to = join::Destination { through, room };
            let entered = entering::join(house, to, machine, password, another).await?;
            return Ok((Reply::Done, After::Entered(entered)));
        }
        Request::Invite {
            human,
            owner,
            password,
        } => invite::create(house, room, (human, owner), password, &by.compared).await?,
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
            let invitation: Invitation = code.0.parse().map_err(|_| InvitationError::Invalid)?;
            if invitation.is_own && !own {
                return Err(InvitationError::JoinsInviter.into());
            }
            let entered = entering::accept(house, (invitation, None), machine, another).await?;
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
        Request::ChangePassword { password, current } => {
            own::password::change(&house.shared()?, current, password, &by.compared).await?;
            Reply::Done
        }
        secret @ (Request::SetPin { .. } | Request::ResetPin { .. }) => {
            guard::change(house, hub, secret, &by.compared).await?;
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
            changes::leave(hub).await?;
            return Ok((Reply::Done, After::Forget));
        }
        Request::EnableAgent {
            claude_session,
            name,
            title,
            folder,
            switch: _,
        } => {
            let joining = agents::Joining {
                claude_session: &claude_session,
                name,
                title,
                folder: &folder,
            };
            agents::join(house, room, &by, joining)?
        }
        Request::DisableAgent { claude_session } => {
            hub.update(|engine| engine.disable_agent(&claude_session, now()))?;
            Reply::Done
        }
        Request::FindAgent { claude_session } => Reply::Enabled {
            address: hub.with(|active| active.engine.address(&claude_session))?,
        },
        Request::AgentOffline { claude_session } => {
            hub.update(|engine| turns::claude_ended(engine, &claude_session, TurnEnd::Closed))?;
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
            end,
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
                turns::note(engine, &claude_session, working, end).map(|()| answered)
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
            hub.update(|engine| match running {
                true => engine.subagent_runs(&claude_session, &id, &kind, now()),
                false => engine.subagent_ended(&claude_session, &id, SubagentEnd::Done, "", now()),
            })?;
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
            fleet::restart(hub, &agent, &by).await?;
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
                why: router::why_of(&from, why),
                next,
                together,
                ..Draft::default()
            };
            let messages = hub.update(|engine| engine.send(from, &to, draft, now()))?;
            hub.tell(Activity::HistoryChanged);
            Reply::Sent { messages }
        }
        Request::Handover {
            claude_session,
            key,
        } => {
            let joined = start::handover(house, &claude_session, &key)?;
            let after = joined.handed.map_or(After::Nothing, After::Handed);
            let reply = Reply::Handover {
                text: joined.text,
                joined: joined.is_agent,
            };
            return Ok((reply, after));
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
            let ask = |e: &mut Engine| e.ask_human(&claude_session, &text, &why, options, now());
            let question = hub.update(ask)?;
            hub.tell(Activity::HistoryChanged);
            Reply::Asked { question }
        }
        Request::Decide {
            message,
            allow,
            note,
        } => {
            hub.update(|engine| engine.decide_with(message, allow, &note, now()))?;
            Reply::Done
        }
        request @ (Request::SetPolicy { .. }
        | Request::SetLead { .. }
        | Request::StartLead { .. }) => changes::make(house, hub, &by, &request).await?,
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
            let items = hub.with(page)?;
            Reply::Items { items }
        }
        Request::Storage => Reply::Storage(upkeep::storage(hub)?),
        Request::SetPopups { popups } => {
            hub.with(|active| shared::save_here(&active.engine, POPUPS, &popups))?;
            hub.changed();
            Reply::Done
        }
        Request::Sounds(ask) => sounds::handle(house, ask, &by).await?,
        Request::SetFastSending { enabled } => {
            upkeep::set_fast_sending(house, enabled)?;
            return Ok((Reply::Done, After::Reconnect));
        }
        request @ (Request::AskRole { .. }
        | Request::AnswerRole { .. }
        | Request::CancelRole { .. }
        | Request::SetMainOrder { .. }
        | Request::PairPhone
        | Request::RevokePhone { .. }
        | Request::Page(_)
        | Request::SetWeb { .. }
        | Request::WaitForLead
        | Request::AllowStart { .. }
        | Request::Start(_)
        | Request::PhonePasses { .. }
        | Request::DialogDone { .. }
        | Request::AnswerDialog { .. }
        | Request::Inbox
        | Request::MarkRead { .. }
        | Request::Title(_)
        | Request::Transcript { .. }
        | Request::Work(_)
        | Request::Block(_)
        | Request::Machine(_)
        | Request::App(_)
        | Request::SetLimits { .. }
        | Request::SetFileLimits { .. }) => dispatch::handle(house, hub, request, &by).await?,
        request @ (Request::Room(_)
        | Request::Change(_)
        | Request::Task(_)
        | Request::Plane(_)
        | Request::Arrange(_)
        | Request::Updates(_)
        | Request::Context(_)) => asks::handle(house, hub, request, &by).await?,
        Request::Defaults(ask) => defaults::handle(house, hub, ask, &by).await?,
        Request::Route(ask) => route::handle(house, ask, &by).await?,
        Request::Subagents(ask) => return subagents::handle(hub, ask),
        Request::Messages(ask) => messages::handle(hub, ask)?,
        Request::Find(ask) => search::handle(hub, ask, &by)?,
        Request::Transfers(ask) => messages::transfers(hub, &ask)?,
        Request::Ssh(ask) => ssh::handle(house, hub, ask, &by).await?,
        Request::Drive(ask) => return drive::handle(house, room, ask, by).await,
        Request::Control(ask) => return control::handle(house, room, ask, by).await,
        Request::Local(ask) => control::local(house, ask).await?,
        Request::People(ask) => return human::people(house, room, ask, &by).await,
        Request::Share(ask) => human::share(hub, ask, &by).await?,
        Request::Backup(ask) => return backup::handle(house, ask, &by).await,
        Request::Log(ask) => log::reply(house, ask, &by).await?,
        Request::Login(ask) => own::handle(&house.shared()?, ask, &by.compared).await?,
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
