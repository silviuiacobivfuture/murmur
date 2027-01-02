//! The `murmur` command line: a thin client of the daemon.
//!
//! The binary calls `run` with its arguments and the commands it adds itself.

mod args;
mod ask;
mod check;
mod commands;
mod daemon;
mod docs;
mod editor;
mod env;
mod error;
mod explain;
mod help;
mod ids;
mod interrupt;
mod json;
mod look;
mod meant;
mod prompt;
mod refused;
mod service;
mod table;
mod talk;
mod text;

use std::{ffi::OsString, future::Future, pin::Pin};

use clap::{ArgMatches, CommandFactory, FromArgMatches, error::ErrorKind};
use murmur_proto::{Failure, Reply, Request, Status};

pub use ask::Ask;
pub use check::{Check, Claude, Desktop, Facts, Firewall, Host, Hotkeys, Level, Port, judge};
pub use commands::{
    Extras, Program, afar, lead_on,
    settings::{get as settings, view as settings_view, windows as windows_word},
    there::{set as set_on, told},
};
pub use env::{Env, TYPED_IN, data_folder};
pub use error::{CliError, exit};
pub use explain::{Explanation, all as explanations, explained, find as explanation};
pub use look::{Look, Tone};
pub use meant::distance;
pub use prompt::{Input, Offer, Screen};
pub use service::{Manager, Ran, Service, System, Tools, launch_agent, logon_task, systemd_unit};
pub use talk::Talk;

type Run = Box<dyn FnOnce(ArgMatches) -> Pin<Box<dyn Future<Output = u8>>>>;

/// A command that the binary provides, such as `murmur daemon`.
pub struct Extra {
    command: clap::Command,
    run: Run,
}

impl Extra {
    /// `run` receives the command's own arguments and returns the exit code.
    pub fn new<F, T>(command: clap::Command, run: F) -> Self
    where
        F: FnOnce(ArgMatches) -> T + 'static,
        T: Future<Output = u8> + 'static,
    {
        Self {
            command,
            run: Box::new(|matches| Box::pin(run(matches))),
        }
    }

    pub fn name(&self) -> &str {
        self.command.get_name()
    }
}

/// Runs one command and returns the process's exit code. `args` starts with
/// the program's name.
pub async fn run(args: impl IntoIterator<Item = OsString>, extras: Vec<Extra>) -> u8 {
    run_with(args, extras, &mut Env::real()).await
}

/// As `run`, with a chosen environment.
pub async fn run_with(
    args: impl IntoIterator<Item = OsString>,
    extras: Vec<Extra>,
    env: &mut Env,
) -> u8 {
    let args: Vec<OsString> = args.into_iter().collect();
    let options = args.iter().take_while(|arg| *arg != "--");
    for option in options {
        env.json |= option == "--json";
        env.is_piped |= option == env::PASSWORD_STDIN;
    }

    // A script, or a person who cannot be asked, gets the help as always.
    if args.len() == 1 && env.can_ask() && env.width.is_some() && !env.inside_claude {
        let result = commands::begin(env).await;
        return ended(env, result).await;
    }
    let mut command = whole();
    for extra in &extras {
        command = command.subcommand(extra.command.clone());
    }
    let secret = handles_secrets(&args);
    let matches = match help::grouped(command).try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error) => return stopped(env, &error, secret),
    };
    if let Some((name, inner)) = matches.subcommand()
        && let Some(extra) = extras.into_iter().find(|e| e.command.get_name() == name)
    {
        if inner.get_one::<String>("in_room").is_some() && name != "ui" {
            let error = CliError::Usage {
                message: format!("`murmur {name}` is not about a single room"),
                fix: "leave out --room".into(),
            };
            env.report(&error);
            return exit::USAGE;
        }
        return (extra.run)(inner.clone()).await;
    }
    let result = match args::Cli::from_arg_matches(&matches) {
        Ok(cli) => {
            env.room = cli.in_room;
            commands::run(cli.command, env).await
        }
        Err(error) => return stopped(env, &error, secret),
    };
    ended(env, result).await
}

async fn ended(env: &mut Env, result: Result<u8, CliError>) -> u8 {
    match result {
        Ok(code) => code,
        Err(error) => {
            let error = meant::explain(env, error).await;
            env.report(&error);
            error.exit_code()
        }
    }
}

/// Whether a stray argument may be a password or PIN.
fn handles_secrets(args: &[OsString]) -> bool {
    let command = args.iter().skip(1).find_map(|arg| {
        let arg = arg.to_str()?;
        (!arg.starts_with('-')).then_some(arg)
    });
    // The values of a server can be keys.
    if command == Some("agents") && args.iter().any(|arg| arg == "mcp") {
        return true;
    }
    matches!(
        command,
        Some(
            "setup"
                | "join"
                | "login"
                | "password"
                | "room"
                | "defaults"
                | "pin"
                | "invite"
                | "accept"
                | "plane"
        )
    )
}

/// Asks machines to update, all of them if none is named, and returns the exit
/// code.
pub async fn update_machines(env: &mut Env, machines: Vec<String>) -> u8 {
    let result = commands::update_machines(env, &machines).await;
    result.unwrap_or_else(|error| {
        env.report(&error);
        error.exit_code()
    })
}

/// Refuses what an agent must not decide, for commands outside this crate.
pub fn not_for_agents(env: &Env) -> Result<(), Failure> {
    if env.inside_claude {
        return Err(Failure::from(&refused::Refused::ByHand));
    }
    Ok(())
}

/// Answers the question about a new version.
pub async fn answer_update(env: &mut Env, answer: murmur_proto::UpdateAnswer) -> u8 {
    let result = commands::answer_update(env, answer).await;
    result.unwrap_or_else(|error| {
        env.report(&error);
        error.exit_code()
    })
}

/// What the daemon reports, for commands outside this crate.
pub async fn status(env: &Env) -> Result<Status, Failure> {
    let status = async { daemon::Daemon::connect(env).await?.status().await };
    status.await.map_err(|error| Failure::from(&error))
}

/// Asks the daemon as the Human, who types the PIN if there is one.
pub async fn ask(env: &mut Env, request: &Request) -> Result<Reply, Failure> {
    let reply = async {
        let mut daemon = daemon::Daemon::connect(env).await?;
        daemon.request(env, request).await
    };
    reply.await.map_err(|error: CliError| match error {
        // With the code of the daemon.
        CliError::Client(error) => error.failure(),
        error => Failure::from(&error),
    })
}

/// All commands. To put them together takes more stack than a thread of a test has, so it
/// gets one of its own.
fn whole() -> clap::Command {
    let build = std::thread::Builder::new().stack_size(8 << 20);
    let built = build.spawn(args::Cli::command).map(|work| work.join());
    match built {
        Ok(Ok(command)) => command,
        _ => args::Cli::command(),
    }
}

/// Whether a line makes sense, without running it. For the examples in the
/// documentation.
pub fn check(line: &[String]) -> Result<(), String> {
    let result = whole().try_get_matches_from(line);
    result.map(|_| ()).map_err(|error| error.to_string())
}

/// The names of the commands here.
pub fn commands() -> Vec<String> {
    let command = whole();
    let names = command.get_subcommands().map(clap::Command::get_name);
    names.map(String::from).collect()
}

/// Handles help and version requests, and arguments that make no sense.
fn stopped(env: &mut Env, error: &clap::Error, secret: bool) -> u8 {
    let styled = error.render();
    match error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            let text = if env.out_color {
                styled.ansi().to_string()
            } else {
                styled.to_string()
            };
            match env.print(&text) {
                Ok(()) => exit::OK,
                Err(error) => error.exit_code(),
            }
        }
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand if !env.json => {
            let text = if env.err_color {
                styled.ansi().to_string()
            } else {
                styled.to_string()
            };
            env.note(&text);
            exit::USAGE
        }
        _ => {
            env.report(&help::usage_error(error, secret));
            exit::USAGE
        }
    }
}
