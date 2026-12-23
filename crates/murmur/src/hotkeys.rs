//! `murmur hotkeys`: shows them, changes them and sets them up in i3.

use std::process::Command as Process;

use clap::{Arg, ArgAction, ArgMatches, Command};
use murmur_cli::exit;
use murmur_desktop::{
    DesktopError,
    hotkeys::{Action, Hotkeys},
    i3::{self, Commands, Folders, Plan, Setup},
};
use murmur_proto::Failure;

use crate::{Outcome, failure, settings::Settings};

pub fn command() -> Command {
    let combo = |name: &'static str, what: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("KEYS")
            .help(format!("Keys that {what}, such as Super+Alt+Shift+C"))
    };
    Command::new("hotkeys")
        .about("Show the hotkeys, or set them up in i3")
        .subcommand(
            Command::new("install")
                .about("Add the hotkeys to i3, with a backup of its config")
                .arg(combo("copy", "share the clipboard"))
                .arg(combo(
                    "paste",
                    "put the newest shared clip on the clipboard",
                ))
                .arg(combo("window", "open the window"))
                .arg(
                    Arg::new("dry-run")
                        .long("dry-run")
                        .action(ArgAction::SetTrue)
                        .help("Show what would change, and change nothing"),
                ),
        )
        .subcommand(Command::new("remove").about("Take everything murmur added out of i3"))
}

pub async fn run(matches: ArgMatches) -> Outcome {
    match matches.subcommand() {
        Some(("install", options)) => install(options),
        Some(_) => remove(),
        None => {
            let settings = Settings::read()?;
            print!("{}", table(&settings.hotkeys));
            println!("\nSet them up with `murmur hotkeys install`.");
            Ok(exit::OK)
        }
    }
}

fn table(hotkeys: &Hotkeys) -> String {
    let row = |action: &Action| format!("{:<22} {}\n", describe(*action), hotkeys.get(*action));
    Action::ALL.iter().map(row).collect()
}

fn describe(action: Action) -> &'static str {
    match action {
        Action::SendClipboard => "share the clipboard",
        Action::History => "paste the newest clip",
        Action::Window => "open the window",
    }
}

fn install(options: &ArgMatches) -> Outcome {
    let mut settings = Settings::read()?;
    for (name, action) in [
        ("copy", Action::SendClipboard),
        ("paste", Action::History),
        ("window", Action::Window),
    ] {
        if let Some(keys) = options.get_one::<String>(name) {
            let combo = keys.parse().map_err(|error| explain(&error))?;
            settings.hotkeys.set(action, combo);
        }
    }
    if options.get_flag("dry-run") {
        let plan = plan(&settings.hotkeys)?;
        println!("{}", preview(&settings.hotkeys)?);
        println!("Would write {}:\n{}", plan.file.display(), plan.contents);
        if let Some(line) = &plan.include {
            println!("Would add to your i3 config:\n{line}");
        }
        return Ok(exit::OK);
    }
    println!("{}", preview(&settings.hotkeys)?);
    apply(&settings.hotkeys)?;
    Ok(exit::OK)
}

/// The hotkeys, and whatever else already uses them.
pub fn preview(hotkeys: &Hotkeys) -> Result<String, Failure> {
    let mut text = table(hotkeys);
    for conflict in &plan(hotkeys)?.conflicts {
        let kind = if conflict.is_blocking() {
            "conflict"
        } else {
            "note"
        };
        text += &format!("{kind}: {} {}\n", conflict.combo, conflict.describe());
    }
    Ok(text)
}

/// Writes them to i3's config and keeps them as this machine's setting.
pub fn apply(hotkeys: &Hotkeys) -> Result<(), Failure> {
    let mut settings = Settings::read()?;
    let changes = i3::apply(&plan(hotkeys)?).map_err(|error| explain(&error))?;
    settings.hotkeys = hotkeys.clone();
    settings.save()?;
    report(&changes)
}

fn plan(hotkeys: &Hotkeys) -> Result<Plan, Failure> {
    let folders = Folders::current().ok_or_else(|| explain(&DesktopError::NoI3Config))?;
    let config = folders.i3_config().map_err(|error| explain(&error))?;
    let setup = Setup {
        hotkeys: hotkeys.clone(),
        commands: Commands {
            send_clipboard: "copy --notify".into(),
            history: "paste --notify".into(),
            window: "ui --notify".into(),
        },
        program: std::env::current_exe().unwrap_or_else(|_| "murmur".into()),
        // The service has no display, so i3 starts the part that needs one.
        autostart: Some("desktop".into()),
    };
    i3::plan(&config, &folders, &setup).map_err(|error| explain(&error))
}

fn remove() -> Outcome {
    let folders = Folders::current().ok_or_else(|| explain(&DesktopError::NoI3Config))?;
    let config = folders.i3_config().map_err(|error| explain(&error))?;
    let changes = i3::remove(&config).map_err(|error| explain(&error))?;
    report(&changes)?;
    Ok(exit::OK)
}

fn report(changes: &i3::Changes) -> Result<(), Failure> {
    if changes.changed.is_empty() {
        println!("Nothing had to change.");
        return Ok(());
    }
    for file in &changes.changed {
        println!("changed {}", file.display());
    }
    for file in &changes.backups {
        println!("backup  {}", file.display());
    }
    let reloaded = Process::new("i3-msg").args(["-q", "reload"]).status();
    if reloaded.is_ok_and(|status| status.success()) {
        println!("i3 has reloaded its config.");
    } else {
        println!("Reload i3 to use the change: i3-msg reload");
    }
    Ok(())
}

fn explain(error: &DesktopError) -> Failure {
    failure(error)
}
