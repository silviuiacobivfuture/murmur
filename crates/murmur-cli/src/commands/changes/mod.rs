//! Changes that only the Human can allow. Whoever sits at a terminal sees what one
//! does and says yes there. For everybody else, such as an agent or a script, it
//! waits. Nothing here says yes without a person.

mod card;
mod facts;

use murmur_client::ClientError;
use murmur_proto::{
    Author, ChangeAsk, ChangeInfo, Failure, NamedChange, Outcome as Effect, Refused, Reply,
    Request, Sender, Status,
};

pub use card::{card, title};
pub use facts::{effects, facts, finisher};

use super::{Outcome, finish};
use crate::{CliError, Env, args::Asker, daemon::Daemon, ids::short};

/// The reason is not proven, unlike what follows from a change.
pub const CARE: &str =
    "An agent could have written the reason. If you do not want the change yourself, say no.";

/// The same error as the daemon has for it.
pub fn refused(error: &Refused) -> CliError {
    CliError::Client(ClientError::Refused(Failure::from(error)))
}

pub fn code(error: &CliError) -> &str {
    match error {
        CliError::Client(ClientError::Refused(failure)) => &failure.code,
        _ => "",
    }
}

/// Whether the Human types here, as far as anybody can tell.
pub fn is_by_hand(env: &Env) -> bool {
    !env.inside_claude && env.can_ask()
}

/// Before everything that only the Human decides.
pub fn by_hand(env: &Env) -> Result<(), CliError> {
    if is_by_hand(env) {
        return Ok(());
    }
    // Nothing waits here that could be answered elsewhere, as the daemon's says.
    Err(CliError::Client(ClientError::Refused(Failure {
        fix: "run it yourself in a terminal, outside Claude Code and without --json, or use the \
              window or the page"
            .into(),
        ..Failure::from(&Refused::ChangeByHand)
    })))
}

/// Makes a change after the Human's yes, or leaves it waiting for one.
pub async fn propose(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    change: NamedChange,
    asker: &Asker,
    done: &str,
) -> Outcome {
    let reply = make(env, daemon, status, change, asker).await;
    ended(env, reply, done)
}

/// Asking for what is there already is no mistake.
pub fn ended(env: &mut Env, reply: Result<Reply, CliError>, done: &str) -> Outcome {
    match reply {
        Err(error) if code(&error) == "change.nothing" => {
            finish(env, &Reply::Done, "That is how it is already.")
        }
        reply => finish(env, &reply?, done),
    }
}

/// As `propose`, for commands that make several. `ChangeWaits` if it waits.
pub async fn make(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    change: NamedChange,
    asker: &Asker,
) -> Result<Reply, CliError> {
    let from = asker.sender()?;
    let ask = Request::Change(ChangeAsk::Ask {
        from: from.clone(),
        change: change.clone(),
        why: asker.why.clone().unwrap_or_default(),
    });
    if from != Sender::User || !is_by_hand(env) {
        return daemon.perform(env, &ask).await;
    }
    let preview = Request::Change(ChangeAsk::Preview {
        change: change.clone(),
    });
    let Reply::Outcome(mut effect) = daemon.request(env, &preview).await? else {
        return Err(CliError::UnexpectedReply);
    };
    show(env, status, &change, &effect);
    let has_password = status.login.as_ref().is_some_and(|it| it.has_password);
    if effect.loosens && !status.pin_set && !has_password {
        return Err(refused(&Refused::ChangeNeedsPin));
    }
    env.confirm_with("Change this?", false)?;
    // Before anything is written, so that a wrong PIN leaves nothing behind.
    daemon.unlock(env, status).await?;
    let mut waits = match daemon.perform(env, &ask).await? {
        Reply::ChangeWaits { change } => change,
        reply => return Ok(reply),
    };
    loop {
        let now = waits.outcome.clone().filter(|now| now.seen != effect.seen);
        if let Some(now) = now {
            env.note(AGAIN);
            show(env, status, &change, &now);
            if !env.agree("Change this?", false, "a terminal")? {
                let no = answer(&waits, false, String::new());
                daemon.perform(env, &no).await?;
                return Err(CliError::Declined);
            }
            effect = now;
            waits.outcome = Some(effect.clone());
        }
        match say(env, daemon, &waits).await {
            Err(error) if code(&error) == OUTDATED => waits = again(daemon, &waits, error).await?,
            reply => return reply,
        }
    }
}

const OUTDATED: &str = "change.outdated";
const AGAIN: &str = "Something changed since you looked. This is what would happen now.";

fn show(env: &mut Env, status: &Status, change: &NamedChange, effect: &Effect) {
    let look = env.err_look();
    let text = effects(
        &look,
        &facts(Some(&look), change, Some(status)),
        Some(effect),
    );
    env.note(&text);
}

/// The same request with what it does now, or `error` if it does not wait any more.
async fn again(
    daemon: &mut Daemon,
    waits: &ChangeInfo,
    error: CliError,
) -> Result<ChangeInfo, CliError> {
    let mut all = daemon.status().await?.changes.into_iter();
    all.find(|one| one.id == waits.id).ok_or(error)
}

/// The Human's yes, for the outcome that they saw.
async fn say(env: &mut Env, daemon: &mut Daemon, info: &ChangeInfo) -> Result<Reply, CliError> {
    daemon
        .perform(env, &answer(info, true, String::new()))
        .await
}

/// `note` is for the agent that asked, with a no.
pub fn answer(info: &ChangeInfo, allow: bool, note: String) -> Request {
    let seen = info.outcome.as_ref().filter(|_| allow);
    Request::Change(ChangeAsk::Answer {
        id: info.id,
        allow,
        seen: seen.map_or(String::new(), |outcome| outcome.seen.clone()),
        note,
    })
}

/// Says yes to a request that waits, after the Human saw what it does.
pub async fn accept(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    mut info: ChangeInfo,
) -> Outcome {
    by_hand(env)?;
    let id = short(info.id);
    loop {
        let look = env.err_look();
        env.note(&card(&look, &info, Some(status), &id));
        if let Some(blocked) = info.blocked {
            return Err(CliError::Client(ClientError::Refused(blocked)));
        }
        if !info.why.trim().is_empty() {
            env.note(CARE);
        }
        let is_typed = matches!(info.change, Some(murmur_proto::Change::Typed { .. }));
        let question = if is_typed {
            "Allow this?"
        } else {
            "Change this?"
        };
        env.confirm_with(question, false)?;
        match say(env, daemon, &info).await {
            Err(error) if code(&error) == OUTDATED => {
                info = again(daemon, &info, error).await?;
                env.note(AGAIN);
            }
            reply if is_typed => {
                return finish(env, &reply?, "Allowed. murmur does it now.");
            }
            reply => {
                let what = info
                    .change
                    .as_ref()
                    .map(|change| facts(Some(&look), change, Some(status)));
                let what = what.map_or(String::new(), |facts| format!(" {}.", facts.line()));
                return finish(env, &reply?, &format!("Changed.{what}"));
            }
        }
    }
}

/// Whether an agent gets what the Human says about a no.
pub fn is_heard(info: &ChangeInfo) -> bool {
    let is_typed = matches!(info.change, Some(murmur_proto::Change::Typed { .. }));
    matches!(info.by, Author::Agent(_)) && !is_typed
}

pub async fn deny(
    env: &mut Env,
    daemon: &mut Daemon,
    info: &ChangeInfo,
    why: Option<String>,
) -> Outcome {
    by_hand(env)?;
    let note = why.unwrap_or_default();
    let has_note = !note.trim().is_empty();
    if has_note && !is_heard(info) {
        return Err(CliError::Usage {
            message: "no agent asked for this, so nobody gets your reason".into(),
            fix: format!("run `murmur requests deny {}`", short(info.id)),
        });
    }
    let reply = daemon.perform(env, &answer(info, false, note)).await?;
    let said = match has_note {
        true => "Refused. Nothing changed. The agent gets your reason.",
        false => "Refused. Nothing changed.",
    };
    finish(env, &reply, said)
}
