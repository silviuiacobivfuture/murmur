//! `murmur tell` and `murmur router`: a message without an address. The router gets it if
//! one runs. Otherwise the daemon says at once who it is for, and it is sent like any other
//! of the Human's.

use murmur_core::{Address, Recipient};
use murmur_proto::{
    Reply, Request, RouteAsk, RoutePlace, RouteTarget, Routed, RouterInfo, RouterState, Sender,
};

use super::{
    Outcome, finish,
    messages::{Names, block},
    send,
};
use crate::{
    CliError, Env,
    args::{RouterCommand, Tell},
    daemon::Daemon,
    error::exit,
    ids::short,
    prompt::Offer,
    text::clean,
};

/// What to do where nobody can be asked.
const BY_HAND: &str = "murmur send AGENT@MACHINE";

pub async fn tell(env: &mut Env, args: Tell) -> Outcome {
    // It would go out in the Human's name.
    if env.inside_claude {
        return Err(CliError::UnnamedAgent);
    }
    if env.room.is_some() {
        return Err(CliError::Usage {
            message: "`murmur tell` looks in all of your rooms, so it takes no --room".into(),
            fix: "leave it out, or choose the agent with `murmur send`".into(),
        });
    }
    let files = send::files(env, &args.files)?;
    let text = match args.text {
        Some(text) if text != "-" => text,
        None if !files.is_empty() => String::new(),
        _ => env.read_text()?,
    };
    if text.trim().is_empty() && files.is_empty() {
        return Err(CliError::NothingToSend);
    }
    let mut daemon = Daemon::connect(env).await?;
    // Both ask to see the address first, or each message alone, which only the quick way does.
    if !args.dry_run && !args.ask_each && takes_it(env, &mut daemon).await? {
        let say = RouteAsk::Say {
            text,
            files,
            reply_to: None,
        };
        return said(env, &mut daemon, say).await;
    }
    let names = files.iter().filter_map(|file| file.file_name());
    let find = RouteAsk::Find {
        text: text.clone(),
        files: names.map(|name| name.to_string_lossy().into()).collect(),
    };
    if !env.json {
        env.busy("Looking for who gets it");
    }
    let Reply::Routed(routed) = daemon.request(env, &Request::Route(find)).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if args.dry_run {
        return show(env, routed);
    }
    if env.json && !routed.sure {
        // Nobody can be asked, so nothing is sent.
        env.print_json(&Reply::Routed(routed))?;
        return Ok(exit::FAILED);
    }
    let place = choose(env, routed)?;
    if !env.json {
        env.note(&format!("To {}", name(&place)));
    }
    // A connection is about one room, and has the PIN of that one.
    env.room = Some(place.room);
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Send {
        from: Sender::User,
        to: Recipient::Agent(place.to),
        text,
        files,
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: !args.ask_each,
    };
    send::deliver(env, &mut daemon, &request).await
}

fn choose(env: &mut Env, routed: Routed) -> Result<RoutePlace, CliError> {
    let mut places = routed.places;
    if places.is_empty() {
        return Err(CliError::UnexpectedReply);
    }
    if routed.sure {
        return Ok(places.swap_remove(0));
    }
    if let Some(failure) = &routed.failure {
        env.warn(failure);
    }
    let offer = |place: &RoutePlace| Offer::new(name(place), about(place));
    let offers: Vec<_> = places.iter().map(offer).collect();
    let index = env.choose("Who gets it?", &offers, BY_HAND)?;
    Ok(places.swap_remove(index))
}

fn show(env: &mut Env, routed: Routed) -> Outcome {
    if env.json {
        env.print_json(&Reply::Routed(routed))?;
        return Ok(exit::OK);
    }
    if let Some(failure) = &routed.failure {
        env.warn(failure);
    }
    let mut lines = vec![match (routed.sure, routed.failure.is_some()) {
        (true, _) => "It would go to:".to_owned(),
        (false, false) => "murmur would ask you which one:".to_owned(),
        (false, true) => "You could choose one of these:".to_owned(),
    }];
    let shown = if routed.sure { 1 } else { routed.places.len() };
    for place in routed.places.iter().take(shown) {
        let about = about(place);
        let about = if about.is_empty() {
            about
        } else {
            format!("  {about}")
        };
        lines.push(format!("  {}{about}", name(place)));
    }
    lines.push("Nothing was sent.".into());
    env.print(&lines.join("\n"))?;
    Ok(exit::OK)
}

fn name(place: &RoutePlace) -> String {
    format!("{} in {}", place.to, place.room_name)
}

fn about(place: &RoutePlace) -> String {
    let lead = place.leads.then(|| "lead".to_owned());
    let parts = lead.into_iter().chain(place.project.clone());
    parts.collect::<Vec<_>>().join(", ")
}

/// Whether the router gets a message now.
async fn takes_it(env: &mut Env, daemon: &mut Daemon) -> Result<bool, CliError> {
    let (always_ask, router) = state(env, daemon).await?;
    Ok(router.is_here() && !always_ask)
}

async fn state(env: &mut Env, daemon: &mut Daemon) -> Result<(bool, RouterInfo), CliError> {
    match daemon.request(env, &Request::Route(RouteAsk::Show)).await? {
        Reply::Router { always_ask, router } => Ok((always_ask, router)),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn said(env: &mut Env, daemon: &mut Daemon, say: RouteAsk) -> Outcome {
    let reply = daemon.request(env, &Request::Route(say)).await?;
    let Reply::Sent { messages } = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let id = messages.first().map(|sent| short(sent.id));
    let text = format!(
        "The router has your message {} and finds who gets it.\n{}",
        id.unwrap_or_default(),
        env.look()
            .hint("`murmur router chat` shows who got it, and why.")
    );
    env.print(&text)?;
    Ok(exit::OK)
}

pub async fn run(env: &mut Env, command: Option<RouterCommand>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command {
        None => about_it(env, &mut daemon).await,
        Some(RouterCommand::Always) => ask_first(env, &mut daemon, true).await,
        Some(RouterCommand::Unsure) => ask_first(env, &mut daemon, false).await,
        Some(RouterCommand::On) => turn(env, &mut daemon, true).await,
        Some(RouterCommand::Off) => turn(env, &mut daemon, false).await,
        Some(RouterCommand::Chat { limit, full }) => chat(env, &mut daemon, limit, full).await,
        Some(RouterCommand::Agents) => agents(env, &mut daemon).await,
        Some(RouterCommand::Move {
            message,
            agent,
            room,
        }) => elsewhere(env, &mut daemon, &message, &agent, room.as_deref()).await,
    }
}

async fn ask_first(env: &mut Env, daemon: &mut Daemon, always_ask: bool) -> Outcome {
    let set = Request::Route(RouteAsk::Set { always_ask });
    let reply = daemon.perform(env, &set).await?;
    finish(env, &reply, meaning(always_ask))
}

async fn about_it(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let (always_ask, router) = state(env, daemon).await?;
    if env.json {
        env.print_json(&Reply::Router { always_ask, router })?;
        return Ok(exit::OK);
    }
    let text = format!(
        "{}\n\n{}\n{}",
        words(&router),
        meaning(always_ask),
        env.look().hint(
            "`murmur tell \"...\"` writes without an address. `murmur router always` shows you the \
             address before every message, and `murmur router unsure` only if murmur is not sure."
        )
    );
    env.print(&text)?;
    Ok(exit::OK)
}

/// The same words as in the window and on the page.
fn words(router: &RouterInfo) -> String {
    let head = match router.state {
        RouterState::Off => {
            return "The router is off. A small Claude then finds who gets each message. \
                    `murmur router on` turns on an agent that runs, remembers, and can ask you back."
                .into();
        }
        RouterState::Ready => "The router is on, and waits.",
        RouterState::Starting => "The router starts.",
        RouterState::Here if router.is_busy => "The router works.",
        RouterState::Here => "The router is ready.",
        RouterState::Away => "The router is on, but cannot run.",
    };
    format!("{head} {}", clean(&router.words)).trim_end().into()
}

async fn turn(env: &mut Env, daemon: &mut Daemon, on: bool) -> Outcome {
    let reply = daemon
        .perform(env, &Request::Route(RouteAsk::Turn { on }))
        .await?;
    let text = match &reply {
        Reply::Router { router, .. } => words(router),
        _ => String::new(),
    };
    finish(env, &reply, &text)
}

async fn chat(env: &mut Env, daemon: &mut Daemon, limit: u16, full: bool) -> Outcome {
    let ask = RouteAsk::Chat {
        before: None,
        limit,
    };
    let Reply::Items { items } = daemon.request(env, &Request::Route(ask)).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&Reply::Items { items })?;
        return Ok(exit::OK);
    }
    if items.is_empty() {
        let (_, router) = state(env, daemon).await?;
        env.print(&format!(
            "Nobody wrote to the router yet. {}",
            words(&router)
        ))?;
        return Ok(exit::OK);
    }
    let names = Names::new(&daemon.status().await?, &items);
    let look = env.look();
    // Newest last, as in a conversation.
    let blocks = items.iter().rev();
    let blocks: Vec<_> = blocks
        .map(|item| block(&look, &names, item, full))
        .collect();
    let hint = look.hint("`murmur router move ID AGENT` sends a message to another agent.");
    env.print(&format!("{}\n{hint}", blocks.join("\n")))?;
    Ok(exit::OK)
}

async fn targets(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<RouteTarget>, CliError> {
    let ask = RouteAsk::Places {
        claude_session: None,
    };
    match daemon.request(env, &Request::Route(ask)).await? {
        Reply::RouteTargets { targets } => Ok(targets),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn agents(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let targets = targets(env, daemon).await?;
    if env.json {
        env.print_json(&Reply::RouteTargets { targets })?;
        return Ok(exit::OK);
    }
    if targets.is_empty() {
        env.print("No agent of yours can get a message now. Type `/murmur` in a Claude.")?;
        return Ok(exit::OK);
    }
    let line = |one: &RouteTarget| {
        let lead = one.leads.then(|| "lead".to_owned());
        let closed = (!one.is_open).then(|| "closed".to_owned());
        let said = [&one.title, &one.activity];
        let said = said.into_iter().filter(|said| !said.is_empty());
        let parts = lead
            .into_iter()
            .chain(one.project.as_deref().map(clean))
            .chain(closed)
            .chain(said.map(|said| clean(said)));
        let parts: Vec<_> = parts.collect();
        format!("{} in {}  {}", one.to, one.room_name, parts.join(", "))
    };
    let lines: Vec<_> = targets.iter().map(line).collect();
    env.print(&lines.join("\n"))?;
    Ok(exit::OK)
}

async fn elsewhere(
    env: &mut Env,
    daemon: &mut Daemon,
    message: &str,
    agent: &str,
    room: Option<&str>,
) -> Outcome {
    // It would go out in the Human's name.
    if env.inside_claude {
        return Err(CliError::UnnamedAgent);
    }
    let to: Address = agent.parse().map_err(|_| CliError::Usage {
        message: format!("{agent:?} is no address of an agent"),
        fix: "write it as in `murmur router agents`, such as api@desk".into(),
    })?;
    let ask = RouteAsk::Chat {
        before: None,
        limit: CHAT,
    };
    let Reply::Items { items } = daemon.request(env, &Request::Route(ask)).await? else {
        return Err(CliError::UnexpectedReply);
    };
    let message = crate::ids::pick(message, &items, "murmur router chat")?.id;
    let targets = targets(env, daemon).await?;
    let is_it = |one: &&RouteTarget| {
        let is_room = |room| one.room_name.as_str() == room || one.room == room;
        one.to == to && room.is_none_or(is_room)
    };
    let found: Vec<_> = targets.iter().filter(is_it).collect();
    let [target] = found.as_slice() else {
        let message = match found.is_empty() {
            true => format!("{to} is in no room of yours, or takes no messages"),
            false => format!("{to} is in several rooms"),
        };
        return Err(CliError::Usage {
            message,
            fix: "look at `murmur router agents`, and write the room after the agent".into(),
        });
    };
    let ask = RouteAsk::Elsewhere {
        message,
        room: target.room.clone(),
        to,
    };
    let reply = daemon.perform(env, &Request::Route(ask)).await?;
    let text = match &reply {
        Reply::Handed(done) => {
            let now = format!(
                "{} in {} has it now.",
                done.handed.to, done.handed.room_name
            );
            match &done.kept_by {
                Some(kept) => format!("{now} {kept} keeps it too. Write to it if it must stop."),
                None if done.taken_back => format!("{now} murmur took it back from the other one."),
                None => now,
            }
        }
        _ => String::new(),
    };
    finish(env, &reply, &text)
}

/// How far back a message can be named.
const CHAT: u16 = 200;

fn meaning(always_ask: bool) -> &'static str {
    match always_ask {
        true => "murmur shows you who gets a message before it is sent.",
        false => "murmur sends a message at once if it is sure who gets it, and asks if not.",
    }
}
