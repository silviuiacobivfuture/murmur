//! `murmur config`: this machine's own settings.

use std::{fs, path::PathBuf};

use clap::{Arg, ArgMatches, Command};
use murmur_cli::{Env, exit};
use murmur_core::Popups;
use murmur_desktop::{hotkeys::Hotkeys, notify::CursorMode};
use murmur_proto::{Failure, Request, UpdateAsk};
use serde::{Deserialize, Serialize};

use crate::Outcome;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cursor: CursorMode,
    pub hotkeys: Hotkeys,
    /// Whether murmur itself waits for the hotkeys, where the desktop does not.
    pub listen: bool,
    /// The terminal for the windows of new agents. Without one, murmur finds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
}

pub(crate) fn path() -> PathBuf {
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

const UNKNOWN: &str = "unknown, the daemon does not answer";
/// Experimental.
const SENDING: &str = "fast-sending";
const CHECK: &str = "update-check";
const TERMINAL: &str = "terminal";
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

async fn set_sending(value: &str) -> Outcome {
    let enabled = match value {
        "on" => true,
        "off" => false,
        _ => return Err(wrong(SENDING, value, "on or off")),
    };
    murmur_cli::ask(&mut Env::real(), &Request::SetFastSending { enabled }).await?;
    println!("Saved. {}", murmur_proto::FAST_SENDING);
    Ok(exit::OK)
}

async fn set_check(value: &str) -> Outcome {
    let enabled = match value {
        "on" => true,
        "off" => false,
        _ => return Err(wrong(CHECK, value, "on or off")),
    };
    let look = Request::Updates(UpdateAsk::Look { enabled });
    murmur_cli::ask(&mut Env::real(), &look).await?;
    println!(
        "Saved. {}",
        match enabled {
            true => {
                "This machine looks once a day for a new version, and asks you before anything is \
                 installed. It sends nothing about you."
            }
            false => "This machine does not look for new versions any more. The others may.",
        }
    );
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
                        .value_parser(["cursor", "notifications", SENDING, CHECK, TERMINAL])
                        .help(
                            "cursor: what the badge beside the pointer shows (off, files, clips, \
                             all). notifications: simple, buttons or off. fast-sending \
                             (experimental): on or off. update-check: on or off, whether this \
                             machine looks for a new murmur once a day. terminal: the program for the \
                             windows of new agents, such as kitty, or auto",
                        ),
                )
                .arg(
                    Arg::new("value")
                        .required(true)
                        .help("one of those named above"),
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
        if word("name") == SENDING {
            return set_sending(value).await;
        }
        if word("name") == CHECK {
            return set_check(value).await;
        }
        if word("name") == TERMINAL {
            settings.terminal = Some(value.trim())
                .filter(|value| !matches!(*value, "" | "auto"))
                .map(String::from);
            settings.save()?;
            println!("Saved. New agents on this machine get a window of it.");
            return Ok(exit::OK);
        }
        settings.cursor = value.parse().map_err(|_| wrong("cursor", value, CURSOR))?;
        settings.save()?;
        println!("Saved. It applies from the next event on.");
        return Ok(exit::OK);
    }
    // The daemon keeps this one, and may not be running.
    let status = murmur_cli::status(&Env::real()).await.ok();
    let fast = status.as_ref().map(|status| status.fast_sending);
    let looks = status.as_ref().map(|status| !status.update_check_off);
    let popups = status.map(|status| status.popups);
    if matches!(matches.try_get_one::<bool>("json"), Ok(Some(true))) {
        let mut json = serde_json::to_value(&settings).unwrap_or_default();
        if let Some(settings) = json.as_object_mut() {
            settings.insert("notifications".into(), serde_json::json!(popups));
            settings.insert("fast_sending".into(), serde_json::json!(fast));
            settings.insert("update_check".into(), serde_json::json!(looks));
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&json).unwrap_or_default()
        );
    } else {
        let cursor = format!("{:?}", settings.cursor).to_lowercase();
        let shown = popups.map_or(UNKNOWN, Popups::as_str);
        let word = |on| match on {
            Some(true) => "on",
            Some(false) => "off",
            None => UNKNOWN,
        };
        let (fast, looks) = (word(fast), word(looks));
        let terminal = settings.terminal.as_deref().unwrap_or("auto");
        println!(
            "cursor         {cursor}\nnotifications  {shown}\nfast-sending   {fast} (experimental)\nupdate-check   {looks}\nterminal       {terminal}\n\nHotkeys: murmur hotkeys"
        );
    }
    Ok(exit::OK)
}
