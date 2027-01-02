//! One function per command. Each returns the exit code.

pub mod afar;
mod agents;
mod approvals;
mod around;
mod background;
mod backup;
mod changes;
mod clip;
mod concepts;
mod contexts;
mod create;
mod defaults;
mod doctor;
mod drive;
mod files;
mod fix;
mod gauges;
mod guide;
mod history;
mod humans;
mod keys;
mod leading;
mod limits;
mod live;
mod login;
mod logs;
mod look;
mod machines;
mod members;
mod memory;
mod messages;
mod moved;
mod nets;
mod network;
mod notifications;
mod on_screen;
mod overview;
mod password;
mod permits;
mod person;
mod pin;
mod plane;
mod policy;
mod questions;
mod reach;
mod requests;
mod rewrite;
mod room;
mod rooms;
mod router;
mod send;
mod servers;
mod service;
pub(crate) mod settings;
mod setup;
mod setup_log;
mod sounds;
mod ssh;
mod starting;
mod status;
mod storage;
mod subagents;
mod tasks;
mod templates;
pub(crate) mod there;
mod usage;
mod used;
mod versions;
mod watch;
mod watch_log;
mod web;
mod welcome;
mod who_did_what;
mod yes;

use std::pin::Pin;

use murmur_core::Label;
use murmur_proto::{Change, Reply, Request, Status};

use crate::{
    CliError, Env, args,
    daemon::Daemon,
    docs,
    error::exit,
    explain,
    look::{State, Tone},
};

type Outcome = Result<u8, CliError>;

pub use guide::lead as lead_on;
pub use machines::update as update_machines;
pub use status::begin;
pub use versions::answer as answer_update;
use welcome::join_command;
pub use welcome::{Extras, Program};

const NO_ROOM: &str = "This machine is not in a room yet. Run `murmur setup` to create \
                          or join one.";

/// Starts what a command does in a frame of its own. Otherwise that of `run` has room for all
/// of them, which was half of the stack that a thread has.
#[inline(never)]
fn apart<T>(start: impl FnOnce() -> T) -> Pin<Box<T>> {
    Box::pin(start())
}

pub async fn run(command: args::Command, env: &mut Env) -> Outcome {
    use args::Command;
    match command {
        Command::Setup(args) => apart(move || setup::run(env, args)).await,
        Command::Login(args) => apart(move || login::run(env, args)).await,
        Command::Logout(args) => apart(move || login::out(env, args.everywhere)).await,
        Command::Password { command } => apart(move || password::run(env, command)).await,
        Command::Join(args) => apart(move || room::join(env, args)).await,
        Command::Leave(args) => {
            there::set(env, args.on.on).await?;
            apart(move || room::leave(env, args.yes.yes)).await
        }
        Command::Room { command } => apart(move || rooms::run(env, command)).await,
        Command::Context { command } => apart(move || contexts::run(env, command)).await,
        Command::Defaults { on, command } => {
            there::set(env, on.on).await?;
            apart(move || defaults::run(env, command)).await
        }
        Command::Invite(args) => apart(move || humans::invite(env, args)).await,
        Command::Accept(args) => {
            there::set(env, args.on.on.clone()).await?;
            apart(move || humans::accept(env, args)).await
        }
        Command::Around(args) => apart(move || around::run(env, args)).await,
        Command::Person { command } => apart(move || person::run(env, command)).await,
        Command::Humans { command } => apart(move || humans::run(env, command)).await,
        Command::Status { live: true } => apart(move || watch::run(env)).await,
        Command::Status { live: false } => apart(move || status::run(env)).await,
        Command::Concepts => apart(move || concepts::run(env)).await,
        Command::Agents { command } => apart(move || agents::run(env, command)).await,
        Command::Lead(args) => apart(move || leading::run(env, args)).await,
        Command::Send(args) => apart(move || send::run(env, args)).await,
        Command::Messages { command } => apart(move || rewrite::run(env, command)).await,
        Command::Tell(args) => apart(move || router::tell(env, args)).await,
        Command::Router(args) => {
            there::set(env, args.on.on.clone()).await?;
            apart(move || router::run(env, args)).await
        }
        Command::Inbox(args) => apart(move || history::inbox(env, args)).await,
        Command::History(args) => apart(move || history::run(env, args)).await,
        Command::Clip { command } => apart(move || clip::run(env, command)).await,
        Command::Files { command } => apart(move || files::run(env, command)).await,
        Command::Backup(args) => apart(move || backup::run(env, args)).await,
        Command::Restore(args) => apart(move || backup::restore(env, args)).await,
        Command::Logs(args) => apart(move || logs::run(env, args)).await,
        Command::Reach => apart(move || reach::reach(env)).await,
        Command::Why { machine } => apart(move || reach::why(env, machine)).await,
        Command::Transfers => apart(move || files::transfers(env)).await,
        Command::Approvals { command } => apart(move || approvals::run(env, command)).await,
        Command::Questions { command } => apart(move || questions::run(env, command)).await,
        Command::Requests { command } => apart(move || requests::run(env, command)).await,
        Command::Main { rest } => Err(web::no_main(&rest)),
        Command::Policy { command } => apart(move || policy::run(env, command)).await,
        Command::Limit { command } => apart(move || limits::run(env, command)).await,
        Command::Used => apart(move || used::run(env)).await,
        Command::Tasks { command } => apart(move || tasks::run(env, command)).await,
        Command::Plane { command } => apart(move || plane::run(env, command)).await,
        Command::Machines { command } => apart(move || machines::run(env, command)).await,
        Command::Ssh(args) => apart(move || ssh::run(env, args)).await,
        Command::Net { on, command } => {
            there::set(env, on.on).await?;
            apart(move || nets::run(env, command)).await
        }
        Command::Pin(command) => apart(move || pin::run(env, command)).await,
        Command::Web { command } => apart(move || web::run(env, command)).await,
        Command::Watch => apart(move || watch::run(env)).await,
        Command::Storage { on, command } => {
            there::set(env, on.on).await?;
            apart(move || storage::run(env, command)).await
        }
        Command::Sounds { on, command } => {
            there::set(env, on.on).await?;
            sounds::run(env, command).await
        }
        Command::Notifications {
            on_screen: Some(what),
            ..
        } => on_screen::run(env, what).await,
        Command::Notifications { what, popup, .. } => {
            notifications::run(env, what.zip(popup)).await
        }
        Command::Service { command } => apart(move || service::run(env, command)).await,
        Command::Fix(args) => apart(move || fix::run(env, args)).await,
        Command::Doctor(args) => apart(move || doctor::run(env, args)).await,
        Command::Docs { topic } => docs::run(env, topic.as_deref()),
        Command::Explain { code } => explain::run(env, code.as_deref()),
    }
}

/// Performs a request that has nothing to report but success.
async fn perform(env: &mut Env, request: &Request, done: &str) -> Outcome {
    let reply = Daemon::connect(env).await?.perform(env, request).await?;
    finish(env, &reply, done)
}

const WAITS: &str = "Nothing has changed yet. This waits for the Human, who sees it in \
                     murmur's window, on the page and on the phone. Do not ask again.";

fn finish(env: &mut Env, reply: &Reply, done: &str) -> Outcome {
    if env.json {
        env.print_json(reply)?;
    } else if let Reply::Control(reply) = reply {
        let text = there::told(env, reply);
        env.print(&text)?;
    } else if let Reply::ChangeWaits { change } = reply {
        let look = env.look();
        let blocked = change.blocked.as_ref();
        let text = match blocked {
            _ if let Some(Change::Typed { command, .. }) = &change.change => format!(
                "Not done yet. This waits for your yes for one hour: {command}\nAllow it in \
                 murmur's window, on the page, on your phone, or in a terminal with `murmur \
                 requests accept {}`.",
                crate::ids::short(change.id)
            ),
            Some(failure) => format!("{WAITS} {failure}"),
            None => WAITS.into(),
        };
        env.print(&look.commands(Tone::Plain, &text))?;
    } else {
        let line = success(env, done);
        env.print(&line)?;
    }
    Ok(exit::OK)
}

fn success(env: &Env, text: &str) -> String {
    let look = env.look();
    let text = look.commands(Tone::Plain, text);
    format!("{} {text}", look.paint(Tone::Good, "✓"))
}

/// What to add when a change concerns a machine that cannot hear it yet.
fn when_back(status: &Status, machine: &Label) -> String {
    let away = status
        .machines
        .iter()
        .any(|other| other.name == *machine && !other.online && !other.is_this);
    if away {
        format!(" {machine} is offline, so this takes effect there when it returns.")
    } else {
        String::new()
    }
}

fn show_state(env: &Env, (symbol, word, tone): State) -> String {
    env.look().paint(tone, &format!("{symbol} {word}"))
}
