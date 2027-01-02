//! `murmur requests`: everything that needs the Human's yes, apart from messages and
//! questions. That is a role that moves, a change that somebody asks for, and a
//! task.
//! Asking is not accepting, since agents can ask as well.

mod role;

use murmur_core::Label;
use murmur_proto::{
    ChangeInfo, ContextProposal, KnockInfo, Reply, Request, RoleRequest, Status, TaskInfo,
    TaskWish, Waiting, WishInfo,
};
pub use role::*;

use super::{Outcome, around, changes, contexts, finish, person, tasks, versions};
use crate::{
    CliError, Env,
    args::Requests,
    daemon::{Daemon, this_machine},
    error::exit,
    ids::{matches, short},
    look::Look,
    text::indent,
};

const LIST: &str = "murmur requests";

/// What waits, and the room it belongs to if that is not the one shown.
pub struct Open<T = RoleRequest> {
    /// Its ID and name.
    room: Option<(String, Label)>,
    pub request: T,
}

impl<T> Open<T> {
    pub fn is_here(&self) -> bool {
        self.room.is_none()
    }

    /// This machine's name in that room, as far as it is known.
    pub fn own<'a>(&self, status: &'a Status) -> Option<&'a Label> {
        this_machine(status).filter(|_| self.is_here())
    }
}

// There are never many of these.
#[allow(clippy::large_enum_variant)]
enum Asked {
    Role(RoleRequest),
    Change(ChangeInfo),
    Task(TaskInfo, TaskWish),
    Context(ContextProposal),
    /// Of another person, for an agent.
    Wish(WishInfo),
    /// Of somebody on the net who is in no room with this Human.
    Knock(KnockInfo),
}

impl Asked {
    fn is(&self, typed: &str) -> bool {
        match self {
            Self::Role(request) => matches(typed, request.id),
            Self::Change(change) => matches(typed, change.id),
            Self::Context(one) => matches(typed, one.id),
            Self::Wish(wish) => matches(typed, wish.id),
            Self::Knock(knock) => matches(typed, knock.id),
            Self::Task(task, _) => task.key.eq_ignore_ascii_case(typed.trim()),
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Role(one), Self::Role(other)) => one.id == other.id,
            (Self::Change(one), Self::Change(other)) => one.id == other.id,
            (Self::Context(one), Self::Context(other)) => one.id == other.id,
            (Self::Wish(one), Self::Wish(other)) => one.id == other.id,
            // Keys are only the same within a room.
            _ => false,
        }
    }
}

/// Those of the room shown, and of all others if none was named.
async fn all(
    daemon: &mut Daemon,
    env: &mut Env,
    status: &Status,
) -> Result<Vec<Open<Asked>>, CliError> {
    let changes = status.changes.iter().cloned().map(Asked::Change);
    let roles = status.role_requests.iter().cloned().map(Asked::Role);
    let tasks = status.tasks.iter().filter_map(|task| {
        let wish = tasks::wish(task)?;
        Some(Asked::Task(task.clone(), wish))
    });
    let texts = contexts::open(env, daemon).await?.into_iter();
    let texts = texts.map(Asked::Context);
    let here = roles.chain(changes).chain(tasks).chain(texts);
    let mut all: Vec<_> = here
        .map(|request| Open {
            room: None,
            request,
        })
        .collect();
    let shown = status.rooms.iter().find(|room| room.is_shown);
    let shown = shown.map(|room| room.id.clone());
    let is_here_only = env.room.is_some() || status.rooms.len() < 2;
    // What people ask for is only in the inbox.
    let Reply::Inbox { items, .. } = daemon.request(env, &Request::Inbox).await? else {
        return match is_here_only {
            true => Ok(all),
            false => Err(CliError::UnexpectedReply),
        };
    };
    for item in items {
        let is_shown = Some(&item.room) == shown.as_ref();
        if is_here_only && !is_shown {
            continue;
        }
        let person = match &item.what {
            Waiting::Wish { wish } => Some(Asked::Wish(wish.clone())),
            Waiting::Knock { knock } => Some(Asked::Knock(knock.clone())),
            _ => None,
        };
        if let Some(request) = person {
            let room = (!is_shown).then_some((item.room, item.room_name));
            all.push(Open { room, request });
            continue;
        }
        let request = match item.what {
            Waiting::Role { request } => Asked::Role(request),
            Waiting::Change { change } => Asked::Change(change),
            Waiting::Context { proposal } => Asked::Context(proposal),
            Waiting::Task { task, wish } if Some(&item.room) != shown.as_ref() => {
                Asked::Task(task, wish)
            }
            _ => continue,
        };
        if !all.iter().any(|open| open.request.is_same(&request)) {
            all.push(Open {
                room: Some((item.room, item.room_name)),
                request,
            });
        }
    }
    Ok(all)
}

/// Only those about a role that moves.
pub async fn roles(
    daemon: &mut Daemon,
    env: &mut Env,
    status: &Status,
) -> Result<Vec<Open>, CliError> {
    let all = all(daemon, env, status).await?.into_iter();
    let role = |open: Open<Asked>| match open.request {
        Asked::Role(request) => Some(Open {
            room: open.room,
            request,
        }),
        _ => None,
    };
    Ok(all.filter_map(role).collect())
}

pub async fn run(env: &mut Env, command: Option<Requests>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let mut status = daemon.status().await?;
    let mut open = all(&mut daemon, env, &status).await?;
    let id = match &command {
        None | Some(Requests::List) => return list(env, &status, &open),
        Some(
            Requests::Accept { id, .. } | Requests::Deny { id, .. } | Requests::Withdraw { id },
        ) => id.clone(),
    };
    let mut found = (0..open.len()).filter(|index| open[*index].request.is(&id));
    let place = match (found.next(), found.next()) {
        (Some(place), None) => place,
        (Some(_), Some(_)) => return Err(CliError::AmbiguousItem(id)),
        (None, _) => return Err(CliError::UnknownItem { id, list: LIST }),
    };
    let Open { room, request } = open.swap_remove(place);
    if let Some((room, _)) = room {
        // This machine can have another name there, and the PIN is that one's.
        env.room = Some(room);
        daemon = Daemon::connect(env).await?;
        status = daemon.status().await?;
    }
    let daemon = &mut daemon;
    let request = match (request, command) {
        (Asked::Wish(wish), Some(Requests::Deny { why, .. })) => {
            return person::say_no(env, daemon, &wish, why.unwrap_or_default()).await;
        }
        (Asked::Wish(_), _) => {
            return Err(CliError::Usage {
                message: "to say yes, you choose the agent that you lend".into(),
                fix: format!("run `murmur person lend {id} <agent>`"),
            });
        }
        (Asked::Knock(knock), Some(Requests::Deny { why, .. })) => {
            let why = why.unwrap_or_default();
            return around::refuse(env, daemon, &knock, why, false).await;
        }
        (Asked::Knock(knock), Some(Requests::Accept { .. })) => {
            return around::accept(env, daemon, &knock, false).await;
        }
        (Asked::Context(one), command) => {
            return match command {
                Some(Requests::Accept { edit, note, .. }) => {
                    contexts::accept(env, daemon, one, edit, note).await
                }
                Some(Requests::Deny { why, .. }) => contexts::refuse(env, daemon, &one, why).await,
                _ => contexts::withdraw(env, daemon, &one).await,
            };
        }
        (_, Some(Requests::Accept { edit, note, .. })) if edit || note.is_some() => {
            return Err(CliError::Usage {
                message: "only a text about how agents work takes --edit or --note".into(),
                fix: format!("run `murmur requests accept {id}`"),
            });
        }
        other => other,
    };
    let (request, command) = request;
    let has_words = matches!(&command, Some(Requests::Deny { why: Some(_), .. }));
    match (request, command) {
        (Asked::Task(task, wish), Some(Requests::Accept { .. })) => {
            let done = tasks::answer(env, daemon, (&task, wish), true, None).await?;
            finish(env, &Reply::Done, &done)
        }
        (Asked::Task(task, wish), Some(Requests::Deny { why, .. })) => {
            let done = tasks::answer(env, daemon, (&task, wish), false, why).await?;
            finish(env, &Reply::Done, &done)
        }
        (_, Some(Requests::Deny { .. })) if has_words => Err(CliError::Usage {
            message: "only a task or a text takes a reason".into(),
            fix: format!("run `murmur requests deny {id}`"),
        }),
        (Asked::Change(change), Some(Requests::Accept { .. })) => {
            changes::accept(env, daemon, &status, change).await
        }
        (Asked::Change(change), Some(Requests::Deny { .. })) => {
            changes::deny(env, daemon, &change).await
        }
        (Asked::Role(request), Some(Requests::Accept { .. })) => {
            accept(env, daemon, &status, &request).await
        }
        (Asked::Role(request), Some(Requests::Deny { .. })) => {
            let (id, name) = (request.id, short(request.id));
            let answer = Request::AnswerRole { id, allow: false };
            let reply = daemon.perform(env, &answer).await?;
            finish(env, &reply, &format!("Refused {name}. Nothing moves."))
        }
        (Asked::Role(request), _) => {
            let (id, name) = (request.id, short(request.id));
            let reply = daemon.perform(env, &Request::CancelRole { id }).await?;
            finish(env, &reply, &format!("Withdrew {name}. Nothing moves."))
        }
        _ => Err(CliError::Usage {
            message: "only a request to move a role, or a proposal for a text, can be withdrawn"
                .into(),
            fix: format!("run `murmur requests deny {id}` to say no"),
        }),
    }
}

fn as_json(status: &Status, open: &[Open<Asked>]) -> serde_json::Value {
    let (mut roles, mut changes, mut tasks) = (Vec::new(), Vec::new(), Vec::new());
    let (mut texts, mut wishes) = (Vec::new(), Vec::new());
    for open in open {
        let room = open.room.as_ref().map(|(_, name)| name);
        let room = room.or(status.room.as_ref());
        match &open.request {
            Asked::Role(request) => {
                roles.push(serde_json::json!({ "room": room, "request": request }));
            }
            Asked::Change(change) => {
                changes.push(serde_json::json!({ "room": room, "change": change }));
            }
            Asked::Context(one) => {
                texts.push(serde_json::json!({ "room": room, "proposal": one }));
            }
            Asked::Wish(wish) => {
                wishes.push(serde_json::json!({ "room": room, "wish": wish }));
            }
            Asked::Knock(knock) => {
                wishes.push(serde_json::json!({ "room": room, "knock": knock }));
            }
            Asked::Task(task, wish) => {
                tasks.push(serde_json::json!({ "room": room, "task": task, "wish": wish }));
            }
        }
    }
    serde_json::json!({ "requests": roles, "changes": changes, "tasks": tasks, "contexts": texts,
        "wishes": wishes,
        "versions": status.versions, "update": versions::open_notice(status) })
}

fn list(env: &mut Env, status: &Status, open: &[Open<Asked>]) -> Outcome {
    if env.json {
        env.print_json(&as_json(status, open))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let updates = versions::blocks(&look, status);
    if open.is_empty() && !updates.is_empty() {
        env.print(&updates.join("\n"))?;
        return Ok(exit::OK);
    }
    if open.is_empty() {
        env.print(
            "Nothing waits for your yes. Changes that agents ask for, tasks that are ready for \
             you, and roles that are to move are listed here.",
        )?;
        return Ok(exit::OK);
    }
    let blocks = open.iter().map(|open| block(&look, status, open));
    let blocks: Vec<_> = updates.into_iter().chain(blocks).collect();
    let has = |kind: fn(&Asked) -> bool| open.iter().any(|open| kind(&open.request));
    let mut hints = Vec::new();
    if has(|asked| matches!(asked, Asked::Change(_))) {
        hints.push(format!(
            "{} `murmur requests accept <id>` shows a change again and asks you, and `murmur \
             requests deny <id>` refuses it.",
            changes::CARE
        ));
    }
    if has(|asked| matches!(asked, Asked::Role(_))) {
        hints.push(format!(
            "{CARE} `murmur requests deny <id>` refuses it, and `murmur requests withdraw <id>` \
             takes it back."
        ));
    }
    if has(|asked| matches!(asked, Asked::Context(_))) {
        hints.push(
            "`murmur requests accept <id> --edit` changes a proposed text first, and `murmur \
             requests withdraw <id>` puts away an answer."
                .into(),
        );
    }
    let text = blocks.join("\n") + "\n" + &look.hint(&hints.join(" "));
    env.print(&text)?;
    Ok(exit::OK)
}

fn block(look: &Look, status: &Status, open: &Open<Asked>) -> String {
    let room = open.room.as_ref().map(|(_, name)| name);
    let place = match room {
        Some(name) => format!("  In your room {name}\n"),
        None => String::new(),
    };
    match &open.request {
        Asked::Role(request) => {
            let next = indent(&what_next(request, open.own(status)), 2, look.width);
            format!("{}\n{next}", role::card(look, request, room))
        }
        Asked::Change(change) => {
            let here = room.is_none().then_some(status);
            changes::card(look, change, here, &short(change.id)) + &place
        }
        Asked::Context(one) => contexts::card(look, one) + &place,
        Asked::Task(task, wish) => tasks::card(look, task, *wish) + &place,
        Asked::Wish(wish) => person::card(look, wish) + &place,
        Asked::Knock(knock) => around::card(look, knock) + &place,
    }
}
