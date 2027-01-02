//! `murmur agents model`, `murmur agents commands`, `murmur agents run` and
//! `murmur room model`.

use std::time::Duration;

use murmur_core::Address;
use murmur_proto::{
    AgentCommand, AgentState, ClaudeScreen, CommandRun, DriveAsk, DriveReply, DriveWay,
    FOOTER_NOTE, MODEL_NOTE, Reply, Request, RunAsk, RunState, SetAsk, Status, Tune, TuneOf, Typed,
    Usable, typed,
};

use super::{Outcome, finish, memory, servers, success, usage};
use crate::{
    CliError, Env,
    args::{Clear, Model, RoomModel, Run},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    refused::Refused,
    table::{cell, column, table},
    text::{clean, clean_lines},
};

/// How often to look if a command is done.
const LOOK: Duration = Duration::from_millis(700);

/// What `tune` is called where nothing was chosen.
pub fn words(tune: &Tune) -> String {
    match tune.is_empty() {
        true => "what Claude Code uses there".into(),
        false => clean(&tune.words()),
    }
}

pub(super) async fn ask(
    env: &mut Env,
    daemon: &mut Daemon,
    ask: DriveAsk,
) -> Result<DriveReply, CliError> {
    match daemon.request(env, &Request::Drive(ask)).await? {
        Reply::Drive(reply) => Ok(reply),
        _ => Err(CliError::UnexpectedReply),
    }
}

/// These are acts of the Human, so an agent cannot even wait for a yes to one.
pub(super) fn by_hand(env: &Env) -> Result<(), CliError> {
    match env.inside_claude {
        true => Err(Refused::ByHand.into()),
        false => Ok(()),
    }
}

pub(super) async fn look(
    env: &mut Env,
    daemon: &mut Daemon,
    agent: &Address,
) -> Result<AgentState, CliError> {
    let agent = agent.clone();
    match ask(env, daemon, DriveAsk::Look { agent }).await? {
        DriveReply::State(state) => Ok(*state),
        _ => Err(CliError::UnexpectedReply),
    }
}

pub async fn model(env: &mut Env, daemon: &mut Daemon, args: Model) -> Outcome {
    by_hand(env)?;
    let agent: Address = args.agent.parse()?;
    let state = look(env, daemon, &agent).await?;
    let (of, before) = match (&args.subagent, args.subagents) {
        (Some(typed), _) => {
            let id = subagent(&state, typed)?;
            let before = state.chosen.each.get(&id).cloned().unwrap_or_default();
            (TuneOf::Subagent(id), before)
        }
        (None, true) => (TuneOf::Subagents, state.chosen.subagents.clone()),
        (None, false) => (TuneOf::Agent, state.chosen.agent.clone()),
    };
    let Some(tune) = args.wanted.over(args.model.as_ref(), &before) else {
        return show(env, &agent, &state);
    };
    let set = |sure| DriveAsk::Set {
        agent: agent.clone(),
        set: SetAsk {
            of: of.clone(),
            tune: tune.clone(),
            sure,
        },
    };
    let mut reply = ask(env, daemon, set(args.yes)).await?;
    if let DriveReply::Restarts { lines } = &reply {
        env.note(&clean_lines(&lines.join("\n")));
        env.confirm(&format!("Start {agent} again?"), false)?;
        reply = ask(env, daemon, set(true)).await?;
    }
    if reply != DriveReply::Set {
        return Err(CliError::UnexpectedReply);
    }
    let who = match &of {
        TuneOf::Agent => agent.to_string(),
        TuneOf::Subagents => format!("The subagents of {agent}"),
        TuneOf::Subagent(id) => format!("The subagent {} of {agent}", clean(id)),
    };
    let when = match state.way {
        DriveWay::Live => "from the next step on",
        DriveWay::Restart | DriveWay::Terminal => "after the new start",
    };
    if state.way == DriveWay::Live && tune.model != before.model && !env.json {
        env.note(&format!("{MODEL_NOTE} {FOOTER_NOTE}"));
    }
    let done = format!("{who}: {} {when}.", words(&tune));
    finish(env, &Reply::Drive(DriveReply::Set), &done)
}

/// One that runs, by the start of its ID.
fn subagent(state: &AgentState, typed: &str) -> Result<String, CliError> {
    let mut all = state.subagents.keys().filter(|id| id.starts_with(typed));
    match (all.next(), all.next()) {
        (Some(id), None) => Ok(id.clone()),
        (None, _) => Ok(typed.to_owned()),
        (Some(_), Some(_)) => Err(CliError::Usage {
            message: format!("more than one subagent fits {typed:?}"),
            fix: "copy the ID from `murmur agents`".into(),
        }),
    }
}

fn show(env: &mut Env, agent: &Address, state: &AgentState) -> Outcome {
    if env.json {
        env.print_json(&serde_json::json!({
            "now": state.now,
            "chosen": state.chosen,
            "subagents": state.subagents,
            "way": state.way,
        }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut text = look.heading(&agent.to_string());
    text += &format!("  Uses now       {}\n", words(&state.now));
    text += &format!("  You chose      {}\n", chosen(&state.chosen.agent));
    text += &format!("  Its subagents  {}\n", chosen(&state.chosen.subagents));
    for (id, tune) in &state.subagents {
        text += &format!("    {}  {}\n", clean(id), words(tune));
    }
    text += &look.hint(match state.way {
        DriveWay::Live => "A change counts from the next step of the agent.",
        DriveWay::Restart => "A change needs a new start of the agent. Its conversation stays.",
        DriveWay::Terminal => {
            "murmur cannot change it now. Type /model or /effort in the terminal of the agent."
        }
    });
    env.print(&text)?;
    Ok(exit::OK)
}

fn chosen(tune: &Tune) -> String {
    match tune.is_empty() {
        true => "nothing in murmur".into(),
        false => words(tune),
    }
}

pub async fn commands(
    env: &mut Env,
    daemon: &mut Daemon,
    agent: &str,
    part: Option<&str>,
) -> Outcome {
    by_hand(env)?;
    let agent: Address = agent.parse()?;
    let mut state = look(env, daemon, &agent).await?;
    if let Some(part) = part {
        let part = part.trim_start_matches('/').to_lowercase();
        let fits = |one: &AgentCommand| {
            one.name.to_lowercase().contains(&part) || one.about.to_lowercase().contains(&part)
        };
        state.commands.retain(fits);
    }
    if env.json {
        env.print_json(&state)?;
        return Ok(exit::OK);
    }
    if let Some(problem) = &state.problem {
        env.warn(problem);
    }
    if state.commands.is_empty() {
        env.print("No command fits.")?;
        return Ok(exit::OK);
    }
    let text = list(&env.look(), &state.commands);
    env.print(&text)?;
    Ok(exit::OK)
}

pub(super) fn list(look: &Look, all: &[AgentCommand]) -> String {
    let row = |one: &AgentCommand| {
        let (tone, can) = match &one.usable {
            Usable::Runs => (Tone::Good, "runs".to_owned()),
            Usable::Chooser => (Tone::Good, "murmur sets it".to_owned()),
            Usable::WithWords { why } => (Tone::Good, why.clone()),
            Usable::Blocked { .. } if one.screen.is_some() => (Tone::Good, "runs".to_owned()),
            Usable::Blocked { why, instead } => (Tone::Quiet, format!("no: {why} {instead}")),
        };
        vec![
            cell(Tone::Strong, format!("/{}", clean(&one.name))),
            cell(tone, clean(&can)),
            clean(&one.about).into(),
            cell(Tone::Quiet, one.source.words()),
        ]
    };
    let columns = [
        column("COMMAND"),
        column("FROM MURMUR").flexible(),
        column("WHAT").flexible().optional(1),
        column("FROM").optional(2),
    ];
    table(look, &columns, &all.iter().map(row).collect::<Vec<_>>())
}

pub async fn run(env: &mut Env, daemon: &mut Daemon, status: &Status, args: Run) -> Outcome {
    by_hand(env)?;
    let agent: Address = args.agent.parse()?;
    let text = args.command.join(" ");
    let Typed::Command { name, words } = typed(&text) else {
        return Err(CliError::Usage {
            message: "a command begins with a slash, such as /compact".into(),
            fix: "to write to the agent, use `murmur send`".into(),
        });
    };
    match ClaudeScreen::of_command(name) {
        Some(ClaudeScreen::Context) => {
            let asked = Clear {
                agent: args.agent,
                words: vec![words.to_owned()],
                yes: args.yes,
                no_wait: args.no_wait,
            };
            return usage::clear(env, daemon, asked).await;
        }
        Some(screen @ (ClaudeScreen::Usage | ClaudeScreen::Status)) if words.is_empty() => {
            return usage::show(env, daemon, status, (&agent, screen)).await;
        }
        Some(ClaudeScreen::Servers) if words.is_empty() => {
            return servers::show(env, daemon, &agent).await;
        }
        Some(ClaudeScreen::Memory) if words.is_empty() => {
            return memory::show(env, daemon, &agent).await;
        }
        Some(ClaudeScreen::Skills) if words.is_empty() => {
            return memory::list_skills(env, daemon, &agent, None).await;
        }
        _ => {}
    }
    start(env, daemon, &agent, (name, words, args.no_wait)).await
}

/// Runs it and waits for what it says.
pub(super) async fn start(
    env: &mut Env,
    daemon: &mut Daemon,
    agent: &Address,
    (name, words, no_wait): (&str, &str, bool),
) -> Outcome {
    let state = look(env, daemon, agent).await?;
    let run = DriveAsk::Run {
        agent: agent.clone(),
        run: RunAsk {
            command: name.to_owned(),
            words: words.to_owned(),
            conversation: state.conversation,
        },
    };
    let id = match ask(env, daemon, run).await? {
        DriveReply::Began { id } => id,
        DriveReply::Restarts { .. } => {
            return Err(CliError::Usage {
                message: format!("{agent} has to start again for this"),
                fix: format!("run `murmur agents model {agent}` with what you want"),
            });
        }
        _ => return Err(CliError::UnexpectedReply),
    };
    if no_wait {
        let done = format!("/{name} waits for {agent}. What it says comes into the chat.");
        return finish(env, &Reply::Drive(DriveReply::Began { id }), &done);
    }
    if !env.json {
        env.busy(&format!("{agent} runs /{name} when its turn is over"));
    }
    wait(env, daemon, agent, &id).await
}

pub(super) async fn wait(env: &mut Env, daemon: &mut Daemon, agent: &Address, id: &str) -> Outcome {
    loop {
        let state = look(env, daemon, agent).await?;
        let found = state.runs.into_iter().find(|run| run.id == id);
        let Some(run) = found else {
            // The conversation is another one.
            return Err(CliError::Usage {
                message: format!("{agent} is in another conversation now"),
                fix: "look at the chat of the agent, then run it again".into(),
            });
        };
        if !run.state.is_open() {
            return ended(env, run);
        }
        tokio::time::sleep(LOOK).await;
    }
}

fn ended(env: &mut Env, run: CommandRun) -> Outcome {
    if env.json {
        env.print_json(&run)?;
        return Ok(match run.state {
            RunState::Failed { .. } => exit::FAILED,
            _ => exit::OK,
        });
    }
    match run.state {
        RunState::Failed { failure, .. } => Err(CliError::Client(
            murmur_client::ClientError::Refused(failure),
        )),
        RunState::Done { text, .. } if text.trim().is_empty() => {
            let ran = clean(&format!("/{} {}", run.command, run.words));
            let line = success(env, &format!("{} is done. It said nothing.", ran.trim()));
            env.print(&line)?;
            Ok(exit::OK)
        }
        RunState::Done { text, is_cut, .. } => {
            env.print(&clean_lines(&text))?;
            if is_cut {
                env.note("This is only the beginning. The terminal of the agent has all of it.");
            }
            Ok(exit::OK)
        }
        RunState::Waits | RunState::Works => Err(CliError::UnexpectedReply),
    }
}

/// `murmur room model`: with what new agents of the room start.
pub async fn room(env: &mut Env, args: RoomModel) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let DriveReply::Room { tune } = ask(env, &mut daemon, DriveAsk::Room).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if let Some(tune) = args.wanted.over(args.model.as_ref(), &tune) {
        by_hand(env)?;
        let done = format!("New agents of this room start with {}.", words(&tune));
        ask(env, &mut daemon, DriveAsk::SetRoom { tune }).await?;
        return finish(env, &Reply::Drive(DriveReply::Set), &done);
    }
    if env.json {
        env.print_json(&DriveReply::Room { tune })?;
        return Ok(exit::OK);
    }
    let text = format!(
        "New agents of this room start with {}.\n{}",
        words(&tune),
        env.look().hint(
            "`murmur room model opus --effort high` changes it. Agents that run keep what they have."
        )
    );
    env.print(&text)?;
    Ok(exit::OK)
}
