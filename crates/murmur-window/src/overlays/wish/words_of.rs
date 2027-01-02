//! What somebody can do with one agent, and what can go wrong by it.

use murmur_proto::ShareLevel;

/// What they can do with one agent.
pub fn can(level: ShareLevel) -> &'static str {
    match level {
        ShareLevel::View => "Sees what this agent writes, gets and asks.",
        ShareLevel::Answer => {
            "Also answers its questions, and allows or denies what it wants to do."
        }
        ShareLevel::Full => "Also writes to it, and starts, stops and changes it.",
    }
}

pub fn risk(level: ShareLevel, who: &str, agent: &str) -> (&'static str, Vec<String>) {
    let what = match level {
        ShareLevel::View => {
            let lines = vec![
                format!("{who} can read what {agent} writes and gets from now on."),
                format!("What {who} read cannot be taken back."),
            ];
            return ("What you share", lines);
        }
        ShareLevel::Answer => format!("If {who} allows a command, it runs there."),
        ShareLevel::Full => format!("{who} can tell it what to do."),
    };
    let lines = vec![
        format!("{agent} works with your user account on your computer. {what}"),
        "A command can read, change and delete your files, also outside the project.".into(),
        "What an agent did or sent cannot be taken back.".into(),
    ];
    ("This is a high risk", lines)
}
