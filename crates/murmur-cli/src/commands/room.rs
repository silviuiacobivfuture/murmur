//! `murmur join`, `leave` and `room`, and the steps they share with setup.

use std::net::SocketAddr;

use murmur_client::ClientError;
use murmur_core::{Label, NameCheck, Named, check_name};
use murmur_proto::{Failure, FoundRoom, Reply, Request, RoomState, RoomThere, Secret};

use super::{NO_ROOM, Outcome, changes, finish, login, there, welcome};
use crate::{
    CliError, Env, args,
    daemon::{Daemon, PASSWORD},
    env::machine_name,
    prompt::Offer,
    talk::or_interrupted,
    text::clean,
};

const TRIES: usize = 3;
const NOT_IN: &str = "This machine is one of yours, but came into no other room. `murmur join` shows \
                      the rooms of your machines, and `murmur room new` creates one.";

/// A room, with every machine it can be joined through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    /// Empty when joining by address, where nothing is known yet.
    pub machines: Vec<Label>,
    pub addresses: Vec<SocketAddr>,
    pub id: Option<[u8; 16]>,
}

pub async fn join(env: &mut Env, args: args::Join) -> Outcome {
    if args.on.is_some() {
        return there::bring(env, args).await;
    }
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let is_another = status.room.is_some();
    if let Some(name) = status.room {
        env.note(&format!(
            "This machine is in room {name}. It can be in several, and each agent works in \
             one of them."
        ));
        if !args.another && !env.agree("Join another one?", false, "--another")? {
            return Err(CliError::Declined);
        }
    }
    let (room, through) = (args.room.as_deref(), args.through.as_deref());
    if let Some(is_in) = own(env, &mut daemon, (room, through), &args.entry).await? {
        let status = daemon.status().await?;
        return match (is_in, &status.room) {
            (true, Some(_)) => welcome::show(env, status),
            _ => finish(env, &Reply::Done, NOT_IN),
        };
    }
    let choice = find(env, &mut daemon, room, through).await?;
    enter(env, &mut daemon, &choice, &args.entry, is_another).await?;
    let status = daemon.status().await?;
    welcome::show(env, status)
}

/// Gets into rooms of the Human's own machines, after one login. `None` if there are no
/// such machines, or they are too old for it. Else whether this one is in a room then, or
/// will be.
pub async fn own(
    env: &mut Env,
    daemon: &mut Daemon,
    (room, through): (Option<&str>, Option<&str>),
    entry: &args::Entry,
) -> Result<Option<bool>, CliError> {
    let has_password = daemon.login_info().await?.has_password;
    let mut password = None;
    if has_password {
        let is_there = |one: &RoomThere| {
            one.state != RoomState::Here && room.is_none_or(|name| one.name.as_str() == name)
        };
        if !login::list(daemon).await?.iter().any(is_there) {
            return Ok(None);
        }
    } else {
        let Some(way) = login::find(env, daemon, through).await? else {
            return Ok(None);
        };
        let done = login::become_own(env, daemon, &way, (entry.machine.as_deref(), None)).await;
        password = match done {
            Ok(password) => Some(password),
            // An address says nothing about how old the murmur there is.
            Err(error) if changes::code(&error) == "login.nobody_there" => return Ok(None),
            Err(error) => return Err(error),
        };
    }
    let password = match password {
        Some(password) => password,
        None => super::password::typed(env, PASSWORD)?,
    };
    Ok(Some(login::rooms(env, daemon, &password, room).await? > 0))
}

/// Reads an address, which may leave out the usual port.
pub fn address(text: &str, port: u16) -> Option<SocketAddr> {
    let without_port = || Some(SocketAddr::new(text.parse().ok()?, port));
    text.parse().ok().or_else(without_port)
}

pub const SEARCHING: &str = "Looking for rooms on your other machines...";

/// Finds the one room that was asked for.
pub async fn find(
    env: &mut Env,
    daemon: &mut Daemon,
    name: Option<&str>,
    through: Option<&str>,
) -> Result<Choice, CliError> {
    if let Some(address) = through.and_then(|text| address(text, env.port)) {
        return Ok(Choice {
            name: name.unwrap_or_default().to_owned(),
            machines: Vec::new(),
            addresses: vec![address],
            id: None,
        });
    }
    let name = name.map(str::parse::<Label>).transpose()?;
    let through = through.map(str::parse::<Label>).transpose()?;
    env.busy(SEARCHING);
    let own = daemon.status().await?.rooms;
    // This machine is in some already, which other machines offer as well.
    let is_new = |choice: &Choice| {
        let id = choice.id.unwrap_or_default();
        let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
        own.iter().all(|room| room.id != id)
    };
    let choices: Vec<_> = group(search(env, daemon).await?.rooms, through.as_ref())
        .into_iter()
        .filter(is_new)
        .filter(|choice| {
            name.as_ref()
                .is_none_or(|name| name.as_str() == choice.name)
        })
        .collect();
    match (choices.as_slice(), name) {
        ([choice], _) => Ok(choice.clone()),
        ([], Some(name)) => Err(CliError::UnknownRoom {
            name: name.into(),
            why: seen(env).await,
        }),
        ([], None) => Err(CliError::NoRooms(seen(env).await)),
        (many, _) if env.can_ask() => {
            let offers: Vec<_> = many.iter().map(|it| Offer::new(describe(it), "")).collect();
            let index = env.choose("Which one?", &offers, "a room name")?;
            Ok(many[index].clone())
        }
        (many, _) => {
            let names: Vec<_> = many.iter().map(describe).collect();
            Err(CliError::AmbiguousRoom(names.join(", ")))
        }
    }
}

/// Which of the Human's computers could have answered, but had no room.
pub async fn seen(env: &Env) -> String {
    let Ok(tailnet) = env.tailnet.status().await else {
        return "Tailscale does not say which machines there are".into();
    };
    let names: Vec<_> = tailnet.candidates().map(|node| &node.hostname).collect();
    match names.as_slice() {
        [] => "no other machine of yours is online on this tailnet. Tailscale must be connected there too, with the same user"
            .into(),
        [first, rest @ ..] => {
            let mut names = clean(first);
            for name in rest.iter().take(4) {
                names += &format!(", {}", clean(name));
            }
            let more = match rest.len().saturating_sub(4) {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            format!(
                "murmur asked {names}{more}, but none offered it. It must be running there, in \
                 a room, and reachable"
            )
        }
    }
}

/// What the other computers said.
pub struct Search {
    pub rooms: Vec<FoundRoom>,
    /// Those that did not answer.
    pub silent: Vec<SocketAddr>,
}

pub async fn search(env: &mut Env, daemon: &mut Daemon) -> Result<Search, CliError> {
    match or_interrupted(daemon.request(env, &Request::FindRooms)).await? {
        Reply::Rooms { rooms, silent } => Ok(Search { rooms, silent }),
        _ => Err(CliError::UnexpectedReply),
    }
}

/// Merges what several machines said about the same room. Rooms are the
/// same only if their IDs are, because anyone can reuse a name.
pub fn group(found: Vec<FoundRoom>, through: Option<&Label>) -> Vec<Choice> {
    let mut groups: Vec<([u8; 16], Choice)> = Vec::new();
    for item in found {
        if through.is_some_and(|name| *name != item.machine) {
            continue;
        }
        match groups.iter_mut().find(|(id, _)| *id == item.id) {
            Some((_, choice)) => {
                choice.machines.push(item.machine);
                choice.addresses.push(item.address);
            }
            None => groups.push((
                item.id,
                Choice {
                    name: item.name.into(),
                    machines: vec![item.machine],
                    addresses: vec![item.address],
                    id: Some(item.id),
                },
            )),
        }
    }
    groups.into_iter().map(|(_, choice)| choice).collect()
}

pub fn describe(choice: &Choice) -> String {
    let machines: Vec<_> = choice.machines.iter().map(Label::as_str).collect();
    format!("{} (on {})", choice.name, machines.join(", "))
}

/// Asks for a name until it is valid. An empty answer takes the default.
pub fn ask_name(
    env: &mut Env,
    kind: Named,
    question: &str,
    default: Option<Label>,
    what: &'static str,
    flag: &'static str,
) -> Result<Label, CliError> {
    let start = default.as_ref().map_or("", Label::as_str);
    let check = |text: &str| match check_name(kind, text) {
        Ok(_) => Ok(()),
        Err(error) => Err(Failure::from(&error)),
    };
    let name = env.ask_checked((question, start), &check, what, flag)?;
    Ok(check_name(kind, &name)?)
}

/// The name to suggest, and where it comes from. Computers often share a
/// hostname, but have different names on the tailnet.
async fn suggestion(env: &Env, taken: &[Label]) -> Option<(Label, &'static str)> {
    let tailnet = env.tailnet.status().await.ok();
    let (name, source) = tailnet
        .and_then(|status| machine_name(&status.this.hostname))
        .filter(|name| name.as_str() != "localhost")
        .map(|name| (name, "the name of this machine on your tailnet"))
        .or_else(|| Some((machine_name(&env.hostname)?, "the hostname of this machine")))?;
    let rule = NameCheck::new(Named::Machine).taken(taken);
    if rule.check(name.as_str()).is_ok() {
        return Some((name, source));
    }
    let free = rule.propose(name.as_str())?;
    Some((free, "a name that is still free in this room"))
}

/// `taken` holds the names known to be in the room already.
pub async fn choose_machine(
    env: &mut Env,
    given: Option<&str>,
    taken: &[Label],
) -> Result<Label, CliError> {
    let rule = NameCheck::new(Named::Machine).taken(taken);
    if let Some(name) = given {
        // Whether it is taken says the room, which knows it better.
        return Ok(check_name(Named::Machine, name)?);
    }
    let suggested = suggestion(env, taken).await;
    // Setup does not ask for what it can find out.
    if let (true, Some((name, source))) = (env.has_plan(), &suggested) {
        env.note(&format!(
            "This machine gets the name {name}, {source}. `murmur machines rename` changes it."
        ));
        return Ok(name.clone());
    }
    if env.can_ask() {
        let example = suggested
            .as_ref()
            .map_or("laptop", |(name, _)| name.as_str());
        env.concept(
            "Machine",
            &format!(
                "this machine, under a name that no other machine of yours has. A Claude agent \
                 called \"docs\" on it would then be docs@{example}."
            ),
        );
        if let Some((_, source)) = &suggested {
            env.note(&match env.draws() {
                true => format!("The name below is {source}. You can change it, now or later."),
                false => format!(
                    "You can change the name later. Press Enter to use the name in brackets, \
                     {source}."
                ),
            });
        }
    }
    let default = suggested.map(|(name, _)| name);
    if let (Some(name), false) = (&default, env.can_ask()) {
        return Ok(name.clone());
    }
    let start = default.as_ref().map_or("", Label::as_str);
    let check = |text: &str| match rule.check(text) {
        Ok(_) => Ok(()),
        Err(error) => Err(Failure::from(&error)),
    };
    let (what, flag) = ("a name for this machine", "--machine <name>");
    let name = env.ask_checked(("Machine name", start), &check, what, flag)?;
    Ok(rule.check(&name)?)
}

/// Asks for the name and password, and joins. A person can correct both.
pub async fn enter(
    env: &mut Env,
    daemon: &mut Daemon,
    choice: &Choice,
    entry: &args::Entry,
    another: bool,
) -> Result<(), CliError> {
    let mut taken = choice.machines.clone();
    let mut machine = choose_machine(env, entry.machine.as_deref(), &taken).await?;
    let mut password = env.password(entry.password_stdin)?;
    for left in (0..TRIES).rev() {
        env.busy("Joining...");
        let failure = match join_any(env, daemon, choice, (&machine, &password), another).await {
            Err(CliError::Client(ClientError::Refused(failure))) if left > 0 => failure,
            result => return result,
        };
        match failure.code.as_str() {
            "pair.rejected" if !entry.password_stdin => {
                env.warn(&failure);
                password = env.password(false)?;
            }
            "machine.name_taken" if env.can_ask() => {
                env.warn(&failure);
                taken.push(machine);
                machine = choose_machine(env, None, &taken).await?;
            }
            _ => return Err(CliError::Client(ClientError::Refused(failure))),
        }
    }
    Err(CliError::Declined)
}

async fn join_any(
    env: &mut Env,
    daemon: &mut Daemon,
    choice: &Choice,
    (machine, password): (&Label, &Secret),
    another: bool,
) -> Result<(), CliError> {
    let mut result = Err(CliError::NoRooms("no address is known for it".into()));
    for &through in &choice.addresses {
        let request = Request::Join {
            through,
            machine: machine.clone(),
            password: password.clone(),
            room: choice.id,
            another,
        };
        result = or_interrupted(daemon.perform(env, &request)).await;
        let unreachable = matches!(&result, Err(CliError::Client(ClientError::Refused(failure)))
            if matches!(failure.code.as_str(), "net.unreachable" | "net.lost"));
        if !unreachable {
            break;
        }
    }
    result?;
    daemon.chosen(env, password).await
}

pub async fn leave(env: &mut Env, yes: bool) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    if let Some(machine) = env.on.clone() {
        env.sure = yes;
        let reply = daemon.perform(env, &Request::Leave).await?;
        return finish(env, &reply, &format!("{machine} leaves the room now."));
    }
    let status = daemon.status().await?;
    let Some(room) = &status.room else {
        return finish(env, &Reply::Done, NO_ROOM);
    };
    if !yes {
        env.note(&format!(
            "This deletes the history, files and keys of room {room} from this machine."
        ));
        if status.rooms.len() > 1 {
            env.note("Your other rooms stay as they are.");
        }
        if !status.machines.iter().any(|machine| !machine.is_this) {
            env.note("No other machine is in it, so the room itself is lost too.");
        }
    }
    env.confirm(&format!("Leave room {room}?"), yes)?;
    let reply = daemon.perform(env, &Request::Leave).await?;
    finish(env, &reply, &format!("Left room {room}."))
}
