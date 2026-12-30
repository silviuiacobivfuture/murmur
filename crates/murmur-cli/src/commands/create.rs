//! A new room, and what protects it: its password, and a PIN if the Human wants one.
//! `murmur defaults` keeps one of each, so that nobody types them for every room.

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{FirstPin, Request, Secret};

use super::{
    defaults::{self, Kind, Set, is_too_short},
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

/// `None` as password is the default one of this machine.
type Chosen = (Option<Secret>, FirstPin);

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
    let mut password = password(env, entry, protection, set)?;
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
        if !is_too_short(&failure.code) || left == 0 || entry.password_stdin {
            return Err(error);
        }
        env.warn(failure);
        match failure.code.as_str() {
            "pin.too_short" => pin = FirstPin::New(pin::new(env)?),
            _ => password = Some(env.new_password(false)?),
        }
    }
    env.finished(match pin {
        FirstPin::None => "The room has no PIN. `murmur pin set` sets one later.",
        FirstPin::Default | FirstPin::New(_) => "The PIN is set for the whole room.",
    });
    if entry.password_stdin || !offers {
        return Ok(());
    }
    keep(env, daemon, set, (password, pin)).await
}

/// What a flag asks for has to be there, before anything is typed.
fn check(protection: &Protection, set: Set) -> Result<(), CliError> {
    let missing = |word: &str, command: &str| CliError::Usage {
        message: format!("this machine has no default {word}"),
        fix: format!("set one with `murmur defaults {command}`"),
    };
    if protection.default_password && !set.password {
        return Err(missing("password", "password"));
    }
    if protection.default_pin && !set.pin {
        return Err(missing("PIN", "pin"));
    }
    Ok(())
}

fn password(
    env: &mut Env,
    entry: &Entry,
    protection: &Protection,
    set: Set,
) -> Result<Option<Secret>, CliError> {
    if protection.default_password {
        return Ok(None);
    }
    if entry.password_stdin {
        return env.new_password(true).map(Some);
    }
    if !env.can_ask() {
        return Err(CliError::NeedsInput {
            what: "the room password",
            flag: "--default-password, or --password-stdin and pipe it in",
        });
    }
    env.concept(
        "Password",
        "it lets a machine into the room as yours. You type it once on each machine that joins, \
         so keep it somewhere safe: murmur cannot show it again.",
    );
    if set.password {
        env.weigh(
            &["The default password is one less to remember, for all rooms that take it."],
            &["Whoever learns it can join every one of these rooms."],
            "the default, unless other people get to know the password of this room.",
        );
        let offers = [
            Offer::new("Your default password", "You set it with `murmur defaults`"),
            Offer::new("Another password", "Only for this room"),
        ];
        if env.choose(
            "Which password does the room get?",
            &offers,
            "--default-password",
        )? == 0
        {
            return Ok(None);
        }
    }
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

/// Offers to keep what was typed. The room is there, so a problem is only shown.
async fn keep(
    env: &mut Env,
    daemon: &mut Daemon,
    set: Set,
    (password, pin): Chosen,
) -> Result<(), CliError> {
    let password = password.filter(|_| !set.password);
    let pin = match pin {
        FirstPin::New(pin) if !set.pin => Some(pin),
        FirstPin::None | FirstPin::Default | FirstPin::New(_) => None,
    };
    let what = match (&password, &pin) {
        (Some(_), Some(_)) => "this password and this PIN",
        (Some(_), None) => "this password",
        (None, Some(_)) => "this PIN",
        (None, None) => return Ok(()),
    };
    let question = format!("Keep {what} as the default for new rooms on this machine?");
    if !env.can_ask() || !env.agree(&question, false, "`murmur defaults`")? {
        return Ok(());
    }
    let new = [(Kind::Password, password), (Kind::Pin, pin)];
    for (kind, new) in new {
        let Some(new) = new else { continue };
        match daemon.perform(env, &kind.ask(Some(new), None)).await {
            Ok(_) => {}
            Err(error @ CliError::Interrupted) => return Err(error),
            Err(error) => {
                env.warn(&error.failure());
                return Ok(());
            }
        }
    }
    env.note("Kept as the default. `murmur defaults` changes or removes it.");
    Ok(())
}
