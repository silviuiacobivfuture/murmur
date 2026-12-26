//! What `murmur setup` offers after the session works: the Claude Code plugin
//! and the hotkeys. Both can be done later with their own commands.

use std::io::{BufRead, IsTerminal, Write};

use murmur_cli::{Env, Tone, next_steps};
use murmur_desktop::hotkeys::Place;
use murmur_proto::{Failure, Status};

use crate::{hotkeys, install_plugin};

/// After every way to get into a session. Only for people: scripts pass options, and get no questions.
pub fn wanted(arguments: &[String]) -> bool {
    let quiet = ["--yes", "-y", "--json", "--help", "-h", "--password-stdin"];
    arguments
        .get(1)
        .is_some_and(|name| matches!(name.as_str(), "setup" | "join" | "accept"))
        && !arguments.iter().any(|a| quiet.contains(&a.as_str()))
        && std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal()
}

pub fn offer(status: Option<Status>) {
    let mut env = Env::real();
    if !murmur_agent::is_plugin_installed() {
        offer_plugin(&mut env);
    }
    if hotkeys::place() != Place::Nowhere && !hotkeys::are_installed() {
        env.part(
            "Hotkeys",
            "They share and paste between your machines from any program, and open murmur's \
             window. murmur sets them up in the way of your desktop, next to your own ones.",
        );
        env.weigh(
            &["Copy on one machine and paste on another without a terminal."],
            &["Four key combinations are taken. You see them, and can change them, first."],
            "yes. `murmur hotkeys remove` takes them out again.",
        );
        if confirm("Set up hotkeys?") {
            choose_hotkeys(&mut env);
        }
    }
    let steps = next_steps(&env.err_look(), status.as_ref());
    env.note(&format!("\n{steps}"));
}

fn offer_plugin(env: &mut Env) {
    env.part(
        "Claude Code",
        "The plugin adds the command /murmur. A Claude session takes part only after you type \
         /murmur in it. Then it can message your other agents and share files with them. You \
         approve each message between agents, unless you change that with `murmur policy`.",
    );
    env.weigh(
        &["Your Claude sessions can work together, also across machines."],
        &["Every new session starts with a few more tools and a short note about murmur."],
        "yes, if you use Claude Code on this machine.",
    );
    if confirm("Add murmur to Claude Code?") {
        match install_plugin() {
            Ok(done) => finished(env, done),
            Err(failure) => later(env, &failure, "murmur plugin install"),
        }
    }
}

fn finished(env: &mut Env, what: &str) {
    let tick = env.err_look().paint(Tone::Good, "✓");
    env.note(&format!("{tick} {what}"));
}

fn choose_hotkeys(env: &mut Env) {
    const LATER: &str = "murmur hotkeys install";
    let mut chosen = match hotkeys::suggested() {
        Ok((hotkeys, why)) => {
            if let Some(why) = why {
                env.note(&format!("\n{why}"));
            }
            hotkeys
        }
        Err(failure) => return later(env, &failure, LATER),
    };
    loop {
        match hotkeys::preview(&env.err_look(), &chosen) {
            Ok(preview) => env.note(&format!("\n{preview}")),
            Err(failure) => return later(env, &failure, LATER),
        }
        let answer = ask(
            "\nPress Enter to use these keys. Or type other modifiers, such as \
             Super+Ctrl+Shift, or `skip`:",
        );
        match answer.as_deref() {
            None | Some("skip") => {
                env.note(&format!("Skipped. You can do this later with `{LATER}`."));
                return;
            }
            Some("") => match hotkeys::apply(&chosen) {
                Ok(()) => return,
                Err(failure) => env.warn(&failure),
            },
            Some(modifiers) => match hotkeys::with_modifiers(modifiers) {
                Ok(other) => chosen = other,
                Err(failure) => env.warn(&failure),
            },
        }
    }
}

fn later(env: &mut Env, failure: &Failure, command: &str) {
    env.warn(failure);
    env.note(&format!(
        "The rest of setup is done. Try this part again with `{command}`."
    ));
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
}
