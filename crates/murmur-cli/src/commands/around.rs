//! `murmur around`: people on the same net who share no room with this Human.

mod answers;
mod cards;

use murmur_core::{Label, Named, check_name};
use murmur_proto::{
    AroundAsk, AroundReply, BlockedSource, KnockInfo, NetAsked, NetPerson, NetRoom, PeopleAsk,
    PeopleReply, Reply, Request, Status,
};

use self::answers::enter;
pub use self::{
    answers::{accept, refuse},
    cards::knock as card,
};
use super::{Outcome, finish};
use crate::{
    CliError, Env,
    args::{Around, AroundWhat, Switch},
    daemon::Daemon,
    error::exit,
    ids::matches,
    look::Tone,
    text::clean,
};

const LIST: &str = "murmur around requests";
/// What others then see.
const NAME_SHOWN: &str = "Everybody on your net who uses murmur can then see this name, and ask \
                          you for an agent. They see no agent, no machine name and no message. \
                          You decide about each request.";
const ROOM_SHOWN: &str = "Everybody on your net who uses murmur can then see the name of this \
                          room, its description and your name. They can ask to join. They see \
                          nothing of what is in the room. You decide about each request.";

fn ask(ask: AroundAsk) -> Request {
    Request::People(PeopleAsk::Around(ask))
}

pub async fn run(env: &mut Env, args: Around) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let daemon = &mut daemon;
    match args.command.unwrap_or(AroundWhat::List) {
        AroundWhat::List => look(env, daemon).await,
        AroundWhat::FindMe { to, name, yes } => find_me(env, daemon, to, name, yes.yes).await,
        AroundWhat::ShowRoom { to, yes } => {
            let shown = to == Switch::On;
            if shown {
                env.note(ROOM_SHOWN);
                env.confirm("Show this room on your net?", yes.yes)?;
            }
            let reply = daemon
                .perform(env, &ask(AroundAsk::ShowRoom { shown }))
                .await?;
            let done = match shown {
                true => "Others on your net can see this room now, and ask to join.",
                false => "Others on your net do not see this room any more.",
            };
            finish(env, &reply, done)
        }
        AroundWhat::AskJoin {
            room,
            why,
            name,
            owner,
        } => join(env, daemon, (&room, owner.as_deref()), name, why).await,
        AroundWhat::AskAgent {
            person,
            why,
            time,
            yes,
        } => agent(env, daemon, &person, (why, time.0), yes.yes).await,
        AroundWhat::Requests => requests(env, daemon).await,
        AroundWhat::Accept { id, yes } => {
            let knock = knock(env, daemon, &id).await?;
            accept(env, daemon, &knock, yes.yes).await
        }
        AroundWhat::Refuse { id, why, block } => {
            let knock = knock(env, daemon, &id).await?;
            refuse(env, daemon, &knock, why, block).await
        }
        AroundWhat::Enter { id, machine } => enter(env, daemon, &id, machine.as_deref()).await,
        AroundWhat::TakeBack { id } => {
            let one = asked(env, daemon, &id).await?;
            let request = ask(AroundAsk::Back { id: one.id });
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, "This request is gone.")
        }
        AroundWhat::Blocked => blocked(env, daemon).await,
        AroundWhat::Unblock { source } => {
            let all = mine(env, daemon).await?.1.blocked;
            if !all.iter().any(|one| one.source == source) {
                return Err(CliError::Usage {
                    message: format!("you did not block {}", clean(&source)),
                    fix: "run `murmur around blocked` to see all".into(),
                });
            }
            let request = ask(AroundAsk::Unblock { source });
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, "They can ask you again.")
        }
    }
}

#[derive(Default)]
struct Mine {
    name: Option<Label>,
    shown: Option<bool>,
    asked: Vec<NetAsked>,
    knocks: Vec<KnockInfo>,
    blocked: Vec<BlockedSource>,
}

async fn mine(env: &mut Env, daemon: &mut Daemon) -> Result<(Reply, Mine), CliError> {
    let reply = daemon.perform(env, &ask(AroundAsk::Mine)).await?;
    let Reply::People(PeopleReply::Around(AroundReply::Mine {
        name,
        shown,
        asked,
        knocks,
        blocked,
    })) = reply.clone()
    else {
        return Err(CliError::UnexpectedReply);
    };
    let mine = Mine {
        name,
        shown,
        asked,
        knocks,
        blocked,
    };
    Ok((reply, mine))
}

async fn found(
    env: &mut Env,
    daemon: &mut Daemon,
) -> Result<(Reply, Vec<NetPerson>, usize), CliError> {
    env.note("Looking on your net...");
    let reply = daemon.perform(env, &ask(AroundAsk::Look)).await?;
    match &reply {
        Reply::People(PeopleReply::Around(AroundReply::Found { people, silent })) => {
            let (people, silent) = (people.clone(), *silent);
            Ok((reply, people, silent))
        }
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn look(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let (reply, people, silent) = found(env, daemon).await?;
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let (_, mine) = mine(env, daemon).await?;
    let look = env.look();
    let mut text: String = people.iter().map(|one| cards::person(&look, one)).collect();
    if people.is_empty() {
        text += "Nobody on your net shows a name or a room.\n";
    }
    if silent > 0 {
        text += &look.paint(
            Tone::Quiet,
            &format!(
                "{silent} other computers show nothing. Their people have no murmur, an older \
                 one, or did not turn this on.\n"
            ),
        );
    }
    text.push('\n');
    text += &match &mine.name {
        Some(name) => format!("Others can see your name: {name}\n"),
        None => look.commands(
            Tone::Plain,
            "Others cannot see you. `murmur around find-me on --as <name>` changes that.\n",
        ),
    };
    if let Some(shown) = mine.shown {
        text += match shown {
            true => "Others can see this room.\n",
            false => "Others cannot see this room.\n",
        };
    }
    env.print(text.trim_end())?;
    Ok(exit::OK)
}

/// The name that this Human has in the room shown.
fn own_name(status: &Status) -> Option<Label> {
    let own = status.humans.iter().find(|human| human.is_you);
    own.and_then(|human| human.name.clone())
}

fn chosen(given: Option<String>, status: &Status) -> Result<Label, CliError> {
    match given {
        Some(name) => Ok(check_name(Named::Human, &name)?),
        None => own_name(status).ok_or_else(|| CliError::Usage {
            message: "the others would not know who you are".into(),
            fix: "add `--as <your name>`".into(),
        }),
    }
}

async fn find_me(
    env: &mut Env,
    daemon: &mut Daemon,
    to: Switch,
    name: Option<String>,
    yes: bool,
) -> Outcome {
    let name = match to {
        Switch::On => Some(chosen(name, &daemon.status().await?)?),
        Switch::Off => None,
    };
    if let Some(name) = &name {
        env.note(NAME_SHOWN);
        env.confirm(&format!("Show others on your net the name {name}?"), yes)?;
    }
    let done = match &name {
        Some(name) => format!("Others on your net can see the name {name} now."),
        None => "Others on your net do not see your name any more.".into(),
    };
    let request = ask(AroundAsk::FindMe { name });
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
}

async fn join(
    env: &mut Env,
    daemon: &mut Daemon,
    (wanted, owner): (&str, Option<&str>),
    name: Option<String>,
    why: String,
) -> Outcome {
    let name = chosen(name, &daemon.status().await?)?;
    let (_, people, _) = found(env, daemon).await?;
    let fits = |room: &NetRoom| {
        let is_owner = |owner: &str| room.owner.as_ref().is_some_and(|one| one.as_str() == owner);
        room.name.as_str() == wanted && owner.is_none_or(is_owner)
    };
    let mut all: Vec<_> = people
        .iter()
        .flat_map(|one| one.rooms.iter().map(move |room| (one, room)))
        .filter(|(_, room)| fits(room))
        .collect();
    // The same room can be on several machines of its owner.
    let first = all.first().map(|(_, room)| room.id.clone());
    if all.iter().all(|(_, room)| Some(&room.id) == first.as_ref()) {
        all.truncate(1);
    }
    let [(one, room)] = all.as_slice() else {
        let message = match all.is_empty() {
            true => format!("nobody on your net shows a room called {}", clean(wanted)),
            false => format!("more than one room is called {}", clean(wanted)),
        };
        return Err(CliError::Usage {
            message,
            fix: "run `murmur around` to see all, and name the owner with `--owner`".into(),
        });
    };
    let request = ask(AroundAsk::AskJoin {
        address: one.address,
        machine: one.machine,
        room: (*room).clone(),
        name,
        why,
    });
    let reply = daemon.perform(env, &request).await?;
    let done = format!(
        "You asked to join {wanted}. The owner can answer for 7 days. `{LIST}` shows the answer."
    );
    finish(env, &reply, &done)
}

async fn agent(
    env: &mut Env,
    daemon: &mut Daemon,
    person: &str,
    (why, millis): (String, Option<u64>),
    yes: bool,
) -> Outcome {
    let of = check_name(Named::Human, person)?;
    let status = daemon.status().await?;
    let room = status.room.ok_or(CliError::UnexpectedReply)?;
    let (_, people, _) = found(env, daemon).await?;
    let mut all = people.iter().filter(|one| one.name.as_ref() == Some(&of));
    let one = match (all.next(), all.next()) {
        (Some(one), None) => one,
        (None, _) => {
            return Err(CliError::Usage {
                message: format!("nobody on your net shows the name {of}"),
                fix: "run `murmur around` to see who is there".into(),
            });
        }
        (Some(_), Some(_)) => {
            return Err(CliError::Usage {
                message: format!("more than one computer shows the name {of}"),
                fix: "ask the person which one is theirs, and use the page or the window".into(),
            });
        }
    };
    let account = one.account.as_deref().unwrap_or("nobody it knows");
    env.note(&format!(
        "{of} gets an invitation to your room {room}. If they say yes, they enter it, and can \
         then lend you an agent there. The net says that this computer belongs to {}.",
        clean(account)
    ));
    env.confirm(&format!("Ask {of} for an agent?"), yes)?;
    let request = ask(AroundAsk::AskAgent {
        address: one.address,
        machine: one.machine,
        of: of.clone(),
        why,
        millis,
    });
    let reply = daemon.perform(env, &request).await?;
    let done = format!(
        "You asked {of} for an agent. They can answer for 1 day. `{LIST}` shows the answer."
    );
    finish(env, &reply, &done)
}

async fn requests(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let (reply, mine) = mine(env, daemon).await?;
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let knocks = mine.knocks.iter().map(|one| cards::knock(&look, one));
    let asked = mine.asked.iter().map(|one| cards::asked(&look, one));
    let blocks: Vec<_> = knocks.chain(asked).collect();
    let text = blocks.join("\n");
    env.print(match text.is_empty() {
        true => "You asked nobody on your net, and nobody asks you.",
        false => text.trim_end(),
    })?;
    Ok(exit::OK)
}

async fn blocked(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let (_, mine) = mine(env, daemon).await?;
    if env.json {
        env.print_json(&mine.blocked)?;
        return Ok(exit::OK);
    }
    let line = |one: &BlockedSource| format!("{} (called {})\n", clean(&one.source), one.name);
    let text: String = mine.blocked.iter().map(line).collect();
    env.print(match text.is_empty() {
        true => "You blocked nobody on your net.",
        false => text.trim_end(),
    })?;
    Ok(exit::OK)
}

async fn knock(env: &mut Env, daemon: &mut Daemon, typed: &str) -> Result<KnockInfo, CliError> {
    let all = mine(env, daemon).await?.1.knocks;
    let mut found = all.into_iter().filter(|one| matches(typed, one.id));
    found.next().ok_or_else(|| CliError::UnknownItem {
        id: typed.into(),
        list: LIST,
    })
}

async fn asked(env: &mut Env, daemon: &mut Daemon, typed: &str) -> Result<NetAsked, CliError> {
    let all = mine(env, daemon).await?.1.asked;
    let typed = typed.to_ascii_lowercase();
    let mut found = all.into_iter().filter(|one| one.id == typed);
    found.next().ok_or(CliError::UnknownItem {
        id: typed,
        list: LIST,
    })
}
