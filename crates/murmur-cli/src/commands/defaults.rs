//! `murmur defaults`: the password and the PIN that new rooms on this machine can
//! take. Both are typed by a person at a terminal, and never shown.

use murmur_client::ClientError;
use murmur_proto::{DefaultsAsk, Reply, Request, Secret};

use super::{Outcome, finish, pin};
use crate::{CliError, Env, args::Defaults, daemon::Daemon, error::exit, prompt::Rule};

/// Which of them are set.
#[derive(Debug, Clone, Copy, Default)]
pub struct Set {
    pub password: bool,
    pub pin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Password,
    Pin,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Pin => "PIN",
        }
    }

    pub fn ask(self, new: Option<Secret>, current: Option<Secret>) -> Request {
        Request::Defaults(match self {
            Self::Password => DefaultsAsk::Password { new, current },
            Self::Pin => DefaultsAsk::Pin { new, current },
        })
    }
}

pub async fn run(env: &mut Env, command: Option<Defaults>) -> Outcome {
    match command.unwrap_or(Defaults::Show) {
        Defaults::Show => show(env).await,
        Defaults::Password { clear } => change(env, Kind::Password, clear).await,
        Defaults::Pin { clear } => change(env, Kind::Pin, clear).await,
    }
}

pub async fn get(env: &mut Env, daemon: &mut Daemon) -> Result<Set, CliError> {
    let ask = Request::Defaults(DefaultsAsk::Show);
    match daemon.request(env, &ask).await? {
        Reply::Defaults { password, pin } => Ok(Set { password, pin }),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn show(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let set = get(env, &mut daemon).await?;
    if env.json {
        env.print_json(&serde_json::json!({ "password": set.password, "pin": set.pin }))?;
        return Ok(exit::OK);
    }
    let word = |is_set| if is_set { "set" } else { "not set" };
    let text = format!(
        "Default password: {}\nDefault PIN: {}\n\nNew rooms on this machine can take them, so \
         that you do not type them each time. Nobody can read them again, not even you. Rooms \
         that are there already stay as they are.\n{}",
        word(set.password),
        word(set.pin),
        env.look().hint(
            "`murmur defaults password` and `murmur defaults pin` set or change one, and \
             `--clear` removes it."
        )
    );
    env.print(&text)?;
    Ok(exit::OK)
}

async fn change(env: &mut Env, kind: Kind, clear: bool) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let set = get(env, &mut daemon).await?;
    let is_set = match kind {
        Kind::Password => set.password,
        Kind::Pin => set.pin,
    };
    let word = kind.word();
    if clear && !is_set {
        return finish(
            env,
            &Reply::Done,
            &format!("There is no default {word}, so nothing changes."),
        );
    }
    // Another machine takes the password of the room instead of the one of now.
    let current = match is_set && env.on.is_none() {
        true => Some(typed(
            env,
            &format!("Current default {word}: "),
            Rule::Known,
        )?),
        false => None,
    };
    if clear {
        let reply = daemon.perform(env, &kind.ask(None, current)).await?;
        let done = format!("The default {word} is removed. Your rooms keep theirs.");
        return finish(env, &reply, &done);
    }
    let least = match kind {
        Kind::Password => {
            env.note(
                "New rooms can take this password. It needs at least 10 characters. Keep it \
                 somewhere safe: you type it on each machine that joins, and murmur cannot show \
                 it again.",
            );
            10
        }
        Kind::Pin => pin::LEAST,
    };
    let first = format!("New default {word}: ");
    let again = format!("Repeat the default {word}: ");
    let mut left = pin::TRIES;
    let reply = loop {
        left -= 1;
        let new = pin::twice(env, (&first, &again), Rule::New(least))?;
        let ask = kind.ask(Some(new), current.clone());
        match daemon.perform(env, &ask).await {
            Err(CliError::Client(ClientError::Refused(failure)))
                if is_too_short(&failure.code) && left > 0 =>
            {
                env.warn(&failure);
            }
            reply => break reply?,
        }
    };
    let done = format!("The default {word} is set. Rooms that are there already keep theirs.");
    finish(env, &reply, &done)
}

pub fn is_too_short(code: &str) -> bool {
    matches!(code, "pair.password_too_short" | "pin.too_short")
}

fn typed(env: &mut Env, prompt: &str, rule: Rule) -> Result<Secret, CliError> {
    env.pin_that(prompt, rule)?
        .ok_or_else(|| crate::refused::Refused::ByHand.into())
}
