//! `murmur join`, `leave` and `session`, and the steps they share with setup.

use std::net::SocketAddr;

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{FoundSession, Reply, Request, Secret};

use super::{NO_SESSION, Outcome, finish, welcome};
use crate::{CliError, Env, args, daemon::Daemon, env::machine_name, text::clean};

const TRIES: usize = 3;

/// A session, with every machine it can be joined through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    /// Empty when joining by address, where nothing is known yet.
    pub machines: Vec<Label>,
    pub addresses: Vec<SocketAddr>,
    pub id: Option<[u8; 16]>,
}

pub async fn join(env: &mut Env, args: args::Join) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let is_another = status.session.is_some();
    if let Some(name) = status.session {
        env.note(&format!(
            "This machine is in session {name}. It can be in several, and each agent works in \
             one of them."
        ));
        if !args.another && !env.agree("Join another one?", false, "--another")? {
            return Err(CliError::Declined);
        }
    }
    let choice = find(
        env,
        &mut daemon,
        args.session.as_deref(),
        args.through.as_deref(),
    )
    .await?;
    enter(env, &mut daemon, &choice, &args.entry, is_another).await?;
    let status = daemon.status().await?;
    welcome::show(env, status)
}

/// Reads an address, which may leave out the usual port.
fn address(text: &str, port: u16) -> Option<SocketAddr> {
    let without_port = || Some(SocketAddr::new(text.parse().ok()?, port));
    text.parse().ok().or_else(without_port)
}

/// Finds the one session that was asked for.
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
    env.note("Looking for sessions on your other machines...");
    let own = daemon.status().await?.sessions;
    // This machine is in some already, which other machines offer as well.
    let is_new = |choice: &Choice| {
        let id = choice.id.unwrap_or_default();
        let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
        own.iter().all(|session| session.id != id)
    };
    let choices: Vec<_> = group(search(env, daemon).await?.sessions, through.as_ref())
        .into_iter()
        .filter(is_new)
        .filter(|choice| {
            name.as_ref()
                .is_none_or(|name| name.as_str() == choice.name)
        })
        .collect();
    match (choices.as_slice(), name) {
        ([choice], _) => Ok(choice.clone()),
        ([], Some(name)) => Err(CliError::UnknownSession {
            name: name.into(),
            why: seen(env).await,
        }),
        ([], None) => Err(CliError::NoSessions(seen(env).await)),
        (many, _) if env.can_ask() => {
            for (index, choice) in many.iter().enumerate() {
                env.note(&format!("  {}  {}", index + 1, describe(choice)));
            }
            let index = ask_number(env, "Which one?", many.len(), "a session name")?;
            Ok(many[index].clone())
        }
        (many, _) => {
            let names: Vec<_> = many.iter().map(describe).collect();
            Err(CliError::AmbiguousSession(names.join(", ")))
        }
    }
}

/// Which of the Human's computers could have answered, but had no session.
pub async fn seen(env: &Env) -> String {
    let Ok(tailnet) = env.tailnet.status().await else {
        return "Tailscale does not say which computers there are".into();
    };
    let names: Vec<_> = tailnet.candidates().map(|node| &node.hostname).collect();
    match names.as_slice() {
        [] => "no other computer of yours is online on this tailnet. Tailscale must be \
               connected there too, with the same user"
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
                 a session, and reachable"
            )
        }
    }
}

/// What the other computers said.
pub struct Search {
    pub sessions: Vec<FoundSession>,
    /// Those that did not answer.
    pub silent: Vec<SocketAddr>,
}

pub async fn search(env: &mut Env, daemon: &mut Daemon) -> Result<Search, CliError> {
    match daemon.request(env, &Request::FindSessions).await? {
        Reply::Sessions { sessions, silent } => Ok(Search { sessions, silent }),
        _ => Err(CliError::UnexpectedReply),
    }
}

/// Merges what several machines said about the same session. Sessions are the
/// same only if their IDs are, because anyone can reuse a name.
pub fn group(found: Vec<FoundSession>, through: Option<&Label>) -> Vec<Choice> {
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

/// Asks for a number from 1 and returns an index from 0.
pub fn ask_number(
    env: &mut Env,
    question: &str,
    count: usize,
    flag: &'static str,
) -> Result<usize, CliError> {
    loop {
        let answer = env.ask_line(&format!("{question} [1-{count}] "), "a choice", flag)?;
        match answer.parse::<usize>() {
            Ok(number) if (1..=count).contains(&number) => return Ok(number - 1),
            _ => env.note(&format!("Please type a number from 1 to {count}.")),
        }
    }
}

/// Asks for a name until it is valid. An empty answer takes the default.
pub fn ask_name(
    env: &mut Env,
    question: &str,
    default: Option<Label>,
    what: &'static str,
    flag: &'static str,
) -> Result<Label, CliError> {
    let shown = default
        .as_ref()
        .map_or(String::new(), |name| format!(" [{name}]"));
    loop {
        let answer = env.ask_line(&format!("{question}{shown}: "), what, flag)?;
        if answer.is_empty()
            && let Some(name) = &default
        {
            return Ok(name.clone());
        }
        match answer.parse() {
            Ok(name) => return Ok(name),
            Err(error) => env.warn(&CliError::Core(error).failure()),
        }
    }
}

/// The name to suggest, and where it comes from. Computers often share a
/// hostname, but have different names on the tailnet.
async fn suggestion(env: &Env, taken: &[Label]) -> Option<(Label, &'static str)> {
    let tailnet = env.tailnet.status().await.ok();
    let (name, source) = tailnet
        .and_then(|status| machine_name(&status.this.hostname))
        .filter(|name| name.as_str() != "localhost")
        .map(|name| (name, "this computer's name on your tailnet"))
        .or_else(|| Some((machine_name(&env.hostname)?, "this computer's hostname")))?;
    if !taken.contains(&name) {
        return Some((name, source));
    }
    let base: String = name.as_str().chars().take(60).collect();
    let free = (2..100)
        .filter_map(|number| format!("{base}-{number}").parse().ok())
        .find(|name| !taken.contains(name))?;
    Some((free, "a name that is still free in this session"))
}

/// `taken` holds the names known to be in the session already.
pub async fn choose_machine(
    env: &mut Env,
    given: Option<&str>,
    taken: &[Label],
) -> Result<Label, CliError> {
    if let Some(name) = given {
        return Ok(name.parse()?);
    }
    let suggested = suggestion(env, taken).await;
    if env.can_ask() {
        let example = suggested
            .as_ref()
            .map_or("laptop", |(name, _)| name.as_str());
        env.note(&format!(
            "\nGive this machine a name, so that you can tell your machines apart.\n\
             A Claude agent called \"docs\" on it would then be docs@{example}.\n\
             You can change the name later."
        ));
        if let Some((_, source)) = &suggested {
            env.note(&format!(
                "Press Enter to use the name in brackets, {source}."
            ));
        }
    }
    let default = suggested.map(|(name, _)| name);
    if let (Some(name), false) = (&default, env.can_ask()) {
        return Ok(name.clone());
    }
    loop {
        let name = ask_name(
            env,
            "Machine name",
            default.clone(),
            "a name for this machine",
            "--machine <name>",
        )?;
        if !taken.contains(&name) {
            return Ok(name);
        }
        env.note(&format!(
            "Another machine in this session is called {name}. Please choose a different name."
        ));
    }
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
        env.note("Joining...");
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
    let mut result = Err(CliError::NoSessions("no address is known for it".into()));
    for &through in &choice.addresses {
        let request = Request::Join {
            through,
            machine: machine.clone(),
            password: password.clone(),
            session: choice.id,
            another,
        };
        result = daemon.perform(env, &request).await.map(|_| ());
        let unreachable = matches!(&result, Err(CliError::Client(ClientError::Refused(failure)))
            if matches!(failure.code.as_str(), "net.unreachable" | "net.lost"));
        if !unreachable {
            break;
        }
    }
    result
}

pub async fn leave(env: &mut Env, yes: bool) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let Some(session) = &status.session else {
        return finish(env, &Reply::Done, NO_SESSION);
    };
    if !yes {
        env.note(&format!(
            "This deletes the history, files and keys of session {session} from this machine."
        ));
        if status.sessions.len() > 1 {
            env.note("Your other sessions stay as they are.");
        }
        if !status.machines.iter().any(|machine| !machine.is_this) {
            env.note("No other machine is in it, so the session itself is lost too.");
        }
    }
    env.confirm(&format!("Leave session {session}?"), yes)?;
    let reply = daemon.perform(env, &Request::Leave).await?;
    finish(env, &reply, &format!("Left session {session}."))
}
