//! Choosing, starting or waiting for the orchestrator, and which machines may
//! start one: parts of `murmur agents`.

use murmur_core::{Address, Label};
use murmur_proto::{Holding, Leading, Request, RoleFacts, Status};
use serde_json::json;

use super::{Outcome, finish};
use crate::{
    CliError, Env,
    args::{Orchestrator, Switch},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    refused::Refused,
    text::clean,
};

pub async fn choose(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    args: Orchestrator,
) -> Outcome {
    if let Some(agent) = args.agent {
        let agent: Address = agent.parse()?;
        let done = format!("{agent} is the orchestrator now. It coordinates the other agents.");
        let request = Request::SetOrchestrator { agent };
        let reply = daemon.perform(env, &request).await?;
        return finish(env, &reply, &done);
    }
    if let Some(machine) = args.start {
        let machine = match machine.as_str() {
            "" => usual(status)?,
            machine => machine.parse()?,
        };
        return start(env, daemon, status, (machine, args.folder), args.yes.yes).await;
    }
    wait(env, daemon, status).await
}

/// The session's home, or whoever stands in for it.
fn usual(status: &Status) -> Result<Label, CliError> {
    let home = status.roles.home.as_ref();
    let home = home.map(|home| match (home.state, &home.standing_in) {
        (Holding::Replaced, Some(other)) => other.clone(),
        _ => home.machine.clone(),
    });
    home.ok_or_else(|| CliError::Usage {
        message: "this session has no home that is known here".into(),
        fix: "name a machine, such as `murmur agents orchestrator --start desk`".into(),
    })
}

async fn start(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    (machine, folder): (Label, Option<String>),
    yes: bool,
) -> Outcome {
    if let (Leading::Here, Some(agent)) = (&status.roles.leading, &status.orchestrator) {
        let question = format!("{agent} leads now. Start a new one in its place?");
        env.confirm(&question, yes)?;
    }
    let request = Request::StartOrchestrator {
        machine: machine.clone(),
        folder,
    };
    let reply = daemon.perform(env, &request).await?;
    let done = format!(
        "Starting a new Claude on {machine}. It gets a summary of the open work, and leads once \
         it has reported in, within 90 seconds. `murmur status` shows how it goes."
    );
    finish(env, &reply, &done)
}

async fn wait(env: &mut Env, daemon: &mut Daemon, status: &Status) -> Outcome {
    let reply = daemon.perform(env, &Request::WaitForOrchestrator).await?;
    let done = match &status.roles.leading {
        Leading::Away { agent, .. } | Leading::Waiting { agent } => format!(
            "murmur asks no more about {agent} until it was back. As soon as it is, it leads \
             again."
        ),
        Leading::Starting { machine } => format!("A new orchestrator is starting on {machine}."),
        Leading::Here | Leading::None => "No orchestrator is gone at the moment.".into(),
    };
    finish(env, &reply, &done)
}

pub async fn allow_start(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    allowed: Option<Switch>,
) -> Outcome {
    let Some(allowed) = allowed.map(|switch| switch == Switch::On) else {
        return show(env, status);
    };
    // Starting costs money, so an agent must not open the way to it.
    if allowed && env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let reply = daemon
        .perform(env, &Request::AllowStart { allowed })
        .await?;
    let this = this_machine(status).map_or("this machine", Label::as_str);
    let mut done = match allowed {
        true => format!(
            "You can start a new orchestrator on {this} from any of your machines now, and from \
             your phone."
        ),
        false => format!("Your other machines cannot start a Claude on {this} any more."),
    };
    if allowed && !status.pin_set {
        done += " It also needs a PIN: `murmur pin set`.";
    }
    finish(env, &reply, &done)
}

/// What each machine of this Human said about it.
fn machines(status: &Status) -> impl Iterator<Item = (&Label, bool, Option<&RoleFacts>)> {
    let own = status.machines.iter().filter(|it| !it.is_foreign);
    own.map(|machine| {
        let facts = machine.facts.as_ref();
        let is_there = machine.online || machine.is_this;
        let roles = facts.and_then(|facts| facts.roles.as_ref());
        (&machine.name, is_there, roles.filter(|_| is_there))
    })
}

fn show(env: &mut Env, status: &Status) -> Outcome {
    if env.json {
        let one = |(name, is_there, roles): (&Label, bool, Option<&RoleFacts>)| {
            json!({
                "machine": name,
                "online": is_there,
                // Null if it does not say.
                "allowed": roles.map(|roles| roles.start_allowed),
                "folders": roles.map(|roles| &roles.folders),
            })
        };
        let all: Vec<_> = machines(status).map(one).collect();
        env.print_json(&json!({ "machines": all }))?;
        return Ok(exit::OK);
    }
    let text = view(&env.look(), status);
    env.print(&text)?;
    Ok(exit::OK)
}

fn view(look: &Look, status: &Status) -> String {
    let mut text = look.heading("Where you can start a new orchestrator");
    for (name, is_there, roles) in machines(status) {
        let (tone, word) = match roles {
            Some(roles) if roles.start_allowed => (Tone::Good, "yes"),
            Some(_) => (Tone::Quiet, "no, not allowed there yet"),
            None if is_there => (Tone::Warn, "no, it needs a newer murmur"),
            None => (Tone::Quiet, "not now, it is offline"),
        };
        let name = look.paint(Tone::Strong, name.as_str());
        text += &format!("  {name}  {}\n", look.paint(tone, word));
        let folders = roles.filter(|roles| roles.start_allowed);
        for folder in folders.iter().flat_map(|roles| &roles.folders) {
            text += &format!("    in {}\n", clean(folder));
        }
    }
    text + "\n"
        + &look.hint(
            "`murmur agents allow-start on` allows it on the machine where you type it, and \
             `off` ends that. `murmur agents orchestrator --start <machine>` starts one.",
        )
}
