//! `murmur hotkeys`: shows them, changes them and sets them up, in the way of
//! the desktop that runs here.

mod afar;
mod edited;
#[cfg(target_os = "linux")]
pub(crate) mod entry;
mod health;
mod i3;
pub(crate) mod listener;
pub(crate) mod refresh;
mod setup;
pub(crate) mod stream;
pub(crate) mod test;

use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command};
use murmur_cli::{Env, Look, Tone, exit};
use murmur_desktop::{
    DesktopError,
    hotkeys::{Action, Desktop, Hotkeys, Place, cosmic, gnome, others},
    press,
};
use murmur_proto::Failure;

pub(crate) use self::afar::for_afar;
pub use self::health::report;
pub use self::setup::{any_installed, apply, take_out};
use self::{health::Health, listener::State, refresh::Refreshed};
use crate::{
    Outcome, failure,
    settings::{self, Settings},
};

/// The option for each action, its usual key and what it does.
const KEYS: [(Action, &str, &str, &str); 4] = [
    (
        Action::SendClipboard,
        "copy",
        "C",
        "Share what you copied with your other machines",
    ),
    (
        Action::AddFiles,
        "add",
        "Equal",
        "Add a text or files to what you copied before (the key with + and =)",
    ),
    (
        Action::History,
        "paste",
        "V",
        "Get what you copied last on any machine, and paste it",
    ),
    (
        Action::Window,
        "window",
        "M",
        "Open murmur, or hide it again",
    ),
];

/// What the keyboard says instead of Super.
const SUPER: Option<&str> = if cfg!(target_os = "macos") {
    Some("Super is the Command key, and Alt is the Option key.")
} else if cfg!(windows) {
    Some("Super is the key with the Windows sign.")
} else {
    None
};

pub fn command() -> Command {
    let mut install = Command::new("install").about("Set up the hotkeys on this desktop");
    for (_, option, _, what) in KEYS {
        let combo = Arg::new(option).long(option).value_name("KEYS");
        install = install.arg(combo.help(format!("{what}, such as Ctrl+Alt+Super+C")));
    }
    Command::new("hotkeys")
        .about("Show the hotkeys, or set them up")
        .arg(settings::on_argument())
        .subcommand(
            install.arg(
                Arg::new("dry-run")
                    .long("dry-run")
                    .action(ArgAction::SetTrue)
                    .help("Show what would change, and change nothing"),
            ),
        )
        .subcommand(test::command())
        .subcommand(Command::new("remove").about("Take out everything murmur set up"))
        .subcommand(Command::new("refresh").hide(true))
}

pub async fn run(matches: ArgMatches) -> Outcome {
    if let Some(env) = settings::on(&matches).await? {
        return afar::there(env, &matches).await;
    }
    match matches.subcommand() {
        Some(("install", options)) => tokio::task::block_in_place(|| install(options)),
        Some(("refresh", options)) => refresh::run(options).await,
        Some(("test", options)) => test::run(options).await,
        Some(_) => {
            take_out()?;
            Ok(exit::OK)
        }
        None => show(),
    }
}

pub(crate) fn place() -> Place {
    let place = Desktop::current(murmur_window::i3_is_running()).place();
    // Such as over SSH, where i3's config can be changed all the same.
    if place == Place::Nowhere && i3::plan(&Hotkeys::default()).is_ok() {
        return Place::I3;
    }
    place
}

fn config_folder() -> PathBuf {
    let set = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let set = set.filter(|folder| folder.is_absolute());
    set.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".config"))
}

fn installed_at(place: Place) -> bool {
    match place {
        Place::I3 => i3::are_installed(),
        Place::Gnome => gnome::are_installed(&gnome::gsettings),
        Place::Cosmic => cosmic::are_installed(&config_folder()),
        Place::Portal | Place::System => Settings::load().listen,
        Place::Nowhere => false,
    }
}

/// Whether they work on the desktop that runs now.
pub fn are_installed() -> bool {
    installed_at(place())
}

/// The keys that count here, with what they do, in the order of `Action::ALL`.
fn rows(hotkeys: &Hotkeys, place: Place) -> Vec<(String, &'static str)> {
    let state = State::read().filter(|_| place.needs_listener());
    let mut rows = listed(hotkeys);
    for (action, keys) in state.iter().flat_map(|state| &state.keys) {
        if let Some(at) = Action::ALL.iter().position(|other| other == action)
            && !keys.is_empty()
        {
            // Chosen in the desktop's own settings.
            rows[at].0.clone_from(keys);
        }
    }
    rows
}

fn show() -> Outcome {
    let health = Health::look(Settings::read()?);
    let place = health.place;
    let mut env = Env::real();
    let look = env.look();
    let mut text = look.heading("Hotkeys");
    text += &table(&look, &rows(&health.settings.hotkeys, place));
    text += "\n";
    text += &look.hint(&if !health.installed {
        "They are not set up yet. Run `murmur hotkeys install`.".into()
    } else if place.needs_listener() {
        "They work in every program while murmur's background service runs. To choose other \
         keys, run `murmur hotkeys install --help`."
            .into()
    } else {
        format!(
            "They work anywhere in {}. To choose other keys, run `murmur hotkeys install --help`.",
            place.name()
        )
    });
    if health.loaded == Some(false) {
        text += &look.hint("i3 has not loaded these keys yet. Run `i3-msg reload`.");
    }
    if let Some(command) = health::usual(&health.settings.hotkeys) {
        text += &look.hint(
            "This machine has its own keys. The guide names the usual ones, with \
             Ctrl+Alt+Super. To get those, run:",
        );
        // Not wrapped, so that it can be copied.
        text += &format!("  {}\n", look.paint(Tone::Strong, &command));
    }
    if let Some(change) = Refreshed::read().change.filter(|_| health.installed) {
        text += &look.hint(&change);
    }
    if let Some(name) = SUPER {
        text += &look.hint(name);
    }
    if let Some(about) = stream::about() {
        text += &look.hint(&about);
    }
    if let Some(why) = press::problem().filter(|_| health.installed) {
        text += &look.hint(&format!(
            "{why} After the key for paste, press {} yourself.",
            press::usual_paste()
        ));
    }
    if health.installed {
        text += &look.hint("If a key does nothing, run `murmur hotkeys test`.");
    }
    // Nothing more can be done if nobody reads the output.
    let _ = env.print(&text);
    match health.refused {
        Some(failure) => Err(failure),
        None => Ok(exit::OK),
    }
}

fn table(look: &Look, rows: &[(String, &'static str)]) -> String {
    let rows: Vec<_> = rows
        .iter()
        .map(|(keys, what)| (keys.as_str(), *what))
        .collect();
    look.choices(&rows)
}

/// The keys with what they do, for people.
pub fn listed(hotkeys: &Hotkeys) -> Vec<(String, &'static str)> {
    let keys = KEYS.iter();
    keys.map(|(action, _, _, what)| (hotkeys.get(*action).to_string(), *what))
        .collect()
}

pub fn with_modifiers(modifiers: &str) -> Result<Hotkeys, Failure> {
    let mut hotkeys = Hotkeys::default();
    for (action, _, key, _) in KEYS {
        let combo = format!("{}+{key}", modifiers.trim_end_matches('+'));
        let combo = combo
            .parse()
            .map_err(|error: DesktopError| failure(&error))?;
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

/// What already uses one of the combinations, as far as that can be known.
/// With `must_block`, only what stops one of them for sure.
fn taken(place: Place, hotkeys: &Hotkeys, must_block: bool) -> Result<Option<String>, Failure> {
    Ok(match place {
        Place::I3 => {
            let conflicts = i3::plan(hotkeys)?.conflicts;
            let mut all = conflicts.iter();
            let found = all.find(|it| !must_block || it.is_blocking());
            found.map(|c| format!("{} is already used by {}", c.combo, c.describe()))
        }
        Place::Gnome => match gnome::conflict(&gnome::gsettings, hotkeys) {
            Some(DesktopError::HotkeyTaken { combo, by }) => {
                Some(format!("{combo} is already used by {by}"))
            }
            _ => None,
        },
        Place::Cosmic => {
            let mut all = hotkeys.all().map(|(_, combo)| combo);
            let found = all.find(|combo| cosmic::is_taken(&config_folder(), combo));
            found.map(|combo| format!("{combo} is already used by COSMIC"))
        }
        Place::System => {
            others::powertoys(hotkeys).map(|(combo, by)| format!("{combo} is already used by {by}"))
        }
        _ => None,
    })
}

/// The keys of before. Those that an older version chose and never set up do not count.
fn before() -> Result<Hotkeys, Failure> {
    let saved = Settings::read()?.hotkeys;
    let is_choice = !saved.are_old() || installed_at(place()) || Refreshed::read().is_settled;
    Ok(if is_choice { saved } else { Hotkeys::default() })
}

/// The keys to offer, and why they are not the usual ones. What was chosen
/// before is kept. Otherwise it is the first set that nothing else uses.
pub fn suggested() -> Result<(Hotkeys, Option<String>), Failure> {
    let place = place();
    let saved = before()?;
    let usual = Hotkeys::default();
    if saved != usual || installed_at(place) {
        return Ok((saved, None));
    }
    let Some(first) = taken(place, &usual, false)? else {
        return Ok((usual, None));
    };
    for modifiers in ["Super+Alt+Shift", "Super+Ctrl+Shift", "Ctrl+Alt+Shift"] {
        let other = with_modifiers(modifiers)?;
        if taken(place, &other, false)?.is_none() {
            let why =
                format!("murmur normally uses Ctrl+Alt+Super, but {first}. These keys are free:");
            return Ok((other, Some(why)));
        }
    }
    Ok((usual, None))
}

fn install(options: &ArgMatches) -> Outcome {
    let hotkeys = chosen(|option| options.get_one::<String>(option).cloned())?;
    let mut env = Env::real();
    let _ = env.print(&preview(&env.look(), &hotkeys)?);
    if options.get_flag("dry-run") {
        let place = place();
        if place == Place::I3 {
            let plan = i3::plan(&hotkeys)?;
            println!("\nWould write {}:\n{}", plan.file.display(), plan.contents);
            if let Some(line) = &plan.include {
                println!("Would add to your i3 config:\n{line}");
            }
        } else {
            println!("\nWould set them up in {}.", place.name());
        }
        return Ok(exit::OK);
    }
    apply(&hotkeys)?;
    Ok(exit::OK)
}

/// The keys to set up: those that `chosen` has for an option, and else those of before,
/// or a free set.
pub(crate) fn chosen(chosen: impl Fn(&str) -> Option<String>) -> Result<Hotkeys, Failure> {
    let mut hotkeys = before()?;
    if KEYS.iter().all(|(_, option, ..)| chosen(option).is_none()) {
        let (free, why) = suggested()?;
        hotkeys = free;
        if let Some(why) = why {
            Env::real().note(&why);
        }
    }
    for (action, option, ..) in KEYS {
        if let Some(keys) = chosen(option) {
            let combo = keys
                .parse()
                .map_err(|error: DesktopError| failure(&error))?;
            hotkeys.set(action, combo);
        }
    }
    Ok(hotkeys)
}

/// The hotkeys, and whatever else already uses them.
pub fn preview(look: &Look, hotkeys: &Hotkeys) -> Result<String, Failure> {
    let place = place();
    let mut text = table(look, &listed(hotkeys));
    if place != Place::I3 {
        if let Some(taken) = taken(place, hotkeys, false)? {
            text += &format!("  {}  {taken}\n", look.paint(Tone::Bad, "✗ taken"));
        }
        return Ok(text);
    }
    for conflict in &i3::plan(hotkeys)?.conflicts {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_modifiers_apply_to_every_hotkey() {
        let hotkeys = with_modifiers("Super+Alt+Shift").unwrap();
        for (action, _, key, _) in KEYS {
            let combo = hotkeys.get(action).to_string();
            assert!(combo.ends_with(key) && !combo.contains("Ctrl"), "{combo}");
        }
        assert!(with_modifiers("Banana").is_err());
    }
}
