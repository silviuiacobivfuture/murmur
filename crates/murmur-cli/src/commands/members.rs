//! Asks which Claudes of this machine take part in a room, and who leads.

use murmur_proto::{ArrangeAsk, FoundClaude, Lack, Reply, Request, Status};

use super::{Outcome, join_command, success};
use crate::{CliError, Env, daemon::Daemon, error::exit, prompt::Offer, text::clean};

/// `murmur room agents`: for a room that is there.
pub async fn run(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    if !env.can_ask() || env.json {
        return Err(CliError::NeedsInput {
            what: "which Claude sessions to add",
            flag: "/murmur in Claude Code",
        });
    }
    offer(env, &mut daemon).await?;
    let status = daemon.status().await?;
    let text = match lacks(&status) {
        Some(lacks) => format!("{lacks}\n"),
        None => success(env, "The room is ready: it has a lead and a worker."),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// After a room was created. That succeeded, so a problem here is only shown.
pub async fn after_creating(env: &mut Env, daemon: &mut Daemon) -> Result<(), CliError> {
    if !env.can_ask() || env.json {
        return Ok(());
    }
    if daemon.status().await?.pin_set {
        env.note(
            "The room is there. murmur needs its PIN now, to show which Claude sessions are \
             open on this machine.",
        );
    }
    match offer(env, daemon).await {
        Err(error @ (CliError::Interrupted | CliError::Declined)) => Err(error),
        Err(error) => {
            env.warn(&error.failure());
            Ok(())
        }
        Ok(()) => {
            if let Some(lacks) = lacks(&daemon.status().await?) {
                env.note(&lacks);
            }
            Ok(())
        }
    }
}

/// What a room needs before its lead can give out work, in a few words.
pub fn missing(status: &Status) -> Option<&'static str> {
    let lacks = &status.settings.lacks;
    match (lacks.contains(&Lack::Lead), lacks.contains(&Lack::Worker)) {
        (true, true) => Some("a lead and a worker"),
        (true, false) => Some("a lead"),
        (false, true) => Some("a worker"),
        (false, false) => None,
    }
}

/// The same with what to do about it. `None` for a room that is ready.
pub fn lacks(status: &Status) -> Option<String> {
    let what = missing(status)?;
    let join = join_command(status);
    Some(format!(
        "The room is not ready yet: it needs {what}. `murmur agents start` starts an agent on any \
         machine of yours, with `--on <machine>`. `murmur room agents` adds Claude sessions that \
         are open on this one. Or type `{join}` in a Claude Code session."
    ))
}

async fn find(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<FoundClaude>, CliError> {
    let request = Request::Arrange(ArrangeAsk::FindClaudes);
    let Reply::Claudes { claudes, failure } = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if let Some(failure) = &failure {
        env.warn(failure);
    }
    Ok(claudes)
}

async fn offer(env: &mut Env, daemon: &mut Daemon) -> Result<(), CliError> {
    env.concept(
        "Agents",
        "the Claude sessions that work together in a room. A room needs a lead, which gives out \
         the work, and at least one worker.",
    );
    let claudes = find(env, daemon).await?;
    if claudes.is_empty() {
        env.note("No Claude session is open there now. `murmur agents start` starts an agent.");
        return Ok(());
    }
    let question = "Add agents to the room now?";
    if !env.agree(question, true, "/murmur in Claude Code")? {
        return Ok(());
    }
    pick(env, daemon, &claudes).await
}

/// For somebody who said already that they want to add some.
pub async fn add_now(env: &mut Env, daemon: &mut Daemon) -> Result<(), CliError> {
    let claudes = find(env, daemon).await?;
    if claudes.is_empty() {
        env.note("No Claude session is open there now. `murmur agents start` starts an agent.");
        return Ok(());
    }
    pick(env, daemon, &claudes).await
}

async fn pick(env: &mut Env, daemon: &mut Daemon, claudes: &[FoundClaude]) -> Result<(), CliError> {
    let offers: Vec<_> = claudes.iter().map(offered).collect();
    let taken = env.choose_from("Which ones?", &offers, true, "/murmur in Claude Code")?;
    let mut chosen: Vec<_> = taken
        .iter()
        .filter_map(|place| claudes.get(*place))
        .collect();
    let status = daemon.status().await?;
    if status.lead.is_none() && chosen.len() > 1 {
        let offers: Vec<_> = chosen.iter().map(|claude| offered(claude)).collect();
        let lead = env.choose("Which one leads?", &offers, "murmur lead")?;
        // The first agent of a room becomes its lead.
        chosen[..=lead].rotate_right(1);
    }
    add(env, daemon, &chosen, status.lead.is_none()).await
}

async fn add(
    env: &mut Env,
    daemon: &mut Daemon,
    chosen: &[&FoundClaude],
    needs_lead: bool,
) -> Result<(), CliError> {
    let mut is_asleep = false;
    for (place, claude) in chosen.iter().enumerate() {
        let leads = needs_lead && place == 0;
        let request = Request::EnableAgent {
            claude_session: claude.claude_session.clone(),
            name: None,
            title: Some(claude.title.clone()).filter(|title| !title.is_empty()),
            folder: claude.folder.clone().into(),
            switch: claude.agent.is_some(),
        };
        // One that cannot come must not keep the others out.
        match daemon.request(env, &request).await {
            Ok(Reply::Enabled { address }) => {
                let role = if leads { "It is the lead." } else { "" };
                env.finished(format!("Added {address}. {role}").trim_end());
                is_asleep |= claude.agent.is_none();
            }
            Ok(Reply::ChangeWaits { .. }) => {
                env.note(&format!(
                    "{} is in another room that has a PIN. Allow its move with `murmur requests`.",
                    named(claude)
                ));
                if leads && chosen.len() > 1 {
                    env.note(
                        "Until then another one leads. `murmur lead <agent>` changes that later.",
                    );
                }
            }
            Ok(_) => return Err(CliError::UnexpectedReply),
            Err(error @ CliError::Interrupted) => return Err(error),
            Err(error) => env.warn(&error.failure()),
        }
    }
    if is_asleep {
        env.note(
            "If a Claude session was open already, it gets messages from its next prompt on. Type something in each of them once.",
        );
    }
    Ok(())
}

fn named(claude: &FoundClaude) -> String {
    match (&claude.agent, claude.title.trim()) {
        (Some(agent), _) => agent.name.to_string(),
        (None, "") => "Claude session without a name".into(),
        (None, title) => clean(title),
    }
}

fn offered(claude: &FoundClaude) -> Offer {
    let mut about = clean(&claude.folder);
    if let Some(agent) = &claude.agent {
        about += &format!(". Leaves the room {}", agent.room);
        if agent.leads {
            about += ", which is then without a lead";
        }
    }
    if !claude.is_open {
        about += ". Not open now";
    }
    Offer::new(named(claude), about)
}
