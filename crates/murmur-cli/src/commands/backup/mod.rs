//! `murmur backup`, `murmur restore`, and `murmur machines lost`.

mod lost;
mod restore;
mod view;

use murmur_proto::{AutoBackup, BackupAsk, BackupReply, BackupState, Reply, Request, Secret};

pub use self::{lost::lost, restore::restore};
use super::{Outcome, finish, password::typed, pin};
use crate::{
    CliError, Env,
    args::{AutoArgs, Backup, Backups, Switch},
    daemon::{Daemon, PASSWORD},
    error::exit,
    prompt::Rule,
    refused::Refused,
};

/// The daemon decides. This only tells while somebody types.
const LEAST: usize = 10;
const NEW: (&str, &str) = ("New password for the backup: ", "Repeat the password: ");
const RULES: &str = "The backup gets a password of its own, with at least 10 characters. Without \
                     it nobody can open the backup, and you cannot either. Keep it where you find \
                     it when this computer is gone.";

pub async fn run(env: &mut Env, args: Backup) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    match args.command {
        Some(Backups::List) => show(env, &mut daemon).await,
        Some(Backups::Auto(AutoArgs { on: None, .. })) => show(env, &mut daemon).await,
        Some(Backups::Auto(args)) => auto(env, &mut daemon, args).await,
        None => {
            let file = args.file.map(|file| env.absolute(&file));
            let password = typed(env, PASSWORD)?;
            let secret = new(env)?;
            env.busy("Making the backup...");
            let ask = BackupAsk::Make {
                file,
                secret,
                files: args.files,
                password,
            };
            let reply = ask_for(env, &mut daemon, ask).await?;
            let BackupReply::Made(made) = &reply else {
                return Err(CliError::UnexpectedReply);
            };
            let text = view::made(made);
            finish(env, &Reply::Backup(reply.clone()), &text)
        }
    }
}

/// An agent can never do this, so it need not ask for anything first.
fn by_hand(env: &Env) -> Result<(), CliError> {
    match env.inside_claude {
        true => Err(Refused::ByHand.into()),
        false => Ok(()),
    }
}

async fn ask_for(
    env: &mut Env,
    daemon: &mut Daemon,
    ask: BackupAsk,
) -> Result<BackupReply, CliError> {
    match daemon.request(env, &Request::Backup(ask)).await? {
        Reply::Backup(reply) => Ok(reply),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn state(env: &mut Env, daemon: &mut Daemon) -> Result<BackupState, CliError> {
    match ask_for(env, daemon, BackupAsk::Show).await? {
        BackupReply::State(state) => Ok(state),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn show(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let state = state(env, daemon).await?;
    if env.json {
        env.print_json(&state)?;
        return Ok(exit::OK);
    }
    let text = view::state(&env.look(), &state);
    env.print(&text)?;
    if let Some(problem) = &state.problem {
        env.warn(problem);
    }
    Ok(exit::OK)
}

/// A password that somebody chooses now.
fn new(env: &mut Env) -> Result<Secret, CliError> {
    if env.is_piped {
        return piped(env);
    }
    env.note(RULES);
    pin::twice(env, NEW, Rule::New(LEAST))
}

fn piped(env: &mut Env) -> Result<Secret, CliError> {
    let secret = env.piped_line()?;
    match secret.0.is_empty() {
        true => Err(CliError::PasswordMissing),
        false => Ok(secret),
    }
}

async fn auto(env: &mut Env, daemon: &mut Daemon, args: AutoArgs) -> Outcome {
    let before = state(env, daemon).await?;
    let is_on = |switch: Option<Switch>, before: bool| {
        switch.map_or(before, |switch| matches!(switch, Switch::On))
    };
    let folder = match args.folder {
        Some(folder) if folder.as_os_str() == "usual" => None,
        Some(folder) => Some(env.absolute(&folder)),
        None => before.auto.folder,
    };
    let settings = AutoBackup {
        on: is_on(args.on, before.auto.on),
        folder,
        copies: is_on(args.copies, before.auto.copies),
        files: is_on(args.files, before.auto.files),
    };
    let password = typed(env, PASSWORD)?;
    let secret = match settings.on && (args.new_password || !before.has_secret) {
        true => Some(new(env)?),
        false => None,
    };
    let is_on = settings.on;
    let ask = BackupAsk::Auto {
        settings,
        secret,
        password,
    };
    let reply = ask_for(env, daemon, ask).await?;
    let BackupReply::State(state) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    let text = match is_on {
        true => format!(
            "murmur makes a backup each day, in {}. `murmur backup list` shows them.",
            state.folder.display()
        ),
        false => "murmur makes no backups by itself any more. Those that are there stay.".into(),
    };
    finish(env, &Reply::Backup(reply.clone()), &text)
}
