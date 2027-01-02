//! When agents write and test, and what they run before a task is finished, as a change
//! that waits.

use murmur_proto::{PaceRule, ProjectInfo, ProjectPace, WorkPhase};

use super::Facts;
use crate::text;

pub(super) fn facts(
    now: Option<&ProjectPace>,
    key: &str,
    phase: Option<WorkPhase>,
    rule: Option<PaceRule>,
) -> Facts {
    let what = format!("When agents write and test in {}", text::clean(key));
    if let Some(phase) = phase {
        let before = now.map(|now| now.phase.word().to_owned());
        return Facts::new(what, before, phase.word()).means(phase.about());
    }
    let before = now.map(|now| now.rule.words());
    Facts::new(what, before, rule.unwrap_or_default().words())
        .means("murmur tells your agents. It cannot stop what they run.")
}

pub(super) fn program(before: Option<&ProjectInfo>, key: &str, command: Option<&str>) -> Facts {
    let word = |command: Option<&str>| match command {
        Some(command) => text::clean(command).to_string(),
        None => "nothing".to_owned(),
    };
    let what = format!(
        "What agents run before they finish a task of {}",
        text::clean(key)
    );
    let before = before.map(|one| word(one.program.as_deref()));
    Facts::new(what, before, word(command)).means(match command {
        Some(_) => "murmur looks whether it ended well, and does not run it itself.",
        None => "Agents then finish tasks without it.",
    })
}
