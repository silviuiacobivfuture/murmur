//! `murmur pin`: makes the Human's own actions need something only they know.

use murmur_client::ClientError;
use murmur_proto::{Reply, Request, Secret, Status};

use super::{NO_ROOM, Outcome, finish};
use crate::{
    CliError, Env,
    args::Pin,
    daemon::{Daemon, PASSWORD},
    prompt::Rule,
};

/// Sets the first PIN of a room. `password` is that of murmur.
pub async fn choose_first(
    env: &mut Env,
    daemon: &mut Daemon,
    password: Option<Secret>,
) -> Result<(), CliError> {
    let first = |new| Request::SetPin {
        current: None,
        new: Some(new),
        password: password.clone(),
    };
    choose(env, daemon, Rule::New(LEAST), first).await
}

/// Asks for the murmur password, for the first PIN. Somebody who was only invited may have
/// none.
pub fn password_for_first(env: &mut Env, status: &Status) -> Result<Option<Secret>, CliError> {
    let has_password = status.login.as_ref().is_some_and(|it| it.has_password);
    if !has_password && status.rooms.iter().any(|one| one.is_shown && !one.is_own) {
        return Ok(None);
    }
    env.note(WHY_PASSWORD);
    super::password::typed(env, PASSWORD).map(Some)
}

const WHY_PASSWORD: &str =
    "The first PIN needs your murmur password, which shows that you set it and not a program.";

/// The daemon decides. This only tells while somebody types.
pub const LEAST: usize = 4;
pub const TRIES: usize = 3;

pub async fn run(env: &mut Env, command: Pin) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    match (command, status.pin_set) {
        (Pin::Set, true) => Err(CliError::PinAlreadySet),
        (Pin::Change | Pin::Remove | Pin::Reset, false) => Err(CliError::PinNotSet),
        (Pin::Set, false) => {
            let password = password_for_first(env, &status)?;
            choose_first(env, &mut daemon, password).await?;
            let done = "The PIN is set for the whole room. murmur asks for it before you \
                        send, approve or change who may do what.";
            finish(env, &Reply::Done, done)
        }
        (Pin::Change, true) => {
            let current = ask(env, "Current PIN: ")?;
            choose(env, &mut daemon, Rule::New(LEAST), |new| {
                set(Some(current.clone()), new)
            })
            .await?;
            finish(env, &Reply::Done, "The PIN is changed for the whole room.")
        }
        (Pin::Remove, true) => {
            let current = Some(ask(env, "Current PIN: ")?);
            let request = Request::SetPin {
                current,
                new: None,
                password: None,
            };
            let reply = daemon.perform(env, &request).await?;
            finish(
                env,
                &reply,
                "The PIN is removed. Commands no longer ask for it.",
            )
        }
        (Pin::Reset, true) => reset(env, &mut daemon).await,
    }
}

/// The murmur password stands in for the forgotten PIN.
async fn reset(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    env.note("Your murmur password replaces the forgotten PIN here.");
    let password = super::password::typed(env, PASSWORD)?;
    // Checked together with removing the PIN, so that a wrong password is
    // noticed before a new PIN is typed.
    let remove = Request::ResetPin {
        password: password.clone(),
        new: None,
    };
    let reply = daemon.perform(env, &remove).await?;
    env.note("The old PIN is removed. Press Enter twice to go without one.");
    let request = |new: Secret| Request::ResetPin {
        password: password.clone(),
        new: (!new.0.is_empty()).then_some(new),
    };
    choose(env, daemon, Rule::NewOrNone(LEAST), request).await?;
    let done = "The PIN is reset for the whole room.";
    finish(env, &reply, done)
}

fn set(current: Option<Secret>, new: Secret) -> Request {
    Request::SetPin {
        current,
        new: Some(new),
        password: None,
    }
}

fn ask(env: &mut Env, prompt: &str) -> Result<Secret, CliError> {
    env.pin(prompt)?.ok_or(CliError::PinNeedsTerminal)
}

/// Asks for something new twice, until both are the same.
pub fn twice(
    env: &mut Env,
    (first, again): (&str, &str),
    rule: Rule<'_>,
) -> Result<Secret, CliError> {
    for _ in 0..TRIES {
        let new = env.pin_that(first, rule)?;
        let new = new.ok_or(CliError::PinNeedsTerminal)?;
        let repeated = env.pin_that(again, Rule::Again(&new.0))?;
        if repeated.ok_or(CliError::PinNeedsTerminal)? == new {
            return Ok(new);
        }
        env.note("The two are different. Please try again.");
    }
    Err(CliError::PinMismatch)
}

/// A PIN for a room that is created now.
pub fn new(env: &mut Env) -> Result<Secret, CliError> {
    twice(env, PROMPTS, Rule::New(LEAST))
}

const PROMPTS: (&str, &str) = ("New PIN: ", "Repeat the PIN: ");

/// Asks for a new PIN and makes the request that sets it.
async fn choose(
    env: &mut Env,
    daemon: &mut Daemon,
    rule: Rule<'_>,
    request: impl Fn(Secret) -> Request,
) -> Result<(), CliError> {
    let mut left = TRIES;
    loop {
        left -= 1;
        let new = twice(env, PROMPTS, rule)?;
        match daemon.perform(env, &request(new)).await {
            Err(CliError::Client(ClientError::Refused(failure)))
                if failure.code == "pin.too_short" && left > 0 =>
            {
                env.warn(&failure);
            }
            result => return result.map(|_| ()),
        }
    }
}
