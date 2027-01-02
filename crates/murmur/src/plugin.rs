//! `murmur plugin`: adds murmur to Claude Code, or takes it out.

use std::path::PathBuf;

use clap::{ArgMatches, Command};
use murmur_agent::InstalledClaude;
use murmur_cli::exit;
use murmur_proto::Failure;

use crate::{Outcome, moving_on};

pub fn command() -> Command {
    Command::new("plugin")
        .about("Add murmur to Claude Code, or take it out")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("install").about("Install or update the Claude Code plugin"))
        .subcommand(Command::new("remove").about("Remove the Claude Code plugin"))
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let done = if matches.subcommand_name() == Some("install") {
        tokio::task::block_in_place(install)?
    } else {
        murmur_agent::uninstall_plugin(&InstalledClaude).map_err(|error| error.failure())?;
        "Removed from Claude Code."
    };
    println!("{done}");
    Ok(exit::OK)
}

pub(crate) fn folder() -> PathBuf {
    murmur_cli::data_folder().join("plugin")
}

/// An older murmur runs this at the end of an update, so it is noted as the step that it is.
pub(crate) fn install() -> Result<&'static str, Failure> {
    let mut turn = moving_on::Turn::begin()?;
    let done = update()?;
    moving_on::steps::note_plugin(&mut turn)?;
    Ok(done)
}

pub(crate) fn update() -> Result<&'static str, Failure> {
    let folder = folder();
    let program = std::env::current_exe().unwrap_or_else(|_| "murmur".into());
    murmur_agent::install_plugin(&InstalledClaude, &folder, &program)
        .map_err(|error| error.failure())?;
    Ok("Installed. Start a new Claude Code session and run /murmur in it.")
}
