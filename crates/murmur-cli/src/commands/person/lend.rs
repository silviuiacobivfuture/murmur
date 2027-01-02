//! Asking another person for an agent, lending one, and working with one that was lent.

use murmur_core::{Address, Label, Named, check_name};
use murmur_proto::{
    Danger, Event, GuestAct, GuestAnswer, GuestAsk, GuestView, Item, PeopleAsk, PeopleReply, Reply,
    Request, Sender, ShareAsk, ShareLevel, ShareRefusal, ShareReply, Status, WishInfo, WishState,
};

use crate::{
    CliError, Env,
    commands::{Outcome, finish, rooms::limits},
    daemon::Daemon,
    error::exit,
    ids::{matches, short},
    look::{Look, State, Tone, duration},
    text::{clean, clean_lines, indent},
};

const LIST: &str = "murmur person requests";
const NOTHING: &str = "You and the others in this room asked each other for no agent. To ask, run \
                       `murmur person ask-agent <name> --why <text>`.";

pub async fn ask(env: &mut Env, person: &str, why: String, millis: Option<u64>) -> Outcome {
    let of = check_name(Named::Human, person)?;
    let request = Request::People(PeopleAsk::AskAgent {
        of: of.clone(),
        why,
        millis,
    });
    let mut daemon = Daemon::connect(env).await?;
    let reply = daemon.perform(env, &request).await?;
    let done =
        format!("You asked {of} for an agent. They can answer for 7 days. `{LIST}` shows it.");
    finish(env, &reply, &done)
}

async fn all(env: &mut Env, daemon: &mut Daemon) -> Result<(Reply, Vec<WishInfo>), CliError> {
    let request = Request::People(PeopleAsk::Wishes);
    let reply = daemon.request(env, &request).await?;
    match &reply {
        Reply::People(PeopleReply::Wishes(all)) => {
            let all = all.clone();
            Ok((reply, all))
        }
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn find(env: &mut Env, daemon: &mut Daemon, typed: &str) -> Result<WishInfo, CliError> {
    let (_, all) = all(env, daemon).await?;
    let mut found = all.into_iter().filter(|wish| matches(typed, wish.id));
    match (found.next(), found.next()) {
        (Some(wish), None) => Ok(wish),
        (Some(_), Some(_)) => Err(CliError::AmbiguousItem(typed.into())),
        (None, _) => Err(CliError::UnknownItem {
            id: typed.into(),
            list: LIST,
        }),
    }
}

pub async fn list(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let (reply, all) = all(env, &mut daemon).await?;
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    if all.is_empty() {
        env.print(&look.commands(Tone::Plain, NOTHING))?;
        return Ok(exit::OK);
    }
    let blocks: Vec<_> = all.iter().map(|wish| card(&look, wish)).collect();
    env.print(blocks.join("\n").trim_end())?;
    Ok(exit::OK)
}

fn who(wish: &WishInfo) -> &str {
    wish.person.as_ref().map_or("somebody", Label::as_str)
}

fn state(state: WishState) -> State {
    match state {
        WishState::Waits => ("○", "waits for an answer", Tone::Warn),
        WishState::Expired => ("·", "nobody answered in 7 days", Tone::Quiet),
        WishState::Refused => ("✗", "refused", Tone::Bad),
        WishState::Lent => ("✓", "lent", Tone::Good),
        WishState::Over => ("·", "the time is over", Tone::Quiet),
        WishState::Ended => ("·", "ended", Tone::Quiet),
    }
}

/// A wish, for `murmur requests` too.
pub fn card(look: &Look, wish: &WishInfo) -> String {
    let (id, who) = (short(wish.id), who(wish));
    let title = match wish.is_yours {
        true => format!("You asked {who} for an agent"),
        false => format!("{who} asks you for an agent"),
    };
    let (symbol, word, tone) = state(wish.state);
    let mut text = format!(
        "{}  {}  {}  {}\n",
        look.paint(Tone::Strong, &title),
        look.paint(Tone::Quiet, &look.time(wish.at)),
        look.paint(Tone::Quiet, &id),
        look.paint(tone, &format!("{symbol} {word}")),
    );
    let mut line = |line: String| {
        text += indent(&line, 2, look.width).trim_end();
        text.push('\n');
    };
    line(format!("For: {}", clean_lines(&wish.why)));
    if wish.state == WishState::Waits {
        line(match wish.millis {
            Some(millis) => format!("Wanted for {}", duration(millis / 1000)),
            None => "Wanted until one of you ends it".into(),
        });
    }
    if let (Some(agent), Some(level)) = (&wish.agent, wish.level) {
        let end = match wish.until {
            Some(until) => format!("until {}", look.time(until)),
            None => "until one of you ends it".into(),
        };
        line(format!(
            "Agent {agent}, {} access, {end}",
            level_word(level)
        ));
    }
    if !wish.answer.is_empty() {
        line(format!("Answer: {}", clean_lines(&wish.answer)));
    }
    let next = match (wish.state, wish.is_yours) {
        (WishState::Waits, true) => format!("`murmur person end {id}` takes it back."),
        (WishState::Waits, false) => format!(
            "`murmur person lend {id} <agent>` says yes, `murmur person refuse {id}` says no."
        ),
        (WishState::Lent, true) => format!(
            "`murmur person agent {id}` shows what it does. `murmur person end {id}` ends it."
        ),
        (WishState::Lent, false) => format!("`murmur person end {id}` ends it at once."),
        (WishState::Ended, _) if wish.ended_by_you => "You ended it.".into(),
        (WishState::Ended, _) => format!("{who} ended it."),
        (WishState::Expired | WishState::Refused | WishState::Over, _) => String::new(),
    };
    if !next.is_empty() {
        line(look.commands(Tone::Quiet, &next));
    }
    text
}

fn level_word(level: ShareLevel) -> &'static str {
    match level {
        ShareLevel::View => "view",
        ShareLevel::Answer => "answer",
        ShareLevel::Full => "full",
    }
}

/// An agent on a machine of this Human. Without a machine it must be the only one.
fn own_agent(status: &Status, typed: &str) -> Result<Address, CliError> {
    if typed.contains('@') {
        return Ok(typed.parse()?);
    }
    let name = check_name(Named::Agent, typed)?;
    let machines = status.machines.iter().filter(|one| !one.is_foreign);
    let mut found = machines.filter(|one| one.agents.iter().any(|agent| agent.name == name));
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(Address {
            agent: name,
            machine: one.name.clone(),
        }),
        (None, _) => Err(CliError::Usage {
            message: format!("you have no agent called {name} in this room"),
            fix: "run `murmur status` to see your agents, or start one first".into(),
        }),
        _ => Err(CliError::Usage {
            message: format!("several machines of yours have an agent called {name}"),
            fix: format!("name the machine too: {name}@<machine>"),
        }),
    }
}

/// Level, time and trust, as they were typed.
pub type Typed = (ShareLevel, Option<Option<u64>>, Vec<Danger>);

pub async fn lend(
    env: &mut Env,
    id: &str,
    agent: &str,
    (level, time, mut trusted): Typed,
    yes: bool,
) -> Outcome {
    trusted.sort_unstable();
    trusted.dedup();
    if level != ShareLevel::Full && !trusted.is_empty() {
        return Err(CliError::Usage {
            message: "`--trust` is only for full access".into(),
            fix: "add `--level full`, or leave out `--trust`".into(),
        });
    }
    let mut daemon = Daemon::connect(env).await?;
    let wish = find(env, &mut daemon, id).await?;
    let who = who(&wish).to_owned();
    if wish.is_yours {
        return Err(CliError::Usage {
            message: "this is your own request".into(),
            fix: format!("wait for {who}, or run `murmur person end {id}`"),
        });
    }
    let agent = own_agent(&daemon.status().await?, agent)?;
    let millis = time.unwrap_or(wish.millis);
    if !yes {
        let first = format!(
            "{}\n{who} can read the messages, questions and answers of {agent} from now on. They \
             see none of your other agents.",
            card(&env.look(), &wish)
        );
        env.note(&limits(first, level, millis, &trusted));
    }
    env.confirm(&format!("Lend {agent} to {who}?"), yes)?;
    // The daemon asks for the password each time, whatever was typed here before.
    let request = Request::People(PeopleAsk::Lend {
        wish: wish.id,
        agent: agent.clone(),
        level,
        millis,
        trusted,
    });
    let reply = daemon.perform(env, &request).await?;
    let done = format!(
        "{who} can use {agent} now. End it at any time with `murmur person end {}`.",
        short(wish.id)
    );
    finish(env, &reply, &done)
}

pub async fn refuse(env: &mut Env, id: &str, why: String) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let wish = find(env, &mut daemon, id).await?;
    say_no(env, &mut daemon, &wish, why).await
}

pub async fn say_no(env: &mut Env, daemon: &mut Daemon, wish: &WishInfo, why: String) -> Outcome {
    let request = Request::People(PeopleAsk::Refuse { wish: wish.id, why });
    let reply = daemon.perform(env, &request).await?;
    let done = format!("You said no. {} gets no agent.", who(wish));
    finish(env, &reply, &done)
}

pub async fn end(env: &mut Env, id: &str) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let wish = find(env, &mut daemon, id).await?;
    let request = Request::People(PeopleAsk::End { wish: wish.id });
    let reply = daemon.perform(env, &request).await?;
    let done = match (wish.state, wish.is_yours) {
        (WishState::Waits, true) => "You took your request back.".to_owned(),
        (WishState::Waits, false) => {
            format!("Nothing changed. To say no, run `murmur person refuse {id}`.")
        }
        (_, true) => format!("You do not use the agent of {} any more.", who(&wish)),
        (_, false) => format!("{} cannot use your agent any more.", who(&wish)),
    };
    finish(env, &reply, &done)
}

fn refusal(refusal: ShareRefusal) -> CliError {
    let (message, fix) = match refusal {
        ShareRefusal::Level(level) => (
            format!("this needs {} access to the agent", level_word(level)),
            "ask the person for more access".to_owned(),
        ),
        ShareRefusal::Expired | ShareRefusal::NoAccess | ShareRefusal::OtherMachine => (
            "you cannot use this agent now".to_owned(),
            format!("run `{LIST}` to see why, and ask again if you need it"),
        ),
    };
    CliError::Usage { message, fix }
}

pub async fn agent(env: &mut Env, id: &str, text: Option<String>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let wish = find(env, &mut daemon, id).await?;
    let agent = match &wish.agent {
        Some(agent) if wish.is_yours && wish.state == WishState::Lent => agent.clone(),
        _ => return Err(refusal(ShareRefusal::NoAccess)),
    };
    let text = match text.as_deref() {
        Some("-") => Some(env.read_text()?),
        _ => text,
    };
    let guest = match text {
        Some(text) if text.trim().is_empty() => return Err(CliError::NothingToSend),
        Some(text) => GuestAsk::Act(GuestAct::Write {
            agent: agent.agent.clone(),
            text,
        }),
        None => GuestAsk::Look { before: None },
    };
    let request = Request::Share(ShareAsk::Guest {
        machine: agent.machine.clone(),
        guest,
    });
    let reply = daemon.request(env, &request).await?;
    let Reply::Share(ShareReply::Answer(answer)) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    match answer {
        GuestAnswer::Refused(why) => return Err(refusal(*why)),
        GuestAnswer::View(view) if !env.json => {
            let text = look_at(&env.look(), view, &agent);
            env.print(&text)?;
            return Ok(exit::OK);
        }
        GuestAnswer::View(_)
        | GuestAnswer::Done
        | GuestAnswer::AsksOwner(_)
        | GuestAnswer::Drive(_) => {}
    }
    let done = format!("Written to {agent}. `murmur person agent {id}` shows what it answers.");
    finish(env, &reply, &done)
}

/// What the agent does, and the newest of its work, oldest first.
fn look_at(look: &Look, view: &GuestView, agent: &Address) -> String {
    let one = view.agents.iter().find(|one| one.name == agent.agent);
    let Some(one) = one else {
        return format!("{agent} is not there any more.");
    };
    let mut text = look.paint(Tone::Strong, &agent.to_string());
    for words in [&one.title, &one.activity] {
        if !words.is_empty() {
            text += &format!("  {}", clean(words));
        }
    }
    text.push('\n');
    let line = |item: &Item| match &item.event {
        Event::Message(message) => match &message.from {
            Sender::Agent(from) if *from == agent.agent => Some((
                format!("{from} to {}", message.to.agent),
                message.text.clone(),
            )),
            _ if message.to.agent == agent.agent => {
                Some((format!("To {}", agent.agent), message.text.clone()))
            }
            _ => None,
        },
        Event::Answer(answer) if answer.from == agent.agent => {
            Some((answer.from.to_string(), answer.text.clone()))
        }
        _ => None,
    };
    let found = view.history.iter().filter_map(|item| {
        let (title, words) = line(item)?;
        Some((item.timestamp.millis, title, words))
    });
    let mut found: Vec<_> = found.take(20).collect();
    found.reverse();
    if found.is_empty() {
        text += "  Nothing was written since it was lent.\n";
    }
    for (at, title, words) in found {
        let time = look.time(at);
        text += &format!("\n{title}  {}\n", look.paint(Tone::Quiet, &time));
        text += &indent(&clean_lines(&words), 2, look.width);
    }
    let waiting = view.approvals.len() + view.questions.len() + view.dialogs.len();
    if waiting > 0 {
        let hint = format!("{waiting} waiting for an answer, on the page and in the window.");
        text += &format!("\n{}", look.hint(&hint));
    }
    text
}
