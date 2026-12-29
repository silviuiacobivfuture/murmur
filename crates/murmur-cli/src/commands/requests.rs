//! `murmur requests`: requests to move the main machine, or where new
//! leads start.
//! Asking is not accepting, since agents can ask as well. What is accepted here
//! counts for this machine only, and the daemon decides whether that is enough.

use murmur_core::Label;
use murmur_proto::{ROLE_REQUEST_MILLIS, Reply, Request, Role, RoleRequest, Status, Waiting};

use super::{Outcome, finish, versions};
use crate::{
    CliError, Env,
    args::Requests,
    daemon::{Daemon, this_machine},
    error::exit,
    ids::{matches, short},
    look::{Look, Tone},
    refused::Refused,
    text::indent,
};

const LIST: &str = "murmur requests";
pub const CARE: &str = "An agent could have asked for this as well. Accept it only if you want it \
                        yourself.";

/// A request, and the room it belongs to if that is not the one shown.
pub struct Open {
    /// Its ID and name.
    room: Option<(String, Label)>,
    pub request: RoleRequest,
}

impl Open {
    pub fn is_here(&self) -> bool {
        self.room.is_none()
    }

    /// This machine's name in that room, as far as it is known.
    pub fn own<'a>(&self, status: &'a Status) -> Option<&'a Label> {
        this_machine(status).filter(|_| self.is_here())
    }
}

/// What this machine can say about a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Can {
    /// Accept it for this machine, or refuse it.
    Answer,
    Withdraw,
    /// Both sides accepted.
    Wait,
}

impl Can {
    pub fn of(request: &RoleRequest) -> Self {
        match request {
            it if it.holder_accepted && it.receiver_accepted => Self::Wait,
            it if it.is_side => Self::Answer,
            _ => Self::Withdraw,
        }
    }
}

/// Those of the room shown, and of all others if none was named.
pub async fn all(
    daemon: &mut Daemon,
    env: &mut Env,
    status: &Status,
) -> Result<Vec<Open>, CliError> {
    let here = status.role_requests.iter().map(|request| Open {
        room: None,
        request: request.clone(),
    });
    let mut all: Vec<_> = here.collect();
    if env.room.is_some() || status.rooms.len() < 2 {
        return Ok(all);
    }
    let Reply::Inbox { items, .. } = daemon.request(env, &Request::Inbox).await? else {
        return Err(CliError::UnexpectedReply);
    };
    for item in items {
        if let Waiting::Role { request } = item.what
            && !all.iter().any(|open| open.request.id == request.id)
        {
            all.push(Open {
                room: Some((item.room, item.room_name)),
                request,
            });
        }
    }
    Ok(all)
}

pub async fn run(env: &mut Env, command: Option<Requests>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let mut status = daemon.status().await?;
    let mut open = all(&mut daemon, env, &status).await?;
    let id = match &command {
        None | Some(Requests::List) => return list(env, &status, &open),
        Some(Requests::Accept { id } | Requests::Deny { id } | Requests::Withdraw { id }) => id,
    };
    let mut found = (0..open.len()).filter(|index| matches(id, open[*index].request.id));
    let place = match (found.next(), found.next()) {
        (Some(place), None) => place,
        (Some(_), Some(_)) => return Err(CliError::AmbiguousItem(id.clone())),
        (None, _) => {
            return Err(CliError::UnknownItem {
                id: id.clone(),
                list: LIST,
            });
        }
    };
    let Open { room, request } = open.swap_remove(place);
    if let Some((room, _)) = room {
        // This machine can have another name there, and the PIN is that one's.
        env.room = Some(room);
        daemon = Daemon::connect(env).await?;
        status = daemon.status().await?;
    }
    let (id, name) = (request.id, short(request.id));
    match command {
        Some(Requests::Accept { .. }) => accept(env, &mut daemon, &status, &request).await,
        Some(Requests::Deny { .. }) => {
            let request = Request::AnswerRole { id, allow: false };
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &format!("Refused {name}. Nothing moves."))
        }
        _ => {
            let reply = daemon.perform(env, &Request::CancelRole { id }).await?;
            finish(env, &reply, &format!("Withdrew {name}. Nothing moves."))
        }
    }
}

async fn accept(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    request: &RoleRequest,
) -> Outcome {
    if request.holder_away {
        return Err(page_only(status, request).into());
    }
    // An answer through a pipe or from Claude Code is not one by hand.
    if env.inside_claude || !env.can_ask() {
        return Err(Refused::ByHand.into());
    }
    let own = this_machine(status);
    let is_part = own.is_some_and(|own| *own == request.holder || *own == request.to);
    if is_part && Can::of(request) != Can::Answer {
        env.print(&what_next(request, own))?;
        return Ok(exit::OK);
    }
    // The daemon refuses it on any other machine, so nothing is asked there.
    if is_part {
        let look = env.err_look();
        env.note(&card(&look, request, None));
        env.note(CARE);
        let own = own.map_or("this machine", Label::as_str);
        env.confirm_with(&format!("Accept it for {own}?"), false)?;
    }
    let id = request.id;
    let answer = Request::AnswerRole { id, allow: true };
    let reply = daemon.perform(env, &answer).await?;
    // The other side may have answered while this one was thinking.
    let now = daemon.status().await?;
    let now = now.role_requests.iter().find(|open| open.id == id);
    let done = accepted(now.unwrap_or(request), own);
    finish(env, &reply, &done)
}

pub fn page_only(status: &Status, request: &RoleRequest) -> Refused {
    let page = status.web.as_ref().or(status.roles.page_url.as_ref());
    Refused::PageOnly {
        to: request.to.clone(),
        page: page.cloned(),
    }
}

/// What to say once this machine accepted.
pub fn accepted(request: &RoleRequest, own: Option<&Label>) -> String {
    let RoleRequest { holder, to, .. } = request;
    let (other, has_accepted) = match own == Some(holder) {
        true => (to, request.receiver_accepted),
        false => (holder, request.holder_accepted),
    };
    if has_accepted {
        return format!(
            "Accepted. It moves to {to} now, which takes up to a minute. `{}` shows how it is.",
            see(request.role)
        );
    }
    format!(
        "Accepted for {}. Nothing moves until you accept it on {other} too: `murmur requests \
         accept {}` there, or murmur's window.",
        own.map_or("this machine", Label::as_str),
        short(request.id)
    )
}

fn see(role: Role) -> &'static str {
    match role {
        Role::Main => "murmur main",
        Role::Lead => "murmur lead",
    }
}

pub fn title(request: &RoleRequest) -> String {
    let RoleRequest { holder, to, .. } = request;
    match request.role {
        Role::Main => format!("The role of the main machine is to move from {holder} to {to}"),
        Role::Lead => format!("New leads are to start on {to}, and not on {holder} any more"),
    }
}

/// What moves, and what happens then.
fn moves(request: &RoleRequest) -> String {
    let RoleRequest { holder, to, .. } = request;
    let moves = match request.role {
        Role::Main => format!(
            "{to} then serves the page for all of your rooms, and {holder} does not. The page \
             stops for a moment, and your paired phones are taken along. Agents, rooms and \
             messages stay where they are."
        ),
        Role::Lead => format!(
            "A new lead of this room then starts on {to} if you name no other machine. \
             The one that leads now stays where it runs, and so does everything else."
        ),
    };
    format!("{moves} If {to} cannot take it within a minute, everything stays as it is.")
}

/// Where an answer is missing, and how to give it.
pub fn what_next(request: &RoleRequest, own: Option<&Label>) -> String {
    let RoleRequest { holder, to, .. } = request;
    let id = short(request.id);
    let there = format!("`murmur requests accept {id}`");
    let (given, taken) = (request.holder_accepted, request.receiver_accepted);
    if given && taken {
        return "You accepted on both machines. It is moving, which takes up to a minute.".into();
    }
    if request.holder_away {
        return format!(
            "{holder} is away and cannot be asked. So only an answer on the page of {to} counts, \
             on your phone or in a browser. If {holder} comes back later, it finds {to} in its \
             place."
        );
    }
    let page = "Or accept it once on the page or your phone, which counts for both machines.";
    if let Some(own) = own.filter(|own| request.is_side && (*own == holder || *own == to)) {
        let (other, has_accepted) = if own == holder {
            (to, taken)
        } else {
            (holder, given)
        };
        return match has_accepted {
            true => format!(
                "{other} accepted already. {there} accepts it for {own}, and then it moves."
            ),
            false => format!(
                "{there} accepts it for {own}. Nothing moves until you do that on {other} too. \
                 {page}"
            ),
        };
    }
    let missing = match (given, taken) {
        (true, _) => to.to_string(),
        (_, true) => holder.to_string(),
        _ => format!("{holder} and on {to}"),
    };
    format!("Accept it with {there} on {missing}. {page}")
}

/// All about one request, since the answer depends on it.
pub fn card(look: &Look, request: &RoleRequest, room: Option<&Label>) -> String {
    let RoleRequest { holder, to, .. } = request;
    let end = request.at.saturating_add(ROLE_REQUEST_MILLIS);
    let left = match end.saturating_sub(look.now).div_ceil(60_000) {
        0 => "about to end".into(),
        minutes => format!("open for about {minutes} more min"),
    };
    let side = |name: &Label, about: &str, has_accepted: bool| {
        let (tone, word) = match has_accepted {
            true => (Tone::Good, "accepted"),
            false => (Tone::Quiet, "not accepted yet"),
        };
        format!("  {name}, which {about}: {}\n", look.paint(tone, word))
    };
    let room = room.map_or(String::new(), |name| format!(", in your room {name}"));
    let title = look.paint(Tone::Move, &format!("? {}", title(request)));
    let mut text = format!(
        "{title}  {}\n",
        look.paint(Tone::Strong, &short(request.id))
    );
    text += &format!(
        "  Asked for on {} at {}{room}, {left}\n",
        request.from,
        look.time(request.at)
    );
    text += &side(holder, "has it now", request.holder_accepted);
    text += &side(to, "would get it", request.receiver_accepted);
    text + &indent(&moves(request), 2, look.width)
}

fn list(env: &mut Env, status: &Status, open: &[Open]) -> Outcome {
    if env.json {
        let shown = status.room.as_ref();
        let one = |open: &Open| {
            let room = open.room.as_ref().map(|(_, name)| name).or(shown);
            serde_json::json!({ "session": room, "request": open.request })
        };
        let all: Vec<_> = open.iter().map(one).collect();
        env.print_json(&serde_json::json!({ "requests": all,
            "versions": status.versions,
            "update": versions::open_notice(status),
        }))?;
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
            "No role is waiting to move. `murmur main <machine>` and `murmur lead --on <machine>` ask \
             for that.",
        )?;
        return Ok(exit::OK);
    }
    let blocks = open.iter().map(|open| {
        let room = open.room.as_ref().map(|(_, name)| name);
        let next = what_next(&open.request, open.own(status));
        let next = indent(&next, 2, look.width);
        format!("{}\n{next}", card(&look, &open.request, room))
    });
    let blocks: Vec<_> = updates.into_iter().chain(blocks).collect();
    let hint = format!(
        "{CARE} `murmur requests deny <id>` refuses it, and `murmur requests withdraw <id>` takes \
         it back."
    );
    let text = blocks.join("\n") + "\n" + &look.hint(&hint);
    env.print(&text)?;
    Ok(exit::OK)
}
