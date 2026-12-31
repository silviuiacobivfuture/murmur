//! One function per command. Each returns the exit code.

pub mod afar;
mod agents;
mod approvals;
mod background;
mod changes;
mod clip;
mod concepts;
mod contexts;
mod create;
mod defaults;
mod doctor;
mod files;
mod fix;
mod gauges;
mod guide;
mod history;
mod humans;
mod keys;
mod leading;
mod live;
mod login;
mod look;
mod machines;
mod members;
mod messages;
mod nets;
mod network;
mod overview;
mod password;
mod permits;
mod pin;
mod plane;
mod policy;
mod questions;
mod requests;
mod roles;
mod room;
mod rooms;
mod router;
mod send;
mod service;
pub(crate) mod settings;
mod setup;
mod ssh;
mod starting;
mod status;
mod storage;
mod subagents;
mod tasks;
mod templates;
pub(crate) mod there;
mod versions;
mod watch;
mod watch_log;
mod web;
mod welcome;
mod yes;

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
pub use welcome::{Extras, join_command, last_page};

const NO_ROOM: &str = "This machine is not in a room yet. Run `murmur setup` to create \
                          or join one.";

pub async fn run(command: args::Command, env: &mut Env) -> Outcome {
    use args::Command;
    match command {
        Command::Setup(args) => setup::run(env, args).await,
        Command::Login(args) => login::run(env, args).await,
        Command::Logout(args) => login::out(env, args.everywhere).await,
        Command::Password { command } => password::run(env, command).await,
        Command::Join(args) => room::join(env, args).await,
        Command::Leave(args) => {
            there::set(env, args.on.on).await?;
            room::leave(env, args.yes.yes).await
        }
        Command::Room { command } => rooms::run(env, command).await,
        Command::Context { command } => contexts::run(env, command).await,
        Command::Defaults { on, command } => {
            there::set(env, on.on).await?;
            defaults::run(env, command).await
        }
        Command::Invite(args) => humans::invite(env, args).await,
        Command::Accept(args) => {
            there::set(env, args.on.on.clone()).await?;
            humans::accept(env, args).await
        }
        Command::Humans { command } => humans::run(env, command).await,
        Command::Status { live: true } => watch::run(env).await,
        Command::Status { live: false } => status::run(env).await,
        Command::Concepts => concepts::run(env).await,
        Command::Agents { command } => agents::run(env, command).await,
        Command::Lead(args) => leading::run(env, args).await,
        Command::Send(args) => send::run(env, args).await,
        Command::Tell(args) => router::tell(env, args).await,
        Command::Router { when, on } => {
            there::set(env, on.on).await?;
            router::run(env, when).await
        }
        Command::Inbox(args) => history::inbox(env, args).await,
        Command::History(args) => history::run(env, args).await,
        Command::Clip { command } => clip::run(env, command).await,
        Command::Files { command } => files::run(env, command).await,
        Command::Transfers => files::transfers(env).await,
        Command::Approvals { command } => approvals::run(env, command).await,
        Command::Questions { command } => questions::run(env, command).await,
        Command::Requests { command } => requests::run(env, command).await,
        Command::Main(args) => roles::main(env, args).await,
        Command::Policy { command } => policy::run(env, command).await,
        Command::Tasks { command } => tasks::run(env, command).await,
        Command::Plane { command } => plane::run(env, command).await,
        Command::Machines { command } => machines::run(env, command).await,
        Command::Ssh(args) => ssh::run(env, args).await,
        Command::Net { on, command } => {
            there::set(env, on.on).await?;
            nets::run(env, command).await
        }
        Command::Pin(command) => pin::run(env, command).await,
        Command::Web { command } => web::run(env, command).await,
        Command::Watch => watch::run(env).await,
        Command::Storage { on, command } => {
            there::set(env, on.on).await?;
            storage::run(env, command).await
        }
        Command::Service { command } => service::run(env, command).await,
        Command::Fix(args) => fix::run(env, args).await,
        Command::Doctor(args) => doctor::run(env, args).await,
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
