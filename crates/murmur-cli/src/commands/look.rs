//! How setup looks for a session, until there is one to join or the Human wants
//! a new one.

use std::net::SocketAddr;

use murmur_client::ClientError;

use super::session::{self, Choice};
use crate::{CliError, Env, daemon::Daemon, text::clean};

/// More would push the question off the screen.
const SHOWN: usize = 8;

/// One of the Human's computers that was asked and has no session to offer.
struct Computer {
    name: String,
    address: SocketAddr,
    silent: bool,
}

/// Returns the session to join, or `None` to create one.
pub async fn choose(env: &mut Env, daemon: &mut Daemon) -> Result<Option<Choice>, CliError> {
    loop {
        env.note("Looking for sessions on your other machines...");
        let found = match session::search(env, daemon).await {
            Ok(found) => found,
            Err(CliError::Client(ClientError::Refused(failure))) => {
                env.warn(&failure);
                env.note(
                    "murmur could not look for your other machines, so they may have a session \
                     already. A new one here would be separate from it.",
                );
                let question = "Create a new session anyway?";
                return match env.agree(question, false, "--create <name>")? {
                    true => Ok(None),
                    false => Err(CliError::Declined),
                };
            }
            Err(error) => return Err(error),
        };
        let choices = session::group(found.sessions, None);
        if !choices.is_empty() {
            return one_of(env, choices);
        }
        let computers = computers(env, &found.silent).await;
        if computers.is_empty() {
            let why = session::seen(env).await;
            env.note(&format!("No session was found: {why}."));
            env.note(
                "This machine will create one now. To join one instead, press Ctrl+C, fix that, \
                 and run `murmur setup` again.\n",
            );
            return Ok(None);
        }
        if let Some(answer) = none_offered(env, &computers)? {
            return Ok(answer);
        }
    }
}

fn one_of(env: &mut Env, mut choices: Vec<Choice>) -> Result<Option<Choice>, CliError> {
    env.note("\nFound. Join one to connect this machine to it:");
    for (index, choice) in choices.iter().enumerate() {
        let what = session::describe(choice);
        env.note(&format!("  {}  Join {what}", index + 1));
    }
    let count = choices.len() + 1;
    env.note(&format!("  {count}  Create a new session"));
    let index = session::ask_number(env, "What would you like?", count, "--create or --join")?;
    Ok((index < choices.len()).then(|| choices.swap_remove(index)))
}

/// The names come from Tailscale, since a silent computer cannot give its own.
async fn computers(env: &Env, silent: &[SocketAddr]) -> Vec<Computer> {
    let Ok(tailnet) = env.tailnet.status().await else {
        return Vec::new();
    };
    let computer = |node: &murmur_tailnet::Node| {
        let ip = node.addresses.iter().find(|ip| ip.is_ipv4())?;
        let address = SocketAddr::new(*ip, env.port);
        Some(Computer {
            name: clean(&node.hostname),
            address,
            silent: silent.contains(&address),
        })
    };
    let mut computers: Vec<_> = tailnet.candidates().filter_map(computer).collect();
    // Those that answered can be joined, so they come first.
    computers.sort_by_key(|computer| computer.silent);
    computers.truncate(SHOWN);
    computers
}

/// Says what each computer answered. `None` looks again.
fn none_offered(env: &mut Env, computers: &[Computer]) -> Result<Option<Option<Choice>>, CliError> {
    env.note("\nNo session was found. murmur asked your other computers:");
    for computer in computers {
        let said = match computer.silent {
            true => "did not answer",
            false => "answered, but did not name a session",
        };
        env.note(&format!("  {}  {said}", computer.name));
    }
    if computers.iter().any(|computer| computer.silent) {
        env.note(
            "\nIf your session is on one that did not answer, run `murmur fix` there. It \
             finds out whether murmur runs, and whether that computer's firewall blocks it. Then \
             look again.",
        );
    }
    env.note("\n  1  Look again");
    let open: Vec<_> = computers
        .iter()
        .filter(|computer| !computer.silent)
        .collect();
    for (index, computer) in open.iter().enumerate() {
        env.note(&format!(
            "  {}  Join the session on {}, if you know its password",
            index + 2,
            computer.name
        ));
    }
    let count = open.len() + 2;
    env.note(&format!(
        "  {count}  Create a new session, separate from any other"
    ));
    let index = session::ask_number(env, "What would you like?", count, "--create or --join")?;
    Ok(match index {
        0 => None,
        index => Some(open.get(index - 1).map(|computer| Choice {
            name: String::new(),
            machines: Vec::new(),
            addresses: vec![computer.address],
            id: None,
        })),
    })
}
