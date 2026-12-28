//! `murmur pin`: makes the Human's own actions need something only they know.

use murmur_client::ClientError;
use murmur_proto::{Reply, Request, Secret};

use super::{NO_SESSION, Outcome, finish};
use crate::{CliError, Env, args::Pin, daemon::Daemon, prompt::Rule};

/// Honest about its limit, so that nobody relies on it too much.
pub const PURPOSE: &str = "A PIN stops agents that can run commands from simply acting as you, \
    for example by approving their own messages.\nIt is not complete protection: a program \
    running as your user can still read murmur's files.";

/// Sets the first PIN of a session.
pub async fn choose_first(env: &mut Env, daemon: &mut Daemon) -> Result<(), CliError> {
    choose(env, daemon, Rule::New(LEAST), |new| set(None, new)).await
}

/// The daemon decides. This only tells while somebody types.
const LEAST: usize = 4;
const TRIES: usize = 3;

pub async fn run(env: &mut Env, command: Pin) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.session.is_none() {
        return finish(env, &Reply::Done, NO_SESSION);
    }
    match (command, status.pin_set) {
        (Pin::Set, true) => Err(CliError::PinAlreadySet),
        (Pin::Change | Pin::Remove | Pin::Reset, false) => Err(CliError::PinNotSet),
        (Pin::Set, false) => {
            choose(env, &mut daemon, Rule::New(LEAST), |new| set(None, new)).await?;
            let done = "The PIN is set for the whole session. murmur asks for it before you \
                        send, approve or change who may do what.";
            finish(env, &Reply::Done, done)
        }
        (Pin::Change, true) => {
            let current = ask(env, "Current PIN: ")?;
            choose(env, &mut daemon, Rule::New(LEAST), |new| {
                set(Some(current.clone()), new)
            })
            .await?;
            finish(
                env,
                &Reply::Done,
                "The PIN is changed for the whole session.",
            )
        }
        (Pin::Remove, true) => {
            let current = Some(ask(env, "Current PIN: ")?);
            let request = Request::SetPin { current, new: None };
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

/// The session password stands in for the forgotten PIN. Like the PIN, it is
/// taken only from a person at a terminal.
async fn reset(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    env.note("The session password replaces the forgotten PIN here.");
    let password = ask(env, "Session password: ")?;
    if password.0.is_empty() {
        return Err(CliError::PasswordMissing);
    }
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
    let done = "The PIN is reset for the whole session.";
    finish(env, &reply, done)
}

fn set(current: Option<Secret>, new: Secret) -> Request {
    let new = Some(new);
    Request::SetPin { current, new }
}

fn ask(env: &mut Env, prompt: &str) -> Result<Secret, CliError> {
    env.pin(prompt)?.ok_or(CliError::PinNeedsTerminal)
}

/// Asks for a new PIN twice and makes the request that sets it.
async fn choose(
    env: &mut Env,
    daemon: &mut Daemon,
    rule: Rule<'_>,
    request: impl Fn(Secret) -> Request,
) -> Result<(), CliError> {
    for left in (0..TRIES).rev() {
        let mut pin = |prompt: &str, rule: Rule| {
            let pin = env.pin_that(prompt, rule)?;
            pin.ok_or(CliError::PinNeedsTerminal)
        };
        let new = pin("New PIN: ", rule)?;
        if pin("Repeat the PIN: ", Rule::Again(&new.0))? != new {
            env.note("The PINs are different. Please try again.");
            continue;
        }
        match daemon.perform(env, &request(new)).await {
            Err(CliError::Client(ClientError::Refused(failure)))
                if failure.code == "pin.too_short" && left > 0 =>
            {
                env.warn(&failure);
            }
            result => return result.map(|_| ()),
        }
    }
    Err(CliError::PinMismatch)
}
