//! `murmur config`: this machine's own settings.

use std::{fs, path::PathBuf};

use clap::{Arg, ArgMatches, Command};
use murmur_cli::exit;
use murmur_desktop::{hotkeys::Hotkeys, notify::CursorMode};
use murmur_proto::Failure;
use serde::{Deserialize, Serialize};

use crate::Outcome;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cursor: CursorMode,
    pub hotkeys: Hotkeys,
}

fn path() -> PathBuf {
    murmur_cli::data_folder().join("settings.json")
}

impl Settings {
    /// The defaults stand in for a file that is missing or damaged.
    pub fn load() -> Self {
        Self::read().unwrap_or_default()
    }

    /// Fails on a damaged file, so that a change cannot wipe other settings.
    pub fn read() -> Result<Self, Failure> {
        match fs::read(path()) {
            Ok(json) => serde_json::from_slice(&json).map_err(|error| failed(&error.into())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(failed(&error)),
        }
    }

    pub fn save(&self) -> Result<(), Failure> {
        let write = || {
            let folder = murmur_cli::data_folder();
            fs::create_dir_all(&folder)?;
            // Private to the user, and replaced completely or not at all.
            let mut file = tempfile::NamedTempFile::new_in(&folder)?;
            serde_json::to_writer_pretty(&mut file, self)?;
            file.persist(path()).map_err(|error| error.error)?;
            Ok(())
        };
        write().map_err(|error| failed(&error))
    }
}

fn failed(error: &std::io::Error) -> Failure {
    Failure {
        code: "config.file".into(),
        message: format!("{} could not be used", path().display()),
        why: error.to_string(),
        fix: "check its permissions, or delete it to return to the defaults".into(),
    }
}

pub fn command() -> Command {
    Command::new("config")
        .about("Show or change this machine's own settings")
        .subcommand(
            Command::new("set")
                .about("Change a setting")
                .arg(
                    Arg::new("name")
                        .required(true)
                        .value_parser(["cursor"])
                        .help("cursor: what the badge beside the pointer shows"),
                )
                .arg(
                    Arg::new("value")
                        .required(true)
                        .value_parser(["off", "files", "clips", "all"]),
                ),
        )
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let mut settings = Settings::read()?;
    if let Some((_, set)) = matches.subcommand() {
        settings.cursor = match set.get_one::<String>("value").map(String::as_str) {
            Some("off") => CursorMode::Off,
            Some("files") => CursorMode::Files,
            Some("clips") => CursorMode::Clips,
            _ => CursorMode::All,
        };
        settings.save()?;
        println!("Saved. It applies from the next event on.");
        return Ok(exit::OK);
    }
    let json = serde_json::to_string_pretty(&settings).unwrap_or_default();
    if matches!(matches.try_get_one::<bool>("json"), Ok(Some(true))) {
        println!("{json}");
    } else {
        let cursor = format!("{:?}", settings.cursor).to_lowercase();
        println!("cursor  {cursor}\n\nHotkeys: murmur hotkeys");
    }
    Ok(exit::OK)
}
