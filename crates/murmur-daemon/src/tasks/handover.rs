//! What the next worker of a task has to know of the one before: who it was, where its
//! files are, and how far it came.

use std::{fs, path::Path};

use murmur_core::Address;
use murmur_engine::Engine;
use murmur_proto::{AgentInfo, AgentStatus, Task, TaskPart, TaskState, TaskStep};

/// Of the name of a branch, in characters.
const MAX_BRANCH: usize = 80;

pub(super) struct Before {
    /// From murmur.
    pub(super) text: String,
    /// What it and others said, each with a heading.
    pub(super) said: Vec<(&'static str, String)>,
}

/// The branch that a folder is on, as git notes it.
fn branch(folder: &str) -> Option<String> {
    let above = Path::new(folder).ancestors();
    let mut git = above.map_while(|one| one.is_absolute().then(|| one.join(".git")));
    let git = git.find(|git| git.exists())?;
    let git = match git.is_file() {
        // A worktree.
        true => {
            let text = fs::read_to_string(&git).ok()?;
            Path::new(text.trim().strip_prefix("gitdir: ")?).to_owned()
        }
        false => git,
    };
    let head = fs::read_to_string(git.join("HEAD")).ok()?;
    let name = head.trim().strip_prefix("ref: refs/heads/")?;
    let is_plain = |c: char| c.is_alphanumeric() || "-_/.#+".contains(c);
    (name.chars().count() <= MAX_BRANCH && name.chars().all(is_plain)).then(|| name.to_owned())
}

fn agent_of(engine: &Engine, agent: &Address) -> Option<AgentInfo> {
    let mut machines = engine.machines().into_iter();
    let (id, _) = machines.find(|(_, name)| *name == agent.machine)?;
    let agents = match id == engine.id() {
        true => engine.agents(),
        false => engine.agents_on(id),
    };
    agents.into_iter().find(|one| one.name == agent.agent)
}

/// `None` if nobody else worked on it.
pub(super) fn before(engine: &Engine, task: &Task, to: &Address) -> Option<Before> {
    let is_work = |step: &TaskStep| {
        matches!(step.part, TaskPart::Worker | TaskPart::Murmur)
            && matches!(step.state, TaskState::InWork | TaskState::Review)
            && step.by.is_some()
    };
    let last = task.steps.iter().rposition(is_work)?;
    let who = task.steps.get(last)?.by.clone()?;
    if who == *to {
        return None;
    }
    let info = agent_of(engine, &who);
    let folder = info.as_ref().map(|info| info.folder.trim());
    let folder = folder.filter(|folder| !folder.is_empty());
    let mut text = format!("\n\n{who} worked on it before you.");
    text += &match folder {
        Some(folder) if who.machine == to.machine => {
            let is_here = engine.last_name(engine.id()).as_ref() == Some(&who.machine);
            let branch = branch(folder).filter(|_| is_here);
            let branch = branch.map(|name| format!(", on the branch `{name}`"));
            format!(
                " Its files are on this machine, in `{}`{}. Look at what is there before you \
                 begin.",
                folder.replace(['`', '\n'], ""),
                branch.unwrap_or_default()
            )
        }
        _ if who.machine == to.machine => " Look whether it left something in the project.".into(),
        _ => format!(
            " Its files are on {}, and you cannot open them here. Ask it or the lead for them if \
             you need them.",
            who.machine
        ),
    };
    let after = || task.steps.iter().skip(last + 1).rev();
    let note = |step: Option<&TaskStep>| step.map(|step| step.note.trim().to_owned());
    let stopped = note(after().find(|step| step.state == TaskState::ToDo && !step.note.is_empty()));
    let missed = |step: &&TaskStep| {
        step.state == TaskState::InWork
            && matches!(step.part, TaskPart::Reviewer | TaskPart::Human)
            && step.what.is_empty()
    };
    let missed = note(task.steps.iter().rev().find(missed));
    // What it does now can be something else already.
    let doing = info.filter(|info| info.status != AgentStatus::Working);
    let doing = doing.map(|info| info.activity.trim().to_owned());
    let said = [
        ("Why it stopped: ", stopped),
        ("What the last review missed: ", missed),
        ("The last thing it said about its work: ", doing),
    ];
    let said = said.into_iter();
    let said = said.filter_map(|(head, text)| Some((head, text.filter(|text| !text.is_empty())?)));
    Some(Before {
        text,
        said: said.collect(),
    })
}
