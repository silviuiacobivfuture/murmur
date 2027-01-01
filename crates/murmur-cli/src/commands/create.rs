//! A new room. The murmur password protects it, and a PIN if the Human wants one.
//! `murmur defaults` keeps a PIN, so that nobody types it for every room.

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{FirstPin, Request, Secret};

use super::{
    defaults::{self, Kind, Set},
    pin, room,
};
use crate::{
    CliError, Env,
    args::{Entry, Protection},
    daemon::Daemon,
    prompt::Offer,
    talk::or_interrupted,
};

const TRIES: usize = 3;

/// `offers`: whether to ask about a default. `--yes` promises no questions.
pub async fn room(
    env: &mut Env,
    daemon: &mut Daemon,
    name: &Label,
    (entry, protection): (&Entry, &Protection),
    another: bool,
    offers: bool,
) -> Result<(), CliError> {
    let set = defaults::get(env, daemon).await?;
    check(protection, set)?;
    let machine = room::choose_machine(env, entry.machine.as_deref(), &[]).await?;
    // Another machine of the Human has the same one.
    let has_password = env.on.is_some() || daemon.login_info().await?.has_password;
    let mut password = password(env, entry, protection, has_password)?;
    // The next step of setup, if there are any.
    env.step();
    let mut pin = first_pin(env, protection, set)?;
    let mut left = TRIES;
    loop {
        left -= 1;
        let request = Request::CreateRoom {
            room: name.clone(),
            machine: machine.clone(),
            password: password.clone(),
            another,
            pin: pin.clone(),
        };
        if env.draws() {
            env.busy("Creating the room");
        }
        let error = match or_interrupted(daemon.perform(env, &request)).await {
            Ok(_) => break,
            Err(error) => error,
        };
        let CliError::Client(ClientError::Refused(failure)) = &error else {
            return Err(error);
        };
        let is_weak = failure.code == "pin.too_short" || super::password::is_weak(&failure.code);
        if !is_weak || left == 0 || env.is_piped || entry.password_stdin {
            return Err(error);
        }
        env.warn(failure);
        match failure.code.as_str() {
            "pin.too_short" => pin = FirstPin::New(pin::new(env)?),
            _ => password = Some(env.new_password(false)?),
        }
    }
    if let Some(password) = password.filter(|_| env.on.is_none()) {
        daemon.chosen(env, &password).await?;
    }
    env.finished(match pin {
        FirstPin::None => "The room has no PIN. `murmur pin set` sets one later.",
        FirstPin::Default | FirstPin::New(_) => "The PIN is set for the whole room.",
    });
    if entry.password_stdin || !offers {
        return Ok(());
    }
    keep(env, daemon, set, pin).await
}

/// What a flag asks for has to be there, before anything is typed.
fn check(protection: &Protection, set: Set) -> Result<(), CliError> {
    if protection.default_pin && !set.pin {
        return Err(CliError::Usage {
            message: "this machine has no default PIN".into(),
            fix: "set one with `murmur defaults pin`".into(),
        });
    }
    Ok(())
}

/// The first one is chosen here. Later the login shows that it is the Human, and only a
/// script gives the password with the command.
fn password(
    env: &mut Env,
    entry: &Entry,
    protection: &Protection,
    has_password: bool,
) -> Result<Option<Secret>, CliError> {
    if entry.password_stdin {
        return env.new_password(true).map(Some);
    }
    if has_password {
        if protection.default_password {
            env.note("Your murmur password counts for every room now. So --default-password does nothing any more.");
        }
        return Ok(None);
    }
    if !env.can_ask() {
        return Err(CliError::NeedsInput {
            what: "a new murmur password",
            flag: "--password-stdin and pipe it in",
        });
    }
    env.concept(
        "Your murmur password",
        "it is for you, and the same for all your machines and rooms. You type it once in each \
         terminal after the computer starts, and once on each new machine. Keep it somewhere \
         safe: murmur cannot show it again.",
    );
    env.note("It needs at least 10 characters. Several unrelated words work well.");
    env.new_password(false).map(Some)
}

fn first_pin(env: &mut Env, protection: &Protection, set: Set) -> Result<FirstPin, CliError> {
    if protection.default_pin {
        return Ok(FirstPin::Default);
    }
    if protection.no_pin || !env.can_ask() || env.inside_claude {
        return Ok(FirstPin::None);
    }
    env.concept(
        "PIN",
        "it proves that it is you who decides, and not an agent. murmur asks for it before you \
         approve something, send as yourself or change who may do what.",
    );
    env.concept(
        "With your password alone",
        "you send messages, say yes or no to each request, add and remove machines, and change \
         settings. You type it once after the computer starts, and again for what cannot be undone.",
    );
    env.concept(
        "With a PIN too",
        "you can start agents and leads, see the work of agents on your other machines, and let \
         messages pass without your yes. Each of these needs the PIN.",
    );
    env.weigh(
        &[
            "Agents that run commands cannot simply act as you.",
            "One PIN covers every machine in the room.",
        ],
        &[
            "You type it for each such command in a terminal, and in the window again after 10 \
             minutes without input.",
            "You cannot allow a message from its notification.",
            "It is not complete protection: a program that runs as you can still read murmur's \
             files.",
        ],
        "no, unless your agents run commands without asking you, or should write to each other \
         without your yes.",
    );
    if !set.pin {
        return Ok(match env.agree("Set a PIN now?", false, "--no-pin")? {
            true => FirstPin::New(pin::new(env)?),
            false => FirstPin::None,
        });
    }
    let offers = [
        Offer::new("Your default PIN", "You set it with `murmur defaults`"),
        Offer::new("A new PIN", "Only for this room"),
        Offer::new("No PIN", "You can set one later"),
    ];
    let place = env.choose("Which PIN does the room get?", &offers, "--default-pin")?;
    Ok(match place {
        0 => FirstPin::Default,
        1 => FirstPin::New(pin::new(env)?),
        _ => FirstPin::None,
    })
}

/// Offers to keep the PIN that was typed. The room is there, so a problem is only shown.
async fn keep(env: &mut Env, daemon: &mut Daemon, set: Set, pin: FirstPin) -> Result<(), CliError> {
    let FirstPin::New(pin) = pin else {
        return Ok(());
    };
    let question = "Keep this PIN as the default for new rooms on this machine?";
    if set.pin || !env.can_ask() || !env.agree(question, false, "`murmur defaults`")? {
        return Ok(());
    }
    match daemon.perform(env, &Kind::Pin.ask(Some(pin), None)).await {
        Ok(_) => env.note("Kept as the default. `murmur defaults` changes or removes it."),
        Err(error @ CliError::Interrupted) => return Err(error),
        Err(error) => env.warn(&error.failure()),
    }
    Ok(())
}
