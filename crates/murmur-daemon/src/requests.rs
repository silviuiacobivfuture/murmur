//! Carries out requests from local clients.

use std::sync::Arc;

use murmur_client::{ClientError, Lines, Stream};
use murmur_engine::{Draft, Engine};
use murmur_proto::{Activity, Failure, Reply, Request};
use tokio::{sync::broadcast::error::RecvError, task::block_in_place};

use crate::{
    DaemonError, files, fleet,
    guard::{self, Unlocked},
    handover::{self, Handed, next_request, wait, write},
    hub::{Hub, Net, lock, now},
    join, nets, preview,
    shared::{self, FAST_SENDING, POPUPS},
    status::status,
    upkeep, web,
};

const MAX_HISTORY: u16 = 500;

/// What to do once the client has the reply.
enum After {
    Nothing,
    /// Find out whether the messages arrived.
    Handed(Handed),
    Restart,
    /// Open everything again, on another net.
    Reopen,
}

/// Serves one client until it disconnects.
pub(crate) async fn serve(hub: Arc<Hub>, net: Net, stream: Stream) {
    let mut lines = Lines::new(stream);
    let mut unlocked = Unlocked::No;
    let mut handed = None;
    loop {
        let request = match next_request(&mut lines, handed.take()).await {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(error) => {
                let _ = write(&mut lines, &Reply::Failed(error.failure())).await;
                return;
            }
        };
        let done = match request {
            Request::Received => Ok(None),
            Request::Subscribe => stream_activity(&hub, &mut lines).await.map(|()| None),
            Request::Wait { claude_session } => wait(&hub, &mut lines, claude_session).await,
            Request::Launch { launcher } => {
                let waited = fleet::wait(&hub, &mut lines, launcher).await;
                waited.map(|()| None)
            }
            Request::Unlock { pin } => {
                let reply = match guard::unlock_client(&hub, pin).await {
                    Ok(shown) => {
                        unlocked = shown;
                        Reply::Done
                    }
                    Err(error) => {
                        unlocked = Unlocked::No;
                        Reply::Failed(Failure::from(&error))
                    }
                };
                write(&mut lines, &reply).await.map(|()| None)
            }
            request => {
                let result = match guard::check(&hub, &unlocked, &request) {
                    Ok(()) => handle(&hub, &net, request).await,
                    Err(error) => Err(error),
                };
                let (reply, after) = match result {
                    Ok(answer) => answer,
                    Err(error) => (Reply::Failed(Failure::from(&error)), After::Nothing),
                };
                respond(&hub, &mut lines, &reply, after).await
            }
        };
        match done {
            Ok(next) => handed = next,
            Err(_) => return,
        }
    }
}

async fn respond(
    hub: &Hub,
    lines: &mut Lines<Stream>,
    reply: &Reply,
    after: After,
) -> Result<Option<Handed>, ClientError> {
    let written = write(lines, reply).await;
    match after {
        After::Nothing => {}
        After::Handed(handed) => return written.map(|()| Some(handed)),
        // Even if the client is gone, or the machine would have left the
        // session without forgetting it.
        After::Restart => hub.restart.notify_one(),
        After::Reopen => hub.reopen.notify_one(),
    }
    written.map(|()| None)
}

async fn handle(
    hub: &Arc<Hub>,
    net: &Net,
    request: Request,
) -> Result<(Reply, After), DaemonError> {
    let reply = match request {
        Request::Status => Reply::Status(status(hub)?),
        Request::CreateSession {
            session,
            machine,
            password,
        } => {
            join::create(hub, session, machine, password).await?;
            Reply::Done
        }
        Request::Nets => Reply::Nets(nets::nets(hub).await?),
        Request::ChangeNets { change, password } => {
            if nets::change(hub, change, password).await? {
                return Ok((Reply::Done, After::Reopen));
            }
            Reply::Done
        }
        Request::FindSessions => Reply::Sessions {
            sessions: join::find(hub, net).await?,
        },
        Request::Join {
            through,
            machine,
            password,
        } => {
            join::join(hub, net, through, machine, password).await?;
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
            return Ok((Reply::Done, After::Restart));
        }
        Request::EnableAgent {
            claude_session,
            name,
            title,
            folder,
        } => Reply::Enabled {
            address: hub.update(|engine| {
                engine.enable_agent(&claude_session, name, title.as_deref(), &folder, now())
            })?,
        },
        Request::DisableAgent { claude_session } => {
            hub.update(|engine| engine.disable_agent(&claude_session, now()))?;
            Reply::Done
        }
        Request::FindAgent { claude_session } => Reply::Enabled {
            address: hub.with(|active| active.engine.address(&claude_session))?,
        },
        Request::AgentOffline { claude_session } => {
            hub.update(|engine| engine.agent_offline(&claude_session, now()))?;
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
            hub.update(|engine| engine.copy_text(text, now()))?;
            hub.tell(Activity::HistoryChanged);
            Reply::Done
        }
        Request::CopyFiles { files } => {
            let files = files::import(&*hub.blobs()?, &files)?;
            hub.update(|engine| engine.copy_files(files, now()))?;
            hub.tell(Activity::HistoryChanged);
            Reply::Done
        }
        Request::SaveFile { hash, folder } => {
            let file = files::find(hub, &hash)?.ok_or(DaemonError::FileUnavailable)?;
            files::fetch(hub, &file).await?;
            let blobs = hub.blobs()?;
            let path = block_in_place(|| blobs.export(&hash, &folder, &file.name))?;
            Reply::Saved { path }
        }
        Request::Preview { hash, side } => Reply::Preview {
            picture: preview::make(hub, &hash, side).await?,
        },
        Request::History { before, limit } => {
            let limit = usize::from(limit.min(MAX_HISTORY));
            Reply::Items {
                items: hub.with(|active| active.engine.history(before, limit))?,
            }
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
            hub.with(|active| shared::save_here(&active.engine, FAST_SENDING, &enabled))?;
            upkeep::apply_sending(hub, net)?;
            // Connections keep the way they began with, so they begin again.
            for link in lock(&hub.links).values() {
                link.peer.connection.close(0_u32.into(), b"changed");
            }
            hub.changed();
            Reply::Done
        }
        Request::SetWeb { enabled } => {
            web::set(hub, enabled).await?;
            Reply::Done
        }
        Request::PairPhone => web::pair(hub).await?,
        Request::RevokePhone { phone } => {
            web::revoke(hub, &phone)?;
            Reply::Done
        }
        // Handled by `serve`, since they use the connection themselves.
        Request::Subscribe
        | Request::Received
        | Request::Wait { .. }
        | Request::Launch { .. }
        | Request::Unlock { .. } => Reply::Done,
    };
    Ok((reply, After::Nothing))
}

async fn stream_activity(hub: &Hub, lines: &mut Lines<Stream>) -> Result<(), ClientError> {
    let mut activity = hub.activity.subscribe();
    write(lines, &Reply::Done).await?;
    loop {
        let next = tokio::select! {
            next = activity.recv() => next,
            // The client says nothing more, so this only ends when it leaves.
            _ = lines.read::<Request>() => return Err(ClientError::Disconnected),
        };
        match next {
            Ok(activity) => write(lines, &Reply::Activity(activity)).await?,
            // A slow client missed something, so it should look at everything.
            Err(RecvError::Lagged(_)) => {
                for all in [Activity::StatusChanged, Activity::HistoryChanged] {
                    write(lines, &Reply::Activity(all)).await?;
                }
            }
            Err(RecvError::Closed) => return Err(ClientError::Disconnected),
        }
    }
}
