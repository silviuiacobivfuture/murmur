//! `murmur restore`: first what is in the backup and what it would do, then the yes.

use std::net::SocketAddr;

use murmur_core::Label;
use murmur_proto::{
    BackupAsk, BackupReply, Reply, RestoreHow, RestorePreview, Restored, Secret, StillThere,
};

use super::{ask_for, by_hand, piped, view};
use crate::{
    CliError, Env, args,
    commands::{
        Outcome, finish, login,
        password::typed,
        room::{address, choose_machine},
    },
    daemon::{Daemon, PASSWORD},
    prompt::Offer,
    text::clean,
};

const OF_BACKUP: &str = "Password of the backup: ";

pub async fn restore(env: &mut Env, args: args::Restore) -> Outcome {
    by_hand(env)?;
    let file = env.absolute(&args.file);
    let mut daemon = Daemon::connect(env).await?;
    let has_password = daemon.login_info().await?.has_password;
    // A script gives the password of murmur first, as for a backup.
    let mut own = match has_password && env.is_piped {
        true => Some(typed(env, PASSWORD)?),
        false => None,
    };
    let secret = match env.is_piped {
        true => piped(env)?,
        false => typed(env, OF_BACKUP)?,
    };
    env.busy("Reading the backup...");
    let ask = BackupAsk::Look {
        file: file.clone(),
        secret: secret.clone(),
    };
    let BackupReply::Preview(preview) = ask_for(env, &mut daemon, ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if !env.json {
        let text = view::preview(&env.look(), &preview);
        env.print(&text)?;
    }
    let lost: Vec<Label> = args
        .lost
        .iter()
        .map(|name| name.parse())
        .collect::<Result<_, _>>()?;
    let through = match through(env, &args, preview.there.as_ref())? {
        Way::Through(Some(address)) => Some(address),
        Way::Through(None) => find(env, &mut daemon, args.through.as_deref()).await?,
        Way::Alone => None,
    };
    let question = match through {
        Some(_) => "Log in there and bring back the settings of this backup?",
        None => "Bring this backup back? Its rooms go on here, on a machine with a new key.",
    };
    if has_password {
        env.note("murmur makes a backup of this machine first. It gets the same password.");
    }
    env.confirm(question, args.yes.yes)?;
    let taken = taken(&preview, through.is_some());
    let machine = choose_machine(env, args.machine.as_deref(), &taken).await?;
    if has_password && own.is_none() {
        own = Some(typed(env, PASSWORD)?);
    }
    let how = match through {
        Some(through) => RestoreHow::Through {
            through,
            password: of_others(env)?,
        },
        None => RestoreHow::Alone { lost },
    };
    env.busy("Bringing the backup back...");
    let ask = BackupAsk::Restore {
        file,
        secret,
        machine,
        how,
        password: own,
    };
    let reply = ask_for(env, &mut daemon, ask).await?;
    let BackupReply::Restored(restored) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    tell(env, restored, through.is_none());
    let done = match restored.rooms.is_empty() {
        true => "The backup is back. murmur opens its data again now.".to_owned(),
        false => format!(
            "The backup is back, with {}. murmur opens its data again now.",
            view::names(&restored.rooms)
        ),
    };
    finish(env, &Reply::Backup(reply.clone()), &done)
}

enum Way {
    /// `None`: its address is not known yet.
    Through(Option<SocketAddr>),
    Alone,
}

/// Another machine that answers has all that is newer, so it is the usual way.
fn through(
    env: &mut Env,
    args: &args::Restore,
    there: Option<&StillThere>,
) -> Result<Way, CliError> {
    if let Some(name) = &args.through {
        let known = there.filter(|there| there.machines.iter().any(|it| it.as_str() == name));
        let known = known.map(|there| there.address);
        return Ok(Way::Through(known.or_else(|| address(name, env.port))));
    }
    let Some(there) = there.filter(|_| args.lost.is_empty()) else {
        return Ok(Way::Alone);
    };
    let names = view::names(&there.machines);
    if !env.can_ask() {
        // The daemon refuses it, and says what to add.
        return Ok(Way::Alone);
    }
    let offers = [
        Offer::new(
            "Log in through them",
            "This machine gets the rooms from there, with all that is newer.",
        ),
        Offer::new(
            "They are lost",
            "Run the command again with `--lost` and the name of each of them.",
        ),
    ];
    let question = format!("Some of your machines answer: {names}. What do you want?");
    match env.choose(&question, &offers, "--through or --lost")? {
        0 => Ok(Way::Through(Some(there.address))),
        _ => Ok(Way::Alone),
    }
}

async fn find(
    env: &mut Env,
    daemon: &mut Daemon,
    name: Option<&str>,
) -> Result<Option<SocketAddr>, CliError> {
    match login::find(env, daemon, name).await? {
        Some(way) => Ok(Some(way.address)),
        None => Err(CliError::Usage {
            message: format!(
                "no machine of yours answers as {}",
                clean(name.unwrap_or("-"))
            ),
            fix: "check that murmur runs there, or give its tailnet address with `--through`"
                .into(),
        }),
    }
}

/// Names that a machine of the Human has already.
fn taken(preview: &RestorePreview, is_through: bool) -> Vec<Label> {
    let there = preview.there.as_ref().filter(|_| is_through);
    there.map_or_else(Vec::new, |there| there.machines.clone())
}

fn of_others(env: &mut Env) -> Result<Secret, CliError> {
    match env.is_piped {
        true => piped(env),
        false => typed(env, "Murmur password of your other machines: "),
    }
}

fn tell(env: &mut Env, restored: &Restored, is_alone: bool) {
    if let Some(before) = &restored.before {
        env.note(&format!(
            "The state from before is in {}.",
            before.display()
        ));
    }
    if !restored.waiting.is_empty() {
        env.note(&format!(
            "{} comes once one of its machines is on. `murmur join` shows the rooms.",
            view::names(&restored.waiting)
        ));
    }
    if !restored.invite.is_empty() {
        env.note(&format!(
            "{} belongs to somebody else. Ask them for a new invitation.",
            view::names(&restored.invite)
        ));
    }
    for agent in &restored.no_folder {
        env.note(&format!(
            "The agent {} stays away: {} is not on this computer. Open its project here, then \
             run `/murmur` in Claude Code.",
            clean(agent.name.as_str()),
            clean(&agent.folder)
        ));
    }
    if let Some(still) = &restored.still {
        env.note(&format!(
            "{still} is still one of your machines. If it is gone, run `murmur machines lost \
             {still}`."
        ));
    }
    if is_alone {
        env.note(
            "The murmur password is the one from the time of the backup. If you changed it since \
             then because a machine was lost, run `murmur password` now.",
        );
    }
}
