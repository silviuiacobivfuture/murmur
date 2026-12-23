//! `murmur storage`.

use murmur_proto::{Limits, Reply, Request, Storage as Used};

use super::{Outcome, finish};
use crate::{
    CliError, Env,
    args::{Keep, Storage},
    daemon::Daemon,
    error::exit,
    look::Look,
    text::{bytes, count},
};

pub async fn run(env: &mut Env, command: Option<Storage>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let Reply::Storage(used) = daemon.request(env, &Request::Storage).await? else {
        return Err(CliError::UnexpectedReply);
    };
    match command.unwrap_or(Storage::Show) {
        Storage::Show if env.json => env.print_json(&used)?,
        Storage::Show => env.print(&view(&env.look(), &used))?,
        Storage::Keep(keep) => return change(env, &mut daemon, used.limits, keep).await,
    }
    Ok(exit::OK)
}

async fn change(env: &mut Env, daemon: &mut Daemon, old: Limits, keep: Keep) -> Outcome {
    let limits = Limits {
        messages: keep.messages.map_or(old.messages, |new| new.0),
        clips: keep.clips.map_or(old.clips, |new| new.0),
        ..old
    };
    if is_less(limits.messages, old.messages) || is_less(limits.clips, old.clips) {
        env.confirm(
            "Delete older history on this machine beyond the new limits?",
            keep.yes.yes,
        )?;
    }
    daemon.perform(env, &Request::SetLimits { limits }).await?;
    let done = format!("This machine now keeps {}.", kept(&limits));
    finish(env, &Reply::Done, &done)
}

/// `None` is no limit, so it is more than any number.
fn is_less(new: Option<u32>, old: Option<u32>) -> bool {
    new.is_some_and(|new| old.is_none_or(|old| new < old))
}

fn kept(limits: &Limits) -> String {
    let newest = |limit: Option<u32>, what: &str| match limit {
        Some(limit) => format!("the newest {limit} {what}"),
        None => format!("all {what}"),
    };
    format!(
        "{} per agent and {}",
        newest(limits.messages, "messages"),
        newest(limits.clips, "clips")
    )
}

fn view(look: &Look, used: &Used) -> String {
    let entries = count(
        usize::try_from(used.kept).unwrap_or(usize::MAX),
        "message or clip",
        "messages and clips",
    );
    let total = used.limits.bytes.map_or(String::new(), |limit| {
        format!(", and at most {} in total", bytes(limit))
    });
    format!(
        "History    {entries}, {}\nKeeps      {}{total}\nDisk       {} free of {}\n\n{}",
        bytes(used.bytes),
        kept(&used.limits),
        bytes(used.disk_free),
        bytes(used.disk_total),
        look.hint(
            "The last 8 days and open messages are always kept. Change the limits with \
             `murmur storage keep --messages <count> --clips <count>`."
        ),
    )
}
