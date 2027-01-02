//! `murmur password`: the one password of the Human, and what to do if it is forgotten or
//! a machine is lost.

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{LoginAsk, LoginInfo, LoginReply, PlaneAsk, Reply, Request, Secret, Status};

use super::{Outcome, finish, pin};
use crate::{
    CliError, Env,
    args::Password,
    check::Check,
    daemon::{Daemon, PASSWORD},
    look::{Look, Tone},
    prompt::Rule,
    text::clean,
};

/// The daemon decides. This only tells while somebody types.
const LEAST: usize = 10;
const NEW: (&str, &str) = ("New murmur password: ", "Repeat the password: ");
const RULES: &str = "It needs at least 10 characters. Several unrelated words work well. Keep it \
                     somewhere safe: murmur cannot show it again.";

pub async fn run(env: &mut Env, command: Option<Password>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command.unwrap_or(Password::Change) {
        Password::Change => {
            let done = match change(env, &mut daemon, None).await? {
                true => {
                    "The password is changed for all your machines. One that is off now gets it \
                     once it is on again."
                }
                false => "You have a murmur password now, and you are logged in here.",
            };
            finish(env, &Reply::Done, done)
        }
        Password::Forgot => forgot(env, &mut daemon).await,
        Password::Stop => {
            let ask = Request::Login(LoginAsk::Stop);
            daemon.request(env, &ask).await?;
            let done =
                "No new password waits any more. The one of now stays, on all your machines.";
            finish(env, &Reply::Done, done)
        }
    }
}

/// Returns whether there was one before. `current` if it was typed already.
async fn change(
    env: &mut Env,
    daemon: &mut Daemon,
    mut current: Option<Secret>,
) -> Result<bool, CliError> {
    let had_one = daemon.login_info().await?.has_password;
    if !had_one {
        env.concept(
            "Your murmur password",
            "it is for you, and the same on all your machines. You type it once in each terminal \
             after the computer starts, and when a new machine becomes yours. A room can have a \
             PIN besides.",
        );
    } else if current.is_none() {
        current = Some(typed(env, "Current murmur password: ")?);
    }
    let mut left = pin::TRIES;
    loop {
        left -= 1;
        let password = new(env)?;
        let request = Request::ChangePassword {
            password: password.clone(),
            current: current.clone(),
        };
        match daemon.perform(env, &request).await {
            Err(CliError::Client(ClientError::Refused(failure)))
                if is_weak(&failure.code) && left > 0 && !env.is_piped =>
            {
                env.warn(&failure);
            }
            Ok(_) if !had_one => {
                daemon.chosen(env, &password).await?;
                return Ok(false);
            }
            result => return result.map(|_| had_one),
        }
    }
}

/// Whether another one can be typed at once.
pub fn is_weak(code: &str) -> bool {
    matches!(code, "pair.password_too_short" | "password.common")
}

/// The one of now, or an error if nobody can type it.
pub fn typed(env: &mut Env, prompt: &str) -> Result<Secret, CliError> {
    let typed = env.human_password(prompt)?;
    let typed = typed.ok_or(CliError::PasswordNeedsTerminal)?;
    match typed.0.is_empty() {
        true => Err(CliError::PasswordMissing),
        false => Ok(typed),
    }
}

fn new(env: &mut Env) -> Result<Secret, CliError> {
    if env.is_piped {
        let new = env.piped_line()?;
        return match new.0.is_empty() {
            true => Err(CliError::PasswordMissing),
            false => Ok(new),
        };
    }
    env.note(RULES);
    pin::twice(env, NEW, Rule::New(LEAST))
}

/// The way of 24 hours.
async fn forgot(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    env.note(
        "You can choose another password without the one of now. It counts after 24 hours, and all \
         your machines show that it waits. Until then you can stop it on each of them. So nobody \
         who sits here for a minute can take murmur from you.",
    );
    let new = new(env)?;
    let reply = daemon
        .request(env, &Request::Login(LoginAsk::Forgot { new }))
        .await?;
    let at = daemon.login_info().await?.forgotten;
    let at = at.iter().map(|one| one.counts_at).max();
    let at = at.map_or(String::new(), |at| format!(" ({})", env.look().time(at)));
    let done = format!(
        "The new password counts in 24 hours{at}. Leave murmur running until then, on this \
         machine at least. `murmur password stop` stops it, if you remember the old one."
    );
    finish(env, &reply_done(reply), &done)
}

fn reply_done(reply: Reply) -> Reply {
    match reply {
        Reply::Login(_) => Reply::Done,
        reply => reply,
    }
}

/// `murmur machines remove X --everywhere`: for one that is lost, sold or stolen.
pub async fn remove_machine(
    env: &mut Env,
    daemon: &mut Daemon,
    (machine, stolen): (Label, bool),
    yes: bool,
) -> Outcome {
    if !yes {
        env.note(&format!(
            "{machine} leaves every room, and is not one of your machines any more. It keeps what \
             it already received."
        ));
    }
    env.confirm(&format!("Remove {machine} everywhere?"), yes)?;
    let password = typed(env, PASSWORD)?;
    let ask = LoginAsk::Remove {
        machine: machine.clone(),
        password: password.clone(),
    };
    let Reply::Login(LoginReply::Removed { missed }) =
        daemon.request(env, &Request::Login(ask)).await?
    else {
        return Err(CliError::UnexpectedReply);
    };
    after_removal(env, daemon, &missed).await?;
    let done = format!("Removed {machine} from all your machines and rooms.");
    if stolen {
        return change_after(env, daemon, password, done).await;
    }
    let done = done + " If somebody else may have it, also run `murmur password`.";
    finish(env, &Reply::Done, &done)
}

/// Somebody else has a machine, so they can guess the password of now. A script has no
/// other one to give.
pub async fn change_after(
    env: &mut Env,
    daemon: &mut Daemon,
    password: Secret,
    done: String,
) -> Outcome {
    env.note(
        "Now change your password. Somebody who has that machine can try to guess the one of \
         now, without limits.",
    );
    change(env, daemon, Some(password)).await?;
    finish(
        env,
        &Reply::Done,
        &(done + " Your password is changed too."),
    )
}

/// What is left to do by hand.
pub async fn after_removal(
    env: &mut Env,
    daemon: &mut Daemon,
    missed: &[Label],
) -> Result<(), CliError> {
    for room in missed {
        env.note(&format!(
            "In the room {room} there is a machine of yours that murmur does not know. It can be \
             the one that you removed, with another name. Look with `murmur machines --room \
             {room}`, and remove it with `murmur machines remove <name> --room {room}`."
        ));
    }
    // Nobody can take a key back that was on it.
    let ask = Request::Plane(PlaneAsk::Accounts);
    if let Ok(Reply::PlaneAccounts { accounts }) = daemon.request(env, &ask).await {
        for one in accounts {
            if let Some(problem) = one.problem {
                env.warn(&problem);
                env.note(&format!(
                    "`murmur plane key {}` gives it the new one.",
                    one.name
                ));
            }
        }
    }
    Ok(())
}

/// What the Human should know about it without asking, above the status.
pub fn news(look: &Look, status: &Status) -> String {
    let lines = status.login.iter().flat_map(|info| problems(look, info));
    lines
        .map(|(_, found, fix)| {
            let text = format!("{found}. {fix}");
            format!("{}\n\n", look.commands(Tone::Warn, &text))
        })
        .collect()
}

/// The code, what is so, and what to do.
fn problems(look: &Look, info: &LoginInfo) -> Vec<(&'static str, String, String)> {
    let mut all = Vec::new();
    for one in &info.forgotten {
        all.push((
            "password.already_waits",
            format!(
                "On {}, somebody chose a new murmur password. It counts from {}",
                clean(one.machine.as_str()),
                look.time(one.counts_at)
            ),
            "If that was not you, run `murmur password stop`.".into(),
        ));
    }
    if info.is_behind {
        all.push((
            "password.behind",
            "Your murmur password changed while this machine was off".into(),
            "Run `murmur login` here with the one from before the change.".into(),
        ));
    }
    for machine in &info.others {
        all.push((
            "login.other_password",
            format!("{machine} has another murmur password than this machine"),
            "`murmur explain login.other_password` says how both get the same one.".into(),
        ));
    }
    if let Some(one) = &info.guessed {
        all.push((
            "password.guessed",
            format!(
                "Somebody tries passwords on {}. The last wrong one came from {} at {}",
                clean(one.machine.as_str()),
                one.from,
                look.time(one.at)
            ),
            "`murmur explain password.guessed` says what to do.".into(),
        ));
    }
    all
}

/// For `murmur doctor`.
pub fn check(look: &Look, status: &Status) -> Vec<Check> {
    const NAME: &str = "Password";
    let Some(info) = &status.login else {
        return Vec::new();
    };
    let mut all: Vec<_> = problems(look, info)
        .into_iter()
        .map(|(code, found, fix)| {
            Check::warning(
                NAME,
                code,
                found,
                "not every machine takes your password",
                fix,
            )
        })
        .collect();
    if all.is_empty() {
        all.push(Check::ok(
            NAME,
            false,
            match (info.has_password, info.logged_in) {
                (false, _) => "none yet; `murmur password` sets one",
                (true, true) => "set, and you are logged in here",
                (true, false) => "set; murmur asks for it here once you change something",
            },
        ));
    }
    all
}
