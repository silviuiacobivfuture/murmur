//! How setup looks for a session, until there is one to join or the Human wants
//! a new one.

use std::net::SocketAddr;

use murmur_client::ClientError;
use murmur_proto::Failure;

use super::session::{self, Choice};
use crate::{
    CliError, Env,
    daemon::Daemon,
    look::Tone,
    prompt::Offer,
    text::{clean, width},
};

/// More would push the question off the screen.
const SHOWN: usize = 8;

/// One of the Human's computers that was asked and has no session to offer.
struct Computer {
    name: String,
    address: SocketAddr,
    silent: bool,
}

/// What was chosen where no session was found.
enum Way {
    Again,
    Join(Choice),
    Create,
}

/// Returns the session to join, or `None` to create one.
pub async fn choose(env: &mut Env, daemon: &mut Daemon) -> Result<Option<Choice>, CliError> {
    loop {
        env.busy(session::SEARCHING);
        let mut computers = Vec::new();
        match session::search(env, daemon).await {
            Ok(found) => {
                let choices = session::group(found.sessions, None);
                if !choices.is_empty() {
                    return one_of(env, choices);
                }
                computers = self::computers(env, &found.silent).await;
                none_offered(env, &computers).await;
            }
            Err(CliError::Client(ClientError::Refused(failure))) => {
                env.warn(&failure);
                env.note("\nSo murmur could not look for your other machines.");
            }
            Err(error) => return Err(error),
        }
        match ways(env, computers).await? {
            Way::Again => {}
            Way::Join(choice) => return Ok(Some(choice)),
            Way::Create => return Ok(None),
        }
    }
}

const FLAG: &str = "--create or --join";

fn one_of(env: &mut Env, mut choices: Vec<Choice>) -> Result<Option<Choice>, CliError> {
    env.note(match choices.len() {
        1 => "\nFound your session. Join it, and this machine works with the others in it.",
        _ => "\nFound your sessions. Join one, and this machine works with the others in it.",
    });
    let join = |choice: &Choice| {
        let about = "You need its password.";
        Offer::new(format!("Join {}", session::describe(choice)), about)
    };
    let mut offers: Vec<_> = choices.iter().map(join).collect();
    offers.push(Offer::new(
        "Create a new session",
        "A separate group. Its machines and agents do not see those above.",
    ));
    let index = env.choose("What would you like?", &offers, FLAG)?;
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

/// Says what each computer answered.
async fn none_offered(env: &mut Env, computers: &[Computer]) {
    if computers.is_empty() {
        let why = session::seen(env).await;
        return env.note(&format!("\nNo session was found: {why}."));
    }
    env.note("\nNo session was found. murmur asked your other computers:");
    let widest = computers.iter().map(|it| width(&it.name)).max();
    let look = env.err_look();
    for computer in computers {
        let gap = " ".repeat(widest.unwrap_or(0) - width(&computer.name) + 2);
        let said = match computer.silent {
            true => look.paint(Tone::Warn, "did not answer"),
            false => "answered, but did not name a session".into(),
        };
        env.note(&format!("  {}{gap}{said}", computer.name));
    }
    if computers.iter().any(|computer| computer.silent) {
        env.note(
            "\nIf your session is on one that did not answer, run `murmur fix` there. It \
             finds out whether murmur runs, and whether that computer's firewall blocks it. Then \
             look again.",
        );
    }
}

/// A second session by mistake is the most common trouble, so nothing is
/// created unless that was chosen.
async fn ways(env: &mut Env, computers: Vec<Computer>) -> Result<Way, CliError> {
    env.note(
        "\nIf you use murmur on another machine already, this one should join the session there. \
         If this is your first machine, create a session.",
    );
    let open: Vec<_> = computers.into_iter().filter(|it| !it.silent).collect();
    let mut offers = vec![Offer::new(
        "Look again",
        "Your session is on another machine. Switch that one on first, and start murmur there.",
    )];
    offers.extend(open.iter().map(|computer| {
        let label = format!("Join the session on {}", computer.name);
        Offer::new(label, "It answered. You need the password of its session.")
    }));
    offers.push(Offer::new(
        "Join by address",
        "You know the name or address of the other machine in your network, such as 100.64.0.7.",
    ));
    offers.push(Offer::new(
        "Create a new session",
        "This is your first machine, or you want a separate group. It will not see machines of \
         another session.",
    ));
    offers.push(Offer::new(
        "Stop, and fix the network first",
        "Nothing is created. `murmur setup` goes on from here later.",
    ));
    let count = offers.len();
    let index = env.choose("What would you like?", &offers, FLAG)?;
    let through = |address| Choice {
        name: String::new(),
        machines: Vec::new(),
        addresses: vec![address],
        id: None,
    };
    Ok(match index {
        0 => Way::Again,
        index if index == count - 1 => {
            env.note(
                "\nBoth machines must be in the same Tailscale network, with the same user, and \
                 murmur must run on both. `murmur doctor` checks that on each of them.",
            );
            return Err(CliError::Declined);
        }
        index if index == count - 2 => Way::Create,
        index if index == count - 3 => Way::Join(through(by_address(env).await?)),
        index => Way::Join(through(open[index - 1].address)),
    })
}

/// An address, or the name that Tailscale has for one of the Human's computers.
async fn by_address(env: &mut Env) -> Result<SocketAddr, CliError> {
    let port = env.port;
    let mut known = Vec::new();
    if let Ok(tailnet) = env.tailnet.status().await {
        for node in tailnet.candidates() {
            if let Some(ip) = node.addresses.iter().find(|ip| ip.is_ipv4()) {
                known.push((node.hostname.to_lowercase(), SocketAddr::new(*ip, port)));
            }
        }
    }
    let find = |text: &str| {
        let named = known.iter().find(|(name, _)| *name == text.to_lowercase());
        session::address(text, port).or(named.map(|(_, address)| *address))
    };
    let check = |text: &str| match find(text) {
        Some(_) => Ok(()),
        None => Err(Failure {
            code: "session.not_found".into(),
            message: format!("{:?} is no address and no computer of yours", clean(text)),
            why: "murmur needs an address in your network, or the name of a computer there".into(),
            fix: "run `tailscale ip -4` on the other machine to see it".into(),
        }),
    };
    let question = "Address of the other machine";
    let text = env.ask_checked((question, ""), &check, "an address", "--through <address>")?;
    find(&text).ok_or(CliError::UnexpectedReply)
}
