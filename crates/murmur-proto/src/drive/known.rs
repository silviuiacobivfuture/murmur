//! Other names of commands, and the list against which murmur's own one is compared.

/// The name under which Claude Code lists a command that has more than one.
pub fn main_name(typed: &str) -> &str {
    const OTHERS: [(&str, &str); 15] = [
        ("allowed-tools", "permissions"),
        ("bg", "background"),
        ("checkup", "doctor"),
        ("continue", "resume"),
        ("new", "clear"),
        ("plugins", "plugin"),
        ("proactive", "loop"),
        ("rc", "remote-control"),
        ("reset", "clear"),
        ("routines", "schedule"),
        ("settings", "config"),
        ("share", "feedback"),
        ("ship:review", "code-review"),
        ("ship:steward", "steward"),
        ("update", "restart"),
    ];
    let found = OTHERS.iter().find(|(other, _)| *other == typed);
    found.map_or(typed, |(_, main)| main)
}

#[cfg(test)]
mod tests {
    use super::{
        super::table::{BLOCKED, RUNS, WITH_WORDS},
        *,
    };
    use crate::{ClaudeScreen, CommandSource, Usable, usable};

    /// All commands in the documentation of Claude Code 2.1.358, with those that went away
    /// and the other names. Add new ones here. Then decide in `table` what each of them does.
    const ALL: &str = "access add-dir advisor agents allowed-tools android app \
         artifact-capabilities artifact-diagramming artifacts auto-mode-setup autocompact \
         autofix-pr background bashes batch bg big-bets branch btw buddy bug cd changelog \
         checkpoint checkup chrome claude-api claude-approvals claude-in-chrome clear \
         code-review color compact config context continue copy cost dataviz debug \
         deep-research design design-sync desktop diff doctor effort eval-builder exit export \
         fast feedback fewer-permission-prompts focus fork goal heapdump help hooks ide \
         import init insights install-github-app install-slack-app ios keybindings \
         list-agents login logout loop mcp memory mobile model motion new notifications \
         output-style passes permissions plan plugin plugin-authoring powerup pr-comments \
         privacy-settings proactive project quit radio rate-limit-options rc recap \
         release-notes reload-plugins reload-skills remote-control remote-env rename reset \
         restart resume review rewind routines run run-skill-generator sandbox schedule \
         scroll-speed security-review settings setup-bedrock setup-vertex share ship \
         ship:review ship:steward simplify skill-doctor skills slides stats status \
         statusline steward stickers stop subtask tags tasks team-onboarding teleport \
         terminal-setup theme tp tui ultraplan ultrareview undo update update-config upgrade \
         usage usage-credits verify vim voice web-setup whiteboard workflow-authoring \
         workflows";

    /// A command without a place would say that murmur does not know it.
    #[test]
    fn each_command_of_claude_code_runs_or_has_a_reason() {
        for name in ALL.split_whitespace().map(main_name) {
            let is_known = matches!(name, "model" | "effort")
                || RUNS.contains(&name)
                || WITH_WORDS.iter().any(|(known, _)| *known == name)
                || BLOCKED.iter().any(|(known, ..)| *known == name);
            assert!(is_known, "/{name} has no way and no reason");
            if let Usable::Blocked { why, instead } = usable(name, CommandSource::BuiltIn) {
                assert!(why.ends_with('.') && instead.ends_with('.'), "/{name}");
            }
        }
    }

    /// A panel that murmur shows itself is never only a refusal.
    #[test]
    fn each_screen_belongs_to_a_command() {
        for screen in ClaudeScreen::ALL {
            let mut names = ALL.split_whitespace().map(main_name);
            let found = names.any(|name| ClaudeScreen::of_command(name) == Some(screen));
            assert!(found, "{screen:?}");
        }
    }
}
