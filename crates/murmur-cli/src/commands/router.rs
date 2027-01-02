//! `murmur tell` and `murmur router`: a message without an address. The router gets it if
//! one runs. Otherwise the daemon says at once who it is for, and it is sent like any other
//! of the Human's.

mod tell;

use murmur_core::Address;
use murmur_proto::{
    ROUTER_NOTE, Reply, Request, RouteAsk, RouteTarget, RouterInfo, RouterState, Tune,
};

pub use tell::tell;

use super::{
    Outcome, finish,
    messages::{Names, block},
};
use crate::{
    CliError, Env,
    args::{Router, RouterCommand},
    daemon::Daemon,
    error::exit,
    text::clean,
};

async fn state(env: &mut Env, daemon: &mut Daemon) -> Result<(bool, Tune, RouterInfo), CliError> {
    match daemon.request(env, &Request::Route(RouteAsk::Show)).await? {
        Reply::Router {
            always_ask,
            tune,
            router,
        } => Ok((always_ask, tune, router)),
        _ => Err(CliError::UnexpectedReply),
    }
}

pub async fn run(env: &mut Env, args: Router) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let model = args.model.as_ref();
    if args.wanted.over(model, &Tune::default()).is_some() {
        let (_, now, _) = state(env, &mut daemon).await?;
        let tune = args.wanted.over(model, &now).unwrap_or(now);
        let done = format!("The router uses {}. {ROUTER_NOTE}", used(&tune));
        let set = Request::Route(RouteAsk::Tune { tune });
        let reply = daemon.perform(env, &set).await?;
        if args.command.is_none() {
            return finish(env, &reply, &done);
        }
    }
    match args.command {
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
    let (always_ask, tune, router) = state(env, daemon).await?;
    if env.json {
        env.print_json(&Reply::Router {
            always_ask,
            tune,
            router,
        })?;
        return Ok(exit::OK);
    }
    let text = format!(
        "{}\n\nIt uses {}.\n{}\n{}",
        words(&router),
        used(&tune),
        meaning(always_ask),
        env.look().hint(
            "`murmur tell \"...\"` writes without an address. `murmur router always` shows you the \
             address before every message, and `murmur router unsure` only if murmur is not sure. \
             `murmur router --model haiku` changes the model."
        )
    );
    env.print(&text)?;
    Ok(exit::OK)
}

fn used(tune: &Tune) -> String {
    let usual = Tune {
        model: Some("sonnet".into()),
        effort: None,
    };
    clean(&tune.or(&usual).words())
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
        let (_, _, router) = state(env, daemon).await?;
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
