//! What a Claude that murmur starts is started with: its name, its model, the texts that
//! tell it how to work, and what it is told first.

use std::{ffi::OsString, path::Path};

use murmur_proto::{MAX_MODEL, Tune};

use super::{claude::is_id, state::What};
use crate::{DaemonError, RoleError, StartError, contexts::prompt::Prompt, router};

/// What Claude Code shows as the name of the session.
pub(super) const LEAD: &str = "Lead";
/// They begin with `OWN_PROMPT`, so that hooks do not take them for the Human's.
const BEGIN: &str = "[murmur] The Human had murmur start this Claude session to lead the work of the \
    other agents. Read the summary that murmur gave to you. Do not repeat or start any work yet. \
    If something in it needs a decision of the Human now, ask with murmur's ask_human tool. \
    Otherwise say in one sentence that you are ready, and finish.";
const BEGIN_AGENT: &str = "[murmur] The Human had murmur start this Claude session as an agent. Do not \
    start any work yet. Say in one sentence that you are ready, and finish.";
pub(super) const WAKE: &str = "[murmur] This Claude session was asleep and has to go on. If messages follow, they \
    are why. Otherwise finish what was open, or just finish.";
/// What Claude Code can take for a model. It must not look like an option.
pub(crate) fn check_model(model: &str) -> Result<&str, StartError> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-._:/[]@".contains(c);
    let is_good = model.starts_with(|c: char| c.is_ascii_alphanumeric())
        && model.len() <= MAX_MODEL
        && model.chars().all(is_plain);
    is_good.then_some(model).ok_or(StartError::Model)
}

/// What a model and an effort are on the command line.
pub(super) fn flags(tune: &Tune) -> Result<Vec<&str>, StartError> {
    let mut flags = Vec::new();
    if let Some(model) = &tune.model {
        flags.extend(["--model", check_model(model)?]);
    }
    if let Some(effort) = tune.effort {
        flags.extend(["--effort", effort.word()]);
    }
    Ok(flags)
}

/// The options of every Claude that murmur starts, in the background or not. A resumed
/// one in a window gets no first prompt, since somebody sits there.
pub(super) fn options(
    what: &What,
    tune: &Tune,
    settings: &Path,
    texts: &Prompt,
    window: bool,
) -> Result<Vec<OsString>, DaemonError> {
    let mut options: Vec<OsString> = Vec::new();
    let mut add = |all: &[&str]| options.extend(all.iter().map(OsString::from));
    let prompt = match what {
        What::Lead { .. } if texts.router.is_some() => router::BEGIN,
        What::Lead { .. } => {
            add(&["--name", LEAD]);
            BEGIN
        }
        What::New(agent) => {
            if let Some(name) = &agent.name {
                add(&["--name", name.as_str()]);
            }
            BEGIN_AGENT
        }
        What::Again { claude_session, .. } | What::Show { claude_session, .. } => {
            if !is_id(claude_session) {
                return Err(RoleError::ClaudeFailed("the ID is not valid".into()).into());
            }
            add(&["--resume", claude_session]);
            if window { "" } else { WAKE }
        }
    };
    add(&flags(tune)?);
    add(&["--permission-mode", "default", "--settings"]);
    options.push(settings.into());
    if let Some(servers) = &texts.router {
        options.extend(router::options(servers));
    }
    if let Some(file) = &texts.file {
        options.push("--append-system-prompt-file".into());
        options.push(file.into());
    }
    if !prompt.is_empty() {
        options.push(prompt.into());
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use murmur_proto::OWN_PROMPT;

    use super::*;

    #[test]
    fn hooks_can_tell_these_prompts_from_those_of_the_human() {
        assert!(
            [BEGIN, BEGIN_AGENT, WAKE, router::BEGIN]
                .iter()
                .all(|one| one.starts_with(OWN_PROMPT))
        );
    }

    #[test]
    fn a_model_is_no_option_and_no_command() {
        for good in [
            "opus",
            "claude-opus-5-6",
            "sonnet[1m]",
            "us.anthropic.claude:0",
        ] {
            assert_eq!(check_model(good), Ok(good));
        }
        for bad in ["", "--settings", "a b", "a;b", "$(x)", "a\nb", "a\"b"] {
            assert_eq!(check_model(bad), Err(StartError::Model), "{bad:?}");
        }
    }
}
