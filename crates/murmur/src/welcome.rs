//! What `murmur setup` offers after the room works: the Claude Code plugin
//! and the hotkeys. Both can be done later with their own commands.

use std::io::IsTerminal;

use murmur_cli::{CliError, Env, Extras, Offer, Tone, last_page};
use murmur_desktop::hotkeys::{Action, Place};
use murmur_proto::{Failure, Status};

use crate::{hotkeys, install_plugin, settings::Settings};

/// After every way to get into a room. Only for people: scripts pass options, and get no questions.
/// Without any command, murmur offers setup itself.
pub fn wanted(arguments: &[String]) -> bool {
    let quiet = ["--yes", "-y", "--json", "--help", "-h", "--password-stdin"];
    let leads_here = |name: &String| matches!(name.as_str(), "setup" | "join" | "accept");
    arguments.get(1).is_none_or(leads_here)
        && !arguments.iter().any(|a| quiet.contains(&a.as_str()))
        && std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal()
}

/// Whether the Human wants to go on.
pub fn offer(env: &mut Env, status: &Status) -> bool {
    if env.has_plan() {
        env.step();
    }
    let is_stopped = offers(env).is_err();
    if is_stopped {
        env.note(
            "\nStopped. Your room is ready. The rest can follow at any time: `murmur plugin \
             install` and `murmur hotkeys install`.",
        );
    }
    let has_keys = hotkeys::are_installed();
    let extras = Extras {
        plugin: murmur_agent::is_plugin_installed(),
        hotkey: has_keys.then(|| Settings::load().hotkeys.get(Action::Window).to_string()),
    };
    let page = last_page(&env.err_look(), status, &extras);
    env.note(&format!("\n{page}"));
    !is_stopped
}

/// Fails only if the Human stopped.
fn offers(env: &mut Env) -> Result<(), CliError> {
    if murmur_agent::is_plugin_installed() {
        env.finished("Claude Code knows /murmur already.");
    } else {
        offer_plugin(env)?;
    }
    if hotkeys::place() == Place::Nowhere {
        return Ok(());
    }
    if hotkeys::are_installed() {
        env.finished("The hotkeys are set up already.");
        return Ok(());
    }
    const ABOUT: &str = "Hotkeys share and paste between your machines from any program, and open \
                         murmur's window. murmur sets them up in the way of your desktop, next to \
                         your own ones.";
    match env.has_plan() {
        true => env.note(&format!("\n{ABOUT}")),
        false => env.part("Hotkeys", ABOUT),
    }
    env.weigh(
        &["Copy on one machine and paste on another without a terminal."],
        &["Four key combinations are taken. You see them, and can change them, first."],
        "yes. `murmur hotkeys remove` takes them out again.",
    );
    if env.agree("Set up hotkeys?", true, "a terminal")? {
        choose_hotkeys(env)?;
    }
    Ok(())
}

fn offer_plugin(env: &mut Env) -> Result<(), CliError> {
    if !env.has_plan() {
        env.part("Claude Code", "");
    }
    env.concept(
        "Agent",
        "a Claude Code session in which you typed /murmur. It can then message your other agents \
         and share files with them. All others stay out.",
    );
    env.note(
        "A plugin adds the command /murmur to Claude Code. You approve each message between \
         agents, unless you change that with `murmur policy`.",
    );
    env.weigh(
        &["Your Claude sessions can work together, also across machines."],
        &["Every new Claude session starts with a few more tools and a short note about murmur."],
        "yes, if you use Claude Code on this machine.",
    );
    if env.agree("Add murmur to Claude Code?", true, "a terminal")? {
        env.busy("Adding the plugin to Claude Code");
        match install_plugin() {
            Ok(done) => finished(env, done),
            Err(failure) => later(env, &failure, "murmur plugin install"),
        }
    }
    Ok(())
}

fn finished(env: &mut Env, what: &str) {
    let tick = env.err_look().paint(Tone::Good, "✓");
    env.note(&format!("{tick} {what}"));
}

fn choose_hotkeys(env: &mut Env) -> Result<(), CliError> {
    const LATER: &str = "murmur hotkeys install";
    let mut chosen = match hotkeys::suggested() {
        Ok((hotkeys, why)) => {
            if let Some(why) = why {
                env.note(&format!("\n{why}"));
            }
            hotkeys
        }
        Err(failure) => {
            later(env, &failure, LATER);
            return Ok(());
        }
    };
    loop {
        match hotkeys::preview(&env.err_look(), &chosen) {
            Ok(preview) => env.note(&format!("\n{preview}")),
            Err(failure) => {
                later(env, &failure, LATER);
                return Ok(());
            }
        }
        let offers = [
            Offer::new("Use these keys", ""),
            Offer::new(
                "Choose other modifiers",
                "Such as Super+Ctrl+Shift, together with the same letters.",
            ),
            Offer::new("Skip", "Do it later with `murmur hotkeys install`."),
        ];
        match env.choose("What would you like?", &offers, "a terminal")? {
            0 => match hotkeys::apply(&chosen) {
                Ok(()) => {
                    if let Some(about) = hotkeys::both_sets() {
                        env.note(about);
                    }
                    return Ok(());
                }
                Err(failure) => env.warn(&failure),
            },
            1 => {
                let check = |text: &str| hotkeys::with_modifiers(text).map(|_| ());
                let question = ("Modifiers", "Super+Alt+Shift");
                let text = env.ask_checked(question, &check, "the modifiers", "a terminal")?;
                match hotkeys::with_modifiers(&text) {
                    Ok(other) => chosen = other,
                    Err(failure) => env.warn(&failure),
                }
            }
            _ => {
                env.note(&format!("Skipped. You can do this later with `{LATER}`."));
                return Ok(());
            }
        }
    }
}

fn later(env: &mut Env, failure: &Failure, command: &str) {
    env.warn(failure);
    env.note(&format!(
        "The rest of setup is done. Try this part again with `{command}`."
    ));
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
}
