//! What `murmur setup` offers after the session works: the Claude Code plugin
//! and the hotkeys. Both can be done later with their own commands.

use std::io::{BufRead, IsTerminal, Write};

use murmur_desktop::{
    DesktopError,
    hotkeys::{Action, Hotkeys},
};
use murmur_proto::Failure;

use crate::{hotkeys, install_plugin};

const KEYS: [(Action, &str); 3] = [
    (Action::SendClipboard, "C"),
    (Action::History, "V"),
    (Action::Window, "M"),
];

/// Only for people: scripts pass options, and get no questions.
pub fn wanted(arguments: &[String]) -> bool {
    let quiet = ["--yes", "-y", "--json", "--help", "-h", "--password-stdin"];
    arguments.get(1).is_some_and(|name| name == "setup")
        && !arguments.iter().any(|a| quiet.contains(&a.as_str()))
        && std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal()
}

pub fn offer() {
    if confirm("\nAdd murmur to Claude Code, so that /murmur works there?") {
        match install_plugin() {
            Ok(done) => eprintln!("{done}"),
            Err(failure) => later(&failure, "murmur plugin install"),
        }
    }
    if murmur_window::i3_is_running() && confirm("\nSet up hotkeys in i3?") {
        choose_hotkeys();
    }
}

fn choose_hotkeys() {
    let mut chosen = Hotkeys::default();
    loop {
        match hotkeys::preview(&chosen) {
            Ok(preview) => eprintln!("\n{preview}"),
            Err(failure) => return later(&failure, "murmur hotkeys install"),
        }
        let answer = ask(
            "Press Enter to use these, or type other modifiers such as Super+Alt+Shift, or `skip`:",
        );
        match answer.as_deref() {
            None | Some("skip") => {
                eprintln!("Skipped. Later: murmur hotkeys install");
                return;
            }
            Some("") => match hotkeys::apply(&chosen) {
                Ok(()) => return,
                Err(failure) => eprintln!("{failure}"),
            },
            Some(modifiers) => match with_modifiers(modifiers) {
                Ok(other) => chosen = other,
                Err(failure) => eprintln!("{failure}"),
            },
        }
    }
}

fn with_modifiers(modifiers: &str) -> Result<Hotkeys, Failure> {
    let mut hotkeys = Hotkeys::default();
    for (action, key) in KEYS {
        let combo = format!("{}+{key}", modifiers.trim_end_matches('+'));
        let combo = combo
            .parse()
            .map_err(|error: DesktopError| crate::failure(&error))?;
        hotkeys.set(action, combo);
    }
    Ok(hotkeys)
}

fn later(failure: &Failure, command: &str) {
    eprintln!("{failure}\nThe rest of setup is done. Try this part again with: {command}");
}

fn confirm(question: &str) -> bool {
    let answer = ask(&format!("{question} [Y/n]"));
    answer.is_some_and(|answer| matches!(answer.to_lowercase().as_str(), "" | "y" | "yes"))
}

/// `None` if there is no answer to be had.
fn ask(question: &str) -> Option<String> {
    eprint!("{question} ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    match std::io::stdin().lock().read_line(&mut answer) {
        Ok(1..) => Some(answer.trim().to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_are_only_for_people_running_setup() {
        let given = |text: &str| -> Vec<String> { text.split(' ').map(Into::into).collect() };
        // Tests have no terminal, so even plain setup asks nothing here.
        for line in [
            "murmur",
            "murmur setup",
            "murmur setup --yes",
            "murmur status",
        ] {
            assert!(!wanted(&given(line)), "{line}");
        }
    }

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
