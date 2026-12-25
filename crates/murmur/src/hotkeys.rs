//! `murmur hotkeys`: shows them, changes them and sets them up in i3.

use std::process::Command as Process;

use clap::{Arg, ArgAction, ArgMatches, Command};
use murmur_cli::{Env, Look, Tone, exit};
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
            show()?;
            Ok(exit::OK)
        }
    }
}

fn show() -> Result<(), Failure> {
    let settings = Settings::read()?;
    let mut env = Env::real();
    let look = env.look();
    let mut text = look.heading("Hotkeys");
    text += &table(&look, &settings.hotkeys);
    text += "\n";
    text += &look.hint(if are_installed() {
        "They work anywhere in i3. To choose other keys, run `murmur hotkeys install --help`."
    } else {
        "They are not set up yet. Run `murmur hotkeys install` to add them to i3."
    });
    // Nothing more can be done if nobody reads the output.
    let _ = env.print(&text);
    Ok(())
}

fn table(look: &Look, hotkeys: &Hotkeys) -> String {
    let rows = listed(hotkeys);
    let rows: Vec<_> = rows
        .iter()
        .map(|(keys, what)| (keys.as_str(), *what))
        .collect();
    look.choices(&rows)
}

/// The keys with what they do, for people.
pub fn listed(hotkeys: &Hotkeys) -> Vec<(String, &'static str)> {
    let row = |action: &Action| (hotkeys.get(*action).to_string(), describe(*action));
    Action::ALL.iter().map(row).collect()
}

fn describe(action: Action) -> &'static str {
    match action {
        Action::SendClipboard => "Share what you copied with your other machines",
        Action::History => "Get the newest shared clip, to paste it with Ctrl+V",
        Action::Window => "Open the murmur window, with the clipboard history",
    }
}

const KEYS: [(Action, &str); 3] = [
    (Action::SendClipboard, "C"),
    (Action::History, "V"),
    (Action::Window, "M"),
];

pub fn with_modifiers(modifiers: &str) -> Result<Hotkeys, Failure> {
    let mut hotkeys = Hotkeys::default();
    for (action, key) in KEYS {
        let combo = format!("{}+{key}", modifiers.trim_end_matches('+'));
        let combo = combo.parse().map_err(|error| explain(&error))?;
        hotkeys.set(action, combo);
    }
    Ok(hotkeys)
}

/// The keys that work now, for the window's list of shortcuts.
pub fn for_window() -> Vec<(String, &'static str)> {
    if are_installed() {
        listed(&Settings::load().hotkeys)
    } else {
        Vec::new()
    }
}

/// Whether i3 already has them.
pub fn are_installed() -> bool {
    plan(&Hotkeys::default()).is_ok_and(|plan| plan.file.exists())
}

/// The keys to offer, and why they are not the usual ones. What was chosen
/// before is kept. Otherwise it is the first set that nothing else uses.
pub fn suggested() -> Result<(Hotkeys, Option<String>), Failure> {
    let saved = Settings::read()?.hotkeys;
    let usual = Hotkeys::default();
    if saved != usual || are_installed() {
        return Ok((saved, None));
    }
    let conflicts = plan(&usual)?.conflicts;
    let Some(first) = conflicts.first() else {
        return Ok((usual, None));
    };
    for modifiers in ["Super+Alt+Shift", "Super+Ctrl+Shift", "Super+Ctrl+Alt"] {
        let other = with_modifiers(modifiers)?;
        if plan(&other)?.conflicts.is_empty() {
            let why = format!(
                "murmur normally uses Ctrl+Alt+Shift, but {} is already used by {}. These \
                 keys are free:",
                first.combo,
                first.describe()
            );
            return Ok((other, Some(why)));
        }
    }
    Ok((usual, None))
}

fn install(options: &ArgMatches) -> Outcome {
    let mut settings = Settings::read()?;
    let mut env = Env::real();
    let names = ["copy", "paste", "window"];
    if names
        .iter()
        .all(|name| options.get_one::<String>(name).is_none())
    {
        let (hotkeys, why) = suggested()?;
        settings.hotkeys = hotkeys;
        if let Some(why) = why {
            env.note(&why);
        }
    }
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
        let _ = env.print(&preview(&env.look(), &settings.hotkeys)?);
        println!("\nWould write {}:\n{}", plan.file.display(), plan.contents);
        if let Some(line) = &plan.include {
            println!("Would add to your i3 config:\n{line}");
        }
        return Ok(exit::OK);
    }
    let _ = env.print(&preview(&env.look(), &settings.hotkeys)?);
    apply(&settings.hotkeys)?;
    Ok(exit::OK)
}

/// The hotkeys, and whatever else already uses them.
pub fn preview(look: &Look, hotkeys: &Hotkeys) -> Result<String, Failure> {
    let mut text = table(look, hotkeys);
    for conflict in &plan(hotkeys)?.conflicts {
        let (tone, kind) = if conflict.is_blocking() {
            (Tone::Bad, "✗ taken")
        } else {
            (Tone::Warn, "! shared")
        };
        let (kind, by) = (look.paint(tone, kind), conflict.describe());
        text += &format!("  {kind}  {} is also used by {by}\n", conflict.combo);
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
    take_out()?;
    Ok(exit::OK)
}

/// Takes everything murmur added out of i3.
pub fn take_out() -> Result<(), Failure> {
    let folders = Folders::current().ok_or_else(|| explain(&DesktopError::NoI3Config))?;
    let config = folders.i3_config().map_err(|error| explain(&error))?;
    let changes = i3::remove(&config).map_err(|error| explain(&error))?;
    report(&changes)
}

fn report(changes: &i3::Changes) -> Result<(), Failure> {
    let look = Env::real().look();
    let done = look.paint(Tone::Good, "✓");
    if changes.changed.is_empty() {
        println!("{done} Nothing had to change.");
        return Ok(());
    }
    for file in &changes.changed {
        println!("{done} Changed {}", file.display());
    }
    for file in &changes.backups {
        println!(
            "{}",
            look.paint(
                Tone::Quiet,
                &format!("  The old version is in {}", file.display())
            )
        );
    }
    let reloaded = Process::new("i3-msg").args(["-q", "reload"]).status();
    if reloaded.is_ok_and(|status| status.success()) {
        println!("{done} i3 has reloaded its config, so the change works now.");
    } else {
        println!("Reload i3 to use the change: i3-msg reload");
    }
    Ok(())
}

fn explain(error: &DesktopError) -> Failure {
    failure(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_modifiers_apply_to_every_hotkey() {
        let hotkeys = with_modifiers("Super+Alt+Shift").unwrap();
        for (action, key) in KEYS {
            let combo = hotkeys.get(action).to_string();
            assert!(combo.ends_with(key) && !combo.contains("Ctrl"), "{combo}");
        }
        assert!(with_modifiers("Banana").is_err());
    }
}
