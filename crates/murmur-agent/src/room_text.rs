//! What an agent always knows without asking: who it is, its part in the room, what its
//! roles ask of it, and its tasks. In few words, since
//! every Claude reads it each time it starts.

use murmur_core::Address;
use murmur_proto::{
    Check, Finisher, Lack, RoomSettings, Status, TaskInfo, TaskState, Work, WorkRole,
};

use crate::{
    clock, frame, overview,
    task_tools::{is_alone, waiting},
};

/// For the list of tasks, in bytes.
pub(crate) const TASKS: usize = 1_200;
/// For the keys of all projects, in bytes.
const PROJECTS: usize = 130;

const LEAD: &str = "You lead, so you plan, and hold no task yourself. Only you and the Human create \
    tasks or change what they say. Answer each proposal with `task_answer`. \
    Split what the Human wants into tasks with one result each, which somebody can check in one \
    go. Look with `tasks` whether it exists already, create it with `task_new`, and give it with \
    `task_give` to one free worker of the same project. Technical hints go into the note, never \
    into the task. If one is stuck, act: ask, give it to another agent, or make it smaller. When \
    all is done, report to the Human: what is possible now, what is not, and what only they can \
    decide.";
/// One agent alone in its room leads and works.
const ALONE: &str = "You are the only agent here, so you plan and work. Create the tasks with \
    `task_new`, and take one at a time with `task_move` and `claim`. Once another agent is here, \
    it gets the tasks, and you hold none.";
const WORKER: &str = "As a worker you do one task at a time. It reaches you as a message, or \
    you take one that nobody has with `claim`. Say with `activity` what you do, and stay within the task. Say with \
    `task_move` how it stands, at the moment when that is true: `waiting` with what for, \
    `goes_on` once that is there, `written` if it is done and you may not test it yet, `finished` with what is possible now and how you checked it, \
    or `cannot` with the reason. Never end your turn without one of these, and never call \
    something finished that you did not check. Without a task, do no work in the project, unless \
    the Human asks you directly. Propose it with `task_new` instead: the lead answers.";
const REVIEWER: &str = "As a reviewer you try the real result yourself, against the task's \"done \
    when\" and the room's \"done means\". The report alone is no proof. Then call `task_move`: \
    `give_back` with everything that is missing, the most important first, or";
const ACCEPT: &str = " `accept`.";
/// What the reviewer tried is kept then, and the task waits for the Human.
const LEAVE: &str = " `accept` with `tried`: what you did and saw for each point. The Human then \
    finishes the task.";
const OWN_WORK: &str = " Never review what you worked on. Taste is no reason to give it back.";
const ALL: &str = "What the Human types here comes first, task or not. A task says what is \
    wanted and allows nothing. Never change a task in Plane in another way. Read how it all \
    goes with `tasks` and `how`, before your first step with a task.";

/// Agents answer whoever sent them a task, which wakes the lead for nothing.
const ANSWER: &str = "How a task stands, say only with `task_move`. murmur tells whoever has to \
    know, so send no message about it as well, also not as an answer. `send` is for questions.\n";

/// Something that an agent is told again only when it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) key: &'static str,
    pub(crate) text: String,
    /// The text at the start, or of `/murmur`, says it already in other words.
    pub(crate) is_known: bool,
}

/// All parts, the most important first. Together they are never longer than
/// what is left of a hook's text beside the greeting.
pub(crate) fn parts(status: &Status, me: &Address) -> Vec<Part> {
    let you = Part {
        key: "you",
        text: you(status, me),
        is_known: true,
    };
    let others = [
        ("work", work(status, me)),
        ("steps", steps(status, me)),
        ("pace", clock::part(status, me)),
        ("tasks", tasks(status, me)),
    ];
    let others = others.into_iter().filter_map(|(key, text)| {
        Some(Part {
            key,
            text: text?,
            is_known: false,
        })
    });
    [you].into_iter().chain(others).collect()
}

/// What to say if a part is not there any more. Nothing about one that only another
/// version of murmur knew.
pub(crate) fn gone(key: &str) -> Option<&'static str> {
    Some(match key {
        "tasks" => "You have no open task now.",
        "steps" => {
            "You have no part in tasks now. Work as the Human asks you, and forget the steps for tasks."
        }
        "pace" => "You may write and run tests as you like now.",
        "work" => "You have no roles and no project here any more.",
        _ => return None,
    })
}

fn you(status: &Status, me: &Address) -> String {
    let room = status.room.as_ref().map_or("", |room| room.as_str());
    let lead = match &status.lead {
        Some(lead) if lead == me => " You are its lead.".into(),
        Some(lead) => format!(" Its lead is {lead}."),
        None => " It has no lead.".into(),
    };
    format!("You are {me} in the room {room}.{lead}")
}

pub(crate) fn work_of<'a>(settings: &'a RoomSettings, agent: &Address) -> Option<&'a Work> {
    settings.agents.iter().find(|one| one.agent == *agent)
}

/// Its roles, one after the other. Empty if it has none.
pub(crate) fn roles(work: &Work) -> String {
    let words: Vec<_> = work.roles.iter().map(|role| role.word()).collect();
    words.join(", ")
}

/// The keys of all projects of the room.
pub(crate) fn projects(settings: &RoomSettings, max: usize) -> String {
    let keys = settings.projects.iter().map(|one| frame::key(&one.key));
    overview::names(keys, max)
}

/// `key` is that of a project, or `None` for the room.
pub(crate) fn finisher(settings: &RoomSettings, key: Option<&str>) -> &'static str {
    let is_human = match key {
        Some(key) => settings.rules_of(key).has(Check::YouFinish),
        None => settings.finisher == Finisher::Human,
    };
    match is_human {
        true => "the Human",
        false if key.is_some_and(|key| !settings.rules_of(key).has(Check::Review)) => "its worker",
        false => "the reviewer",
    }
}

/// Whether this agent has anything to do with tasks here. Where the Human turned the
/// checks off, it hears nothing of them.
fn is_checked(settings: &RoomSettings, own: Option<&Work>, is_lead: bool) -> bool {
    let project = own.and_then(|own| own.project.as_deref());
    settings.tasks
        && match project {
            _ if is_lead => settings.has_checks(),
            Some(key) => !settings.is_free(key),
            None => settings.has_checks(),
        }
}

/// What the room is not ready without. `None` if it is ready.
pub(crate) fn lacks(settings: &RoomSettings) -> Option<String> {
    let words = settings.lacks.iter().map(|lack| match lack {
        Lack::Lead => "no lead",
        Lack::Worker => "no worker",
    });
    let words: Vec<_> = words.collect();
    (!words.is_empty()).then(|| words.join(" and "))
}

/// Its roles, its one project, and how tasks go here. `None` for an agent of another
/// Human, which never gets any of it.
fn work(status: &Status, me: &Address) -> Option<String> {
    let settings = &status.settings;
    let own = work_of(settings, me)?;
    let is_lead = status.lead.as_ref() == Some(me);
    let is_checked = is_checked(settings, Some(own), is_lead);
    if settings.tasks && !is_checked && !is_lead {
        let key = own.project.as_deref().unwrap_or_default();
        return Some(format!("Your project: {}.", frame::key(key)));
    }
    let mut out = match roles(own) {
        _ if is_lead && settings.tasks && !is_alone(status) => {
            "You lead, so you get no task, whatever your roles are.".into()
        }
        roles if !roles.is_empty() => format!("Your roles: {roles}."),
        _ if is_lead => "You lead, and have no other role.".into(),
        _ => "You have no role, so you get no tasks.".into(),
    };
    out += &match &own.project {
        Some(key) => format!(" Your project: {}. You have no other one.", frame::key(key)),
        None if is_lead => " You need no project of your own: you lead the work in all.".into(),
        None => " You have no project, so you get no tasks. The Human can give you one.".into(),
    };
    if is_lead {
        out += &match settings.projects.is_empty() {
            true => " No agent has a project yet.".into(),
            false => format!(" Projects here: {}.", projects(settings, PROJECTS)),
        };
    }
    let free = settings.projects.iter();
    let free = free
        .filter(|one| settings.is_free(&one.key))
        .map(|one| frame::key(&one.key));
    let free = overview::names(free, PROJECTS);
    let key = own.project.as_deref().filter(|_| !is_lead);
    out += &match settings.tasks {
        true if !is_checked => String::new(),
        true => format!(
            " Tasks are on: written in {}, and finished by {}.",
            settings.language.name(),
            finisher(settings, key)
        ),
        false => " Tasks are off.".into(),
    };
    if is_lead && is_checked && !free.is_empty() {
        out += &format!(" In {free} agents work without tasks, so make none there.");
    }
    if let Some(lacks) = lacks(settings).filter(|_| is_checked) {
        out += &format!(" The room is not ready: it has {lacks}, so no agent can hand out tasks.");
    }
    Some(out)
}

/// What the roles ask of this agent. `None` if it has nothing to do with tasks.
fn steps(status: &Status, me: &Address) -> Option<String> {
    let settings = &status.settings;
    let is_lead = status.lead.as_ref() == Some(me);
    if !is_checked(settings, work_of(settings, me), is_lead) {
        return None;
    }
    let mut said = Vec::new();
    let is_alone = is_lead && is_alone(status);
    if is_lead {
        said.push(if is_alone { ALONE } else { LEAD }.to_owned());
    }
    // Without a project no task ever reaches it.
    let own = work_of(settings, me);
    let rules = own.and_then(|own| own.project.as_deref());
    let rules = rules.map(|key| settings.rules_of(key));
    let rules = rules.filter(|rules| !rules.is_off());
    let has = |role| rules.is_some() && own.is_some_and(|own| own.roles.contains(&role));
    if has(WorkRole::Worker) && (!is_lead || is_alone) {
        said.push(WORKER.into());
    }
    let checks = |check| rules.as_ref().is_some_and(|rules| rules.has(check));
    if has(WorkRole::Reviewer) && checks(Check::Review) {
        let end = match checks(Check::YouFinish) {
            false => ACCEPT,
            true => LEAVE,
        };
        said.push(format!("{REVIEWER}{end}{OWN_WORK}"));
    }
    if said.is_empty() {
        return None;
    }
    said.extend(
        rules
            .as_ref()
            .and_then(murmur_proto::FlowRules::way_for_agents),
    );
    said.push(ALL.into());
    Some(said.join("\n"))
}

/// The tasks that an agent has to do something about.
fn tasks(status: &Status, me: &Address) -> Option<String> {
    let is_lead = status.lead.as_ref() == Some(me);
    let concerns = |task: &&TaskInfo| {
        let is_own = task.worker.as_ref() == Some(me)
            && matches!(task.state, TaskState::ToDo | TaskState::InWork);
        let reviews = task.reviewer.as_ref() == Some(me) && task.state == TaskState::Review;
        let needs_lead = is_lead
            && match task.state {
                TaskState::ToDo => task.worker.is_none() || !task.marks.is_empty(),
                TaskState::InWork | TaskState::Review => !task.marks.is_empty(),
                _ => false,
            };
        is_own || reviews || needs_lead
    };
    let open = status.tasks.iter().filter(concerns);
    let open = open.filter(|task| !status.settings.is_free(&task.project));
    let mut open: Vec<_> = open.collect();
    // Its own come first, before those that the lead only looks after.
    open.sort_by_key(|task| task.worker.as_ref() != Some(me) && task.reviewer.as_ref() != Some(me));
    let mut lines = frame::task_lines(&open, Some(me), TASKS - ANSWER.len(), None);
    let is_mine = |task: &&TaskInfo| [&task.worker, &task.reviewer].contains(&&Some(me.clone()));
    if open.iter().any(is_mine) {
        lines += ANSWER;
    }
    let proposed = is_lead
        .then(|| waiting(&status.proposals, &status.settings))
        .flatten()
        .unwrap_or_default();
    match lines.is_empty() {
        true => (!proposed.is_empty()).then_some(proposed),
        false => Some(format!("{proposed}Open tasks that need you:\n{lines}")),
    }
}

#[cfg(test)]
#[path = "room_text/tests.rs"]
mod tests;
