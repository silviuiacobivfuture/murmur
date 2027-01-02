//! `murmur machines lost`: one step for a machine that was stolen or is gone.

use murmur_core::Label;
use murmur_proto::{BackupAsk, BackupReply};

use super::{ask_for, by_hand, view};
use crate::{
    CliError, Env,
    commands::{Outcome, password},
    daemon::{Daemon, PASSWORD},
};

pub async fn lost(env: &mut Env, daemon: &mut Daemon, machine: Label, yes: bool) -> Outcome {
    by_hand(env)?;
    let ask = BackupAsk::LookLost {
        machine: machine.clone(),
    };
    let BackupReply::Lost(found) = ask_for(env, daemon, ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if !env.json {
        let text = view::lost(&env.look(), &found);
        env.print(&text)?;
    }
    env.confirm(&format!("Is {machine} lost? This cannot be undone."), yes)?;
    let typed = password::typed(env, PASSWORD)?;
    let ask = BackupAsk::Lost {
        machine: machine.clone(),
        password: typed.clone(),
    };
    let BackupReply::Removed { missed } = ask_for(env, daemon, ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    password::after_removal(env, daemon, &missed).await?;
    let done = format!("{machine} is out of all your rooms and machines.");
    password::change_after(env, daemon, typed, done).await
}
