//! `murmur config`: this machine's own settings.

use std::{fs, path::PathBuf};

use clap::{Arg, ArgMatches, Command};
use murmur_cli::{Env, exit};
use murmur_core::Popups;
use murmur_desktop::{hotkeys::Hotkeys, notify::CursorMode};
use murmur_proto::{Failure, Request};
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

const CURSOR: &str = "off, files, clips or all";

fn wrong(name: &str, value: &str, values: &str) -> Failure {
    Failure {
        code: "config.value".into(),
        message: format!("{value:?} is not a value for {name}"),
        why: format!("the values are {values}"),
        fix: format!("run `murmur config set {name} <value>` with one of them"),
    }
}

async fn set_popups(value: &str) -> Outcome {
    let found = Popups::ALL.into_iter().find(|mode| mode.as_str() == value);
    let popups = found.ok_or_else(|| wrong("notifications", value, "simple, buttons or off"))?;
    murmur_cli::ask(&mut Env::real(), &Request::SetPopups { popups }).await?;
    println!("Saved. {}", popups.about());
    Ok(exit::OK)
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
                        .value_parser(["cursor", "notifications"])
                        .help(
                            "cursor: what the badge beside the pointer shows (off, files, clips, \
                             all). notifications: simple, buttons or off",
                        ),
                )
                .arg(
                    Arg::new("value")
                        .required(true)
                        .value_parser(["off", "files", "clips", "all", "simple", "buttons"]),
                ),
        )
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let mut settings = Settings::read()?;
    if let Some((_, set)) = matches.subcommand() {
        let word = |name| set.get_one::<String>(name).map_or("", String::as_str);
        let value = word("value");
        if word("name") == "notifications" {
            return set_popups(value).await;
        }
        settings.cursor = value.parse().map_err(|_| wrong("cursor", value, CURSOR))?;
        settings.save()?;
        println!("Saved. It applies from the next event on.");
        return Ok(exit::OK);
    }
    // The daemon keeps this one, and may not be running.
    let status = murmur_cli::status(&Env::real()).await.ok();
    let popups = status.map(|status| status.popups);
    if matches!(matches.try_get_one::<bool>("json"), Ok(Some(true))) {
        let mut json = serde_json::to_value(&settings).unwrap_or_default();
        if let Some(settings) = json.as_object_mut() {
            settings.insert("notifications".into(), serde_json::json!(popups));
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&json).unwrap_or_default()
        );
    } else {
        let cursor = format!("{:?}", settings.cursor).to_lowercase();
        let shown = popups.map_or("unknown, the daemon does not answer", Popups::as_str);
        println!("cursor         {cursor}\nnotifications  {shown}\n\nHotkeys: murmur hotkeys");
    }
    Ok(exit::OK)
}
