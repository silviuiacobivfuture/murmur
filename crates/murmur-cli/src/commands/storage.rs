//! `murmur storage`.

use murmur_proto::{FileLimits, Limits, Reply, Request, Storage as Used};

use super::{Outcome, finish, there};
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
        Storage::Keep(keep) => return change(env, &mut daemon, &used, keep).await,
    }
    Ok(exit::OK)
}

async fn change(env: &mut Env, daemon: &mut Daemon, used: &Used, keep: Keep) -> Outcome {
    let old = used.limits;
    let files = FileLimits {
        space: keep.files.unwrap_or(used.files.space),
        automatic: keep.largest.unwrap_or(used.files.automatic),
    };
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
    if files.space < used.files.space {
        env.confirm(
            "Delete older files from other machines beyond the new limit?",
            keep.yes.yes,
        )?;
    }
    if limits != old {
        let request = Request::SetLimits { limits };
        let reply = daemon.perform(env, &request).await?;
        if matches!(reply, Reply::ChangeWaits { .. }) {
            return finish(env, &reply, "");
        }
    }
    if files != used.files {
        let request = Request::SetFileLimits { limits: files };
        daemon.perform(env, &request).await?;
    }
    let done = format!(
        "{} now keeps {}, and {} of files from other machines. {}.",
        there::Place::of(env),
        kept(&limits),
        bytes(files.space),
        arrives(&files)
    );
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

fn arrives(files: &FileLimits) -> String {
    match files.automatic {
        0 => "Files come only when you ask for them".into(),
        most => format!("Files up to {} come by themselves", bytes(most)),
    }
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
        "History    {entries}, {}\nKeeps      {}{total}\nFiles      {} of {} from other machines\n           {}\nDisk       {} free of {}\n\n{}",
        bytes(used.bytes),
        kept(&used.limits),
        bytes(used.received),
        bytes(used.files.space),
        arrives(&used.files),
        bytes(used.disk_free),
        bytes(used.disk_total),
        look.hint(
            "The last 8 days and open messages are always kept. Change the limits with \
             `murmur storage keep --messages <count> --clips <count> --files <size> --largest <size>`."
        ),
    )
}
