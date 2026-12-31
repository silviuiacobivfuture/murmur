//! How agents work with tasks. It is a skill that Claude Code shows to no agent by itself,
//! since most rooms have no tasks, and in projects without checks nobody should read it. So
//! an agent gets it here, once murmur told it that it has a part in tasks.

const SKILL: &str = include_str!("../../../../plugin/murmur/skills/asdlc/SKILL.md");

/// Without what only Claude Code reads.
pub(crate) fn text() -> &'static str {
    let body = SKILL.strip_prefix("---\n").unwrap_or(SKILL);
    let body = body.split_once("\n---\n").map_or(SKILL, |(_, body)| body);
    body.trim_start()
}
