//! `murmur login` and `logout`: the Human shows once that they sit here. On a new machine
//! it also makes that one of theirs, and offers the rooms of the others.

use std::{net::SocketAddr, time::Duration};

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{
    Failure, FoundHuman, LoginAsk, LoginReply, Reply, Request, RoomState, RoomThere, Secret,
};
use tokio::time::sleep;

use super::{
    Outcome, finish,
    password::typed,
    room::{address, choose_machine},
};
use crate::{
    CliError, Env, args,
    daemon::{Daemon, PASSWORD, log_in},
    prompt::Offer,
    talk::or_interrupted,
    text::clean,
};

const TRIES: usize = 3;
/// How often the rooms of the other machines are looked for after logging in, and how
/// long to wait between. They tell them within a moment.
const LOOKS: u32 = 10;
const PAUSE: Duration = Duration::from_millis(500);

/// Another machine that somebody can log in through.
pub struct Way {
    pub address: SocketAddr,
    pub machines: Vec<Label>,
}

pub async fn run(env: &mut Env, args: args::Login) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let info = daemon.login_info().await?;
    if info.is_agent {
        return Err(crate::refused::Refused::ByHand.into());
    }
    if info.has_password && args.through.is_none() {
        if info.logged_in {
            return finish(env, &Reply::Done, "You are logged in here already.");
        }
        let password = here(env, &mut daemon).await?;
        others(env, &mut daemon, password).await?;
        return finish(env, &Reply::Done, IN);
    }
    let Some(way) = find(env, &mut daemon, args.through.as_deref()).await? else {
        return Err(CliError::Client(ClientError::Refused(nobody())));
    };
    let current = match info.has_password {
        true => {
            env.note(
                "This machine has a murmur password already. The one of the other machines \
                 replaces it. Type the one of this machine first, and then the other one.",
            );
            Some(here(env, &mut daemon).await?)
        }
        false => None,
    };
    let name = args.machine.as_deref();
    let password = become_own(env, &mut daemon, &way, (name, current)).await?;
    if env.can_ask() {
        rooms(env, &mut daemon, &password, None).await?;
    } else {
        env.note("`murmur join` with the name of a room brings this machine into it.");
    }
    finish(env, &Reply::Done, IN)
}

const IN: &str = "You are logged in here, until the computer restarts. `murmur logout` ends it.";

/// The same words as the daemon has for one address.
fn nobody() -> Failure {
    Failure {
        code: "login.nobody_there".into(),
        message: "murmur found no other machine of yours to log in through".into(),
        why: "murmur must run there, have a password, and be in the same tailnet as you".into(),
        fix: "run `murmur status` there, or give its address with `--through`; if this is your \
              first machine, run `murmur setup`"
            .into(),
    }
}

pub async fn out(env: &mut Env, everywhere: bool) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let ask = Request::Login(LoginAsk::Out { everywhere });
    daemon.request(env, &ask).await?;
    let done = match everywhere {
        true => "You are logged out in every terminal and window of this machine.",
        false => "You are logged out here.",
    };
    finish(env, &Reply::Done, done)
}

/// Asks for the password until it is right, and logs in here.
async fn here(env: &mut Env, daemon: &mut Daemon) -> Result<Secret, CliError> {
    let mut left = TRIES;
    loop {
        left -= 1;
        let password = typed(env, PASSWORD)?;
        // A script that logs in wants it to last, or it would add the password itself.
        match daemon.here(env, &log_in(password.clone(), false)).await {
            Ok(_) => return Ok(password),
            Err(error) if left > 0 && !env.is_piped && is_wrong(&error) => {
                env.warn(&error.failure());
            }
            Err(error) => return Err(error),
        }
    }
}

fn is_wrong(error: &CliError) -> bool {
    let wrong = ["proof.wrong_password", "pair.rejected", "password.of_room"];
    let CliError::Client(ClientError::Refused(failure)) = error else {
        return false;
    };
    wrong.contains(&failure.code.as_str())
}

/// Says what this machine is not in yet. After a login that was asked for by hand.
async fn others(env: &mut Env, daemon: &mut Daemon, password: Secret) -> Result<(), CliError> {
    let is_open = |room: &RoomThere| room.state == RoomState::Open;
    let all = list(daemon).await?;
    if all.iter().any(is_open) && env.can_ask() {
        rooms(env, daemon, &password, None).await?;
    }
    Ok(())
}

/// Looks for the machines of the Human. `None` if there are none, or only older ones.
pub async fn find(
    env: &mut Env,
    daemon: &mut Daemon,
    through: Option<&str>,
) -> Result<Option<Way>, CliError> {
    if let Some(address) = through.and_then(|text| address(text, env.port)) {
        return Ok(Some(Way {
            address,
            machines: Vec::new(),
        }));
    }
    env.busy("Looking for your other machines...");
    let ask = Request::Login(LoginAsk::Find);
    let reply = or_interrupted(daemon.request(env, &ask)).await?;
    let Reply::Login(LoginReply::Found { humans, .. }) = reply else {
        return Ok(None);
    };
    let is_meant = |human: &FoundHuman| {
        through.is_none_or(|name| human.machines.iter().any(|it| it.as_str() == name))
    };
    let mut ways: Vec<_> = humans.into_iter().filter(is_meant).collect();
    let place = match ways.len() {
        0 => return Ok(None),
        1 => 0,
        _ => {
            // Several, because each chose a password before they knew of each other.
            let offers: Vec<_> = ways
                .iter()
                .map(|way| Offer::new(names(&way.machines), "They have one password together."))
                .collect();
            env.choose("Which machines do you want to join?", &offers, "--through")?
        }
    };
    let way = ways.swap_remove(place);
    Ok(Some(Way {
        address: way.address,
        machines: way.machines,
    }))
}

pub fn names(machines: &[Label]) -> String {
    let names: Vec<_> = machines.iter().map(|name| clean(name.as_str())).collect();
    names.join(", ")
}

/// Makes this machine one of the Human's, who types their password. `current` is the one of
/// this machine, if it has one.
pub async fn become_own(
    env: &mut Env,
    daemon: &mut Daemon,
    way: &Way,
    (name, current): (Option<&str>, Option<Secret>),
) -> Result<Secret, CliError> {
    let mut taken = way.machines.clone();
    let mut machine = choose_machine(env, name, &taken).await?;
    let prompt = match current {
        Some(_) => "Password of the other machines: ",
        None => PASSWORD,
    };
    let mut password = typed(env, prompt)?;
    let mut left = TRIES;
    loop {
        left -= 1;
        env.busy("Logging in...");
        let ask = Request::Login(LoginAsk::Join {
            through: way.address,
            machine: machine.clone(),
            password: password.clone(),
            current: current.clone(),
        });
        let error = match or_interrupted(daemon.here(env, &ask)).await {
            Ok(_) => {
                daemon.chosen(env, &password).await?;
                env.note(&format!("{machine} is one of your machines now."));
                return Ok(password);
            }
            Err(error) => error,
        };
        let code = super::changes::code(&error).to_owned();
        match code.as_str() {
            _ if left == 0 => return Err(error),
            "machine.name_taken" if env.can_ask() && name.is_none() => {
                env.warn(&error.failure());
                taken.push(machine);
                machine = choose_machine(env, None, &taken).await?;
            }
            _ if is_wrong(&error) && !env.is_piped => {
                env.warn(&error.failure());
                password = typed(env, prompt)?;
            }
            _ => return Err(error),
        }
    }
}

/// The rooms of all machines of the Human.
pub async fn list(daemon: &mut Daemon) -> Result<Vec<RoomThere>, CliError> {
    match daemon.ask_login(LoginAsk::Rooms).await {
        Ok(LoginReply::Rooms { rooms }) => Ok(rooms),
        Ok(_) => Err(CliError::UnexpectedReply),
        Err(CliError::Client(ClientError::Refused(failure))) if failure.code == "password.none" => {
            Ok(Vec::new())
        }
        Err(error) => Err(error),
    }
}

/// Waits a moment for the other machines to tell their rooms.
async fn told(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<RoomThere>, CliError> {
    env.busy("Looking for your rooms...");
    let mut looks = LOOKS;
    loop {
        looks -= 1;
        let mut all = list(daemon).await?;
        if looks == 0 || all.iter().any(|room| room.state == RoomState::Open) {
            all.retain(|room| room.state != RoomState::Here);
            return Ok(all);
        }
        or_interrupted(async {
            sleep(PAUSE).await;
            Ok(())
        })
        .await?;
    }
}

/// Offers the rooms where this machine is not, or takes the one that was named. Returns
/// how many it is in now, or gets into later.
pub async fn rooms(
    env: &mut Env,
    daemon: &mut Daemon,
    password: &Secret,
    wanted: Option<&str>,
) -> Result<usize, CliError> {
    let mut all = told(env, daemon).await?;
    if let Some(wanted) = wanted {
        all.retain(|room| room.name.as_str() == wanted);
        if all.is_empty() {
            return Err(CliError::UnknownRoom {
                name: wanted.into(),
                why: "none of your machines is in a room with that name".into(),
            });
        }
    } else if all.len() > 1 || env.can_ask() {
        if all.is_empty() {
            return Ok(0);
        }
        let offer = |room: &RoomThere| {
            let about = match (&room.state, room.is_own) {
                (RoomState::Open, true) => "",
                (RoomState::Open, false) => "Somebody invited you to it.",
                _ => "Its machines are off now. This one comes in once one of them is on.",
            };
            let label = format!(
                "{} (on {})",
                clean(room.name.as_str()),
                names(&room.machines)
            );
            Offer::new(label, about)
        };
        let offers: Vec<_> = all.iter().map(offer).collect();
        let question = "Which rooms does this machine take part in?";
        let places = env.choose_from(question, &offers, true, "a room name")?;
        let mut place = 0;
        all.retain(|_| {
            place += 1;
            places.contains(&(place - 1))
        });
    }
    enter(env, daemon, password, all).await
}

/// Goes into the rooms, and says what became of each.
async fn enter(
    env: &mut Env,
    daemon: &mut Daemon,
    password: &Secret,
    chosen: Vec<RoomThere>,
) -> Result<usize, CliError> {
    if chosen.is_empty() {
        return Ok(0);
    }
    env.busy("Joining...");
    let ids: Vec<_> = chosen.iter().map(|room| room.id).collect();
    let ask = Request::Login(LoginAsk::Enter {
        rooms: ids.clone(),
        password: password.clone(),
    });
    let reply = or_interrupted(daemon.here(env, &ask)).await?;
    let Reply::Login(LoginReply::Rooms { rooms }) = reply else {
        return Err(CliError::UnexpectedReply);
    };
    let (mut count, mut failed) = (0, None);
    for room in rooms.into_iter().filter(|room| ids.contains(&room.id)) {
        let name = clean(room.name.as_str());
        match room.state {
            RoomState::Here => {
                env.note(&format!("This machine is in the room {name} now."));
                count += 1;
            }
            RoomState::Open | RoomState::Away | RoomState::Waits { .. } => {
                env.note(&format!(
                    "The machines of {name} are off. This machine comes in once one of them is \
                     on, in the next 24 hours."
                ));
                count += 1;
            }
            RoomState::Failed(failure) => {
                env.warn(&failure);
                failed = Some(failure);
            }
        }
    }
    match failed {
        Some(failure) if count == 0 => Err(CliError::Client(ClientError::Refused(failure))),
        _ => Ok(count),
    }
}
