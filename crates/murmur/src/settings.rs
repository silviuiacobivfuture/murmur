//! `murmur config`: this machine's own settings.

use std::{fs, path::PathBuf};

use clap::{Arg, ArgMatches, Command};
use murmur_cli::{CliError, Env, exit};
use murmur_core::Popups;
use murmur_desktop::{hotkeys::Hotkeys, notify::CursorMode};
use murmur_proto::{
    DefaultsAsk, Failure, LocalAsk, Reply, Request, ScreenChange, ScreenSettings, UpdateAsk,
};
use serde::{Deserialize, Serialize};

use crate::{Outcome, failure};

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
    /// murmur's own boxes and the card with the files: whether, and where.
    pub screen: ScreenSettings,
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
const WINDOWS: &str = "agent-windows";
const PASTE: &str = "paste-at-cursor";
const STREAMS: &str = "stream-keys";
const CURSOR: &str = "off, files, clips or all";

fn wrong(name: &str, value: &str, values: &str) -> Failure {
    Failure {
        code: "config.value".into(),
        message: format!("{value:?} is not a value for {name}"),
        why: format!("the values are {values}"),
        fix: format!("run `murmur config set {name} <value>` with one of them"),
    }
}

/// `--on`, as other commands have it.
pub(crate) fn on_argument() -> Arg {
    Arg::new("on")
        .long("on")
        .global(true)
        .value_name("MACHINE")
        .help("Do it on this machine of yours instead of here")
}

/// The environment for another machine, or `None` for this one.
pub(crate) async fn on(matches: &ArgMatches) -> Result<Option<Env>, Failure> {
    let Some(on) = matches.get_one::<String>("on") else {
        return Ok(None);
    };
    let mut env = Env::real();
    env.json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    let set = murmur_cli::set_on(&mut env, Some(on.clone())).await;
    set.map_err(|error| Failure::from(&error))?;
    Ok(env.on.is_some().then_some(env))
}

pub(crate) fn not_there(what: &str) -> Failure {
    Failure::from(&CliError::Usage {
        message: format!("{what} works only on the machine itself"),
        fix: "leave out --on, or run it there".into(),
    })
}

pub(crate) fn odd() -> Failure {
    Failure::from(&CliError::UnexpectedReply)
}

/// Shows or changes them on another machine.
async fn there(mut env: Env, matches: &ArgMatches) -> Outcome {
    let place = env.on.as_ref().map_or(String::new(), ToString::to_string);
    if let Some((_, set)) = matches.subcommand() {
        let word = |name| set.get_one::<String>(name).map_or("", String::as_str);
        let (request, about) = change(word("name"), word("value"))?;
        let reply = murmur_cli::ask(&mut env, &request).await?;
        let shown = match &reply {
            _ if env.json => env.print_json(&reply),
            Reply::Control(reply) => {
                let text = murmur_cli::told(&env, reply);
                env.print(&text)
            }
            _ => env.print(&format!("Saved on {place}. {about}")),
        };
        return shown.map(|()| exit::OK).map_err(|error| failure(&error));
    }
    let settings = murmur_cli::settings(&mut env).await;
    let settings = settings.map_err(|error| failure(&error))?;
    let shown = if env.json {
        env.print_json(&settings)
    } else {
        let text = murmur_cli::settings_view(&env.look(), &place, &settings);
        env.print(&text)
    };
    shown.map(|()| exit::OK).map_err(|error| failure(&error))
}

/// The request that changes a setting, and what the new value means.
fn change(name: &str, value: &str) -> Result<(Request, &'static str), Failure> {
    let switch = || match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(wrong(name, value, "on or off")),
    };
    Ok(match name {
        "notifications" => {
            let found = Popups::ALL.into_iter().find(|mode| mode.as_str() == value);
            let popups = found.ok_or_else(|| wrong(name, value, "simple, buttons or off"))?;
            (Request::SetPopups { popups }, popups.about())
        }
        SENDING => {
            let enabled = switch()?;
            let request = Request::SetFastSending { enabled };
            (request, murmur_proto::FAST_SENDING)
        }
        CHECK => {
            let enabled = switch()?;
            let about = match enabled {
                true => {
                    "This machine looks once a day for a new version, and asks you before \
                     anything is installed. It sends nothing about you."
                }
                false => "This machine does not look for new versions any more. The others may.",
            };
            (Request::Updates(UpdateAsk::Look { enabled }), about)
        }
        PASTE => {
            let on = switch()?;
            let change = ScreenChange::Paste { on };
            (Request::Local(LocalAsk::Screen { change }), pasting(on))
        }
        STREAMS => {
            let on = switch()?;
            let change = ScreenChange::Streams { on };
            (Request::Local(LocalAsk::Screen { change }), streaming(on))
        }
        WINDOWS => windows(value, false)?,
        TERMINAL => {
            let program = Some(value.trim()).filter(|value| !matches!(*value, "" | "auto"));
            let program = program.map(String::from);
            let ask = LocalAsk::Terminal { program };
            (Request::Local(ask), "New agents get a window of it.")
        }
        _ => {
            let mode = value.parse::<CursorMode>();
            mode.map_err(|_| wrong("cursor", value, CURSOR))?;
            let shows = value.into();
            let ask = LocalAsk::Cursor { shows };
            (Request::Local(ask), "It applies from the next event on.")
        }
    })
}

/// For one machine, or for all of the Human's.
fn windows(value: &str, everywhere: bool) -> Result<(Request, &'static str), Failure> {
    let shown = match value {
        "on" => Some(true),
        "off" => Some(false),
        "as-all" if !everywhere => None,
        _ => {
            let values = "on or off, and as-all with --on";
            return Err(wrong(WINDOWS, value, values));
        }
    };
    let about = match (shown, everywhere) {
        (Some(true), true) => "New agents get a terminal window, on all of your machines.",
        (Some(false), true) => "New agents run in the background, on all of your machines.",
        (Some(true), false) => "New agents on this one machine get a terminal window.",
        (Some(false), false) => "New agents on this one machine run in the background.",
        (None, _) => "This machine does the same as all of your machines again.",
    };
    let ask = DefaultsAsk::Windows { shown, everywhere };
    Ok((Request::Defaults(ask), about))
}

fn pasting(on: bool) -> &'static str {
    match on {
        true => "The key for paste also pastes, where the cursor is.",
        false => {
            "The key for paste only fills the clipboard. After it, press Ctrl+V (Cmd+V on a Mac)."
        }
    }
}

fn streaming(on: bool) -> &'static str {
    match on {
        true => "In a Moonlight stream, the keys of murmur work on the computer that you see.",
        false => "This computer passes no keys on in a stream, and takes none.",
    }
}

pub(crate) fn set_cursor(value: &str) -> Result<(), Failure> {
    let mut settings = Settings::read()?;
    settings.cursor = value.parse().map_err(|_| wrong("cursor", value, CURSOR))?;
    settings.save()?;
    println!("Saved. It applies from the next event on.");
    Ok(())
}

pub(crate) fn set_screen(change: ScreenChange) -> Result<(), Failure> {
    let mut settings = Settings::read()?;
    settings.screen.change(change);
    settings.save()?;
    println!("Saved. It applies from the next event on.");
    Ok(())
}

pub(crate) fn set_terminal(value: &str) -> Result<(), Failure> {
    let mut settings = Settings::read()?;
    settings.terminal = Some(value.trim())
        .filter(|value| !matches!(*value, "" | "auto"))
        .map(String::from);
    settings.save()?;
    println!("Saved. New agents on this machine get a window of it.");
    Ok(())
}

pub fn command() -> Command {
    Command::new("config")
        .about("Show or change a machine's own settings")
        .arg(on_argument())
        .subcommand(
            Command::new("set")
                .about("Change a setting")
                .arg(
                    Arg::new("name")
                        .required(true)
                        .value_parser([
                            "cursor",
                            "notifications",
                            SENDING,
                            CHECK,
                            WINDOWS,
                            TERMINAL,
                            PASTE,
                            STREAMS,
                        ])
                        .help(
                            "cursor: what the badge beside the pointer shows (off, files, clips, \
                             all). notifications: simple, buttons or off. fast-sending \
                             (experimental): on or off. update-check: on or off, whether this \
                             machine looks for a new murmur once a day. agent-windows: on or off, \
                             whether new agents get a terminal window. It is for all of your \
                             machines, and with --on for one. terminal: the program for the \
                             windows of new agents, such as kitty, or auto. paste-at-cursor: on \
                             or off, whether the key for paste also pastes. stream-keys: on or off, \
                             whether the keys work on the computer that Moonlight shows",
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
    if let Some(env) = on(&matches).await? {
        return there(env, &matches).await;
    }
    if let Some((_, set)) = matches.subcommand() {
        let word = |name| set.get_one::<String>(name).map_or("", String::as_str);
        let value = word("value");
        match word("name") {
            "cursor" => set_cursor(value)?,
            TERMINAL => set_terminal(value)?,
            name @ (PASTE | STREAMS) => {
                let on = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(wrong(name, value, "on or off")),
                };
                let (change, about) = match name {
                    PASTE => (ScreenChange::Paste { on }, pasting(on)),
                    _ => (ScreenChange::Streams { on }, streaming(on)),
                };
                set_screen(change)?;
                println!("{about}");
            }
            name => {
                // With --on, also for this machine, it is for one only.
                let (request, about) = match name {
                    WINDOWS => windows(value, !matches.contains_id("on"))?,
                    _ => change(name, value)?,
                };
                murmur_cli::ask(&mut Env::real(), &request).await?;
                println!("Saved. {about}");
            }
        }
        return Ok(exit::OK);
    }
    let settings = Settings::read()?;
    // The daemon keeps this one, and may not be running.
    let status = murmur_cli::status(&Env::real()).await.ok();
    let fast = status.as_ref().map(|status| status.fast_sending);
    let looks = status.as_ref().map(|status| !status.update_check_off);
    let windows = status.as_ref().map(|status| status.start_windows);
    let popups = status.map(|status| status.popups);
    if matches!(matches.try_get_one::<bool>("json"), Ok(Some(true))) {
        let mut json = serde_json::to_value(&settings).unwrap_or_default();
        if let Some(settings) = json.as_object_mut() {
            settings.insert("notifications".into(), serde_json::json!(popups));
            settings.insert("fast_sending".into(), serde_json::json!(fast));
            settings.insert("update_check".into(), serde_json::json!(looks));
            settings.insert("agent_windows".into(), serde_json::json!(windows));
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
        let windows = windows.map_or_else(|| UNKNOWN.into(), |now| murmur_cli::windows_word(&now));
        let paste = word(Some(settings.screen.paste));
        let streams = word(Some(settings.screen.streams));
        let terminal = settings.terminal.as_deref().unwrap_or("auto");
        println!(
            "cursor         {cursor}\nnotifications  {shown}\nfast-sending   {fast} (experimental)\nupdate-check   {looks}\nagent-windows  {windows}\nterminal       {terminal}\npaste-at-cursor {paste}\nstream-keys    {streams}\n\nHotkeys: murmur hotkeys\nBoxes, places and progress of files: murmur notifications"
        );
    }
    Ok(exit::OK)
}
