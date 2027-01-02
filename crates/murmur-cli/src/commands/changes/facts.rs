//! What a change is about, in the same words as in the window and on the page.

use murmur_core::{Address, Label, Policy, PolicySource};
use murmur_proto::{
    ApprovalOf, Finisher, NamedChange, Outcome, RoomSettings, Status, Work, WorkLimits,
};

use crate::{
    commands::agents::policy_name,
    look::{Look, Tone},
    text::{clean, indent},
};

/// One line of what differs, and what else to say about it.
pub struct Facts {
    pub what: String,
    /// Known only in the room that is shown.
    pub before: Option<String>,
    pub after: String,
    pub means: Option<String>,
    /// What stays as it is.
    pub rest: Option<String>,
}

impl Facts {
    fn new(what: impl Into<String>, before: Option<&str>, after: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            before: before.map(Into::into),
            after: after.into(),
            means: None,
            rest: None,
        }
    }

    fn means(self, means: impl Into<String>) -> Self {
        Self {
            means: Some(means.into()),
            ..self
        }
    }

    fn rest(self, rest: String) -> Self {
        Self {
            rest: Some(rest),
            ..self
        }
    }

    pub fn line(&self) -> String {
        match &self.before {
            Some(before) => format!("{}: {before} -> {}", self.what, self.after),
            None => format!("{}: {}", self.what, self.after),
        }
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

pub fn finisher(who: Finisher) -> &'static str {
    match who {
        Finisher::Reviewer => "a reviewer",
        Finisher::Human => "you",
    }
}

/// `status` is that of the room of the change, if it is known. Without a `look` no time is
/// written.
pub fn facts(look: Option<&Look>, change: &NamedChange, status: Option<&Status>) -> Facts {
    use murmur_proto::Change;
    let now = status.map(|status| &status.settings);
    match change {
        Change::Approval { of, policy } => approval(of, *policy, status),
        Change::Timed {
            of, policy, ends, ..
        } => {
            let facts = approval(of, Some(*policy), status);
            let date = |at| look.map_or("at a time".into(), |look| look.time(at));
            let when = ends.words(date);
            Facts {
                after: format!("{}, {when}", facts.after),
                ..facts
            }
            .means("Then the setting from before counts again. murmur tells you before the end.")
        }
        Change::TimedOver { .. } | Change::TimedSeen { .. } => {
            Facts::new("A rule with an end", None, "is over")
        }
        Change::FirstLevel { level } => {
            Facts::new("How murmur checks new projects", None, level.words())
                .means("It counts for projects that come into the room from now on.")
        }
        Change::StartModel { tune } => {
            Facts::new("Model of new agents", None, clean(&tune.words()))
                .means("Agents that run now keep their model.")
        }
        Change::Limit { of, limits, .. } => {
            let before = now.map(|now| {
                let row = now.limits.iter().find(|row| row.of == *of);
                limit_words(row.map(|row| &row.limits))
            });
            let what = format!("Limits for {}", of.words());
            Facts::new(what, before.as_deref(), limit_words(Some(limits)))
                .means("At a limit an agent stops after its turn. Nothing is ended.")
        }
        Change::GoOn { agent, limit, .. } => {
            Facts::new(agent.to_string(), None, "goes on once").means(limit.title())
        }
        Change::Lead { agent } => {
            let before = status.and_then(|status| status.lead.as_ref());
            let before = before.map(ToString::to_string);
            Facts::new("The lead", before.as_deref(), agent.to_string()).means(format!(
                "{agent} then splits up work and gathers the results. It can allow nothing for \
                 you."
            ))
        }
        Change::StartLead { machine, .. } => {
            Facts::new("A new lead", None, format!("starts on {machine}")).means(format!(
                "A new Claude starts on {machine}, leads from then on and uses your Claude plan."
            ))
        }
        Change::Include { agent, .. } => {
            let what = format!("The policy of the room for {agent}");
            Facts::new(what, Some("does not count yet"), "counts").rest("all others.".into())
        }
        Change::Work { agent, project } => {
            let work = now.and_then(|now| work_of(now, agent));
            let before = work.map(|work| work.project.as_deref().map_or("none".into(), clean));
            let after = project.as_ref().map(|project| clean(&project.key));
            let mut means = Vec::new();
            if let Some(key) = &after {
                means.push(format!("It can then read and change the tasks in {key}."));
            }
            if let Some(left) = work.and_then(|work| work.project.as_deref()) {
                means.push(format!("It no longer reaches {}.", clean(left)));
            }
            Facts::new(
                format!("Project of {agent}"),
                before.as_deref(),
                after.unwrap_or("none".into()),
            )
            .means(means.join(" "))
        }
        Change::RoomTasks { on } => {
            Facts::new("Tasks", Some(on_off(!on)), on_off(*on)).means(match on {
                true => "The agents then work on tasks from Plane.",
                false => "The agents get no more tasks. What is in Plane stays there.",
            })
        }
        Change::RoomFinisher { finisher: who } => {
            let before = now.map(|now| finisher(now.finisher));
            Facts::new("Who finishes tasks", before, finisher(*who)).means(match who {
                Finisher::Human => "Each finished task then waits for you.",
                Finisher::Reviewer => "A task is then done without you once a reviewer accepts it.",
            })
        }
        Change::RoomLeadBegins { allowed } => {
            let (ask, begin) = ("ask you first", "the lead begins");
            let (before, after) = if *allowed { (ask, begin) } else { (begin, ask) };
            Facts::new("Tasks that others write", Some(before), after).means(match allowed {
                true => "Whoever can write in Plane can then set your agents to work.",
                false => "You are asked before one begins.",
            })
        }
        Change::Level {
            project,
            key,
            level,
            ..
        } => {
            let now = status.map(|status| &status.settings);
            let mut projects = now.into_iter().flat_map(|now| &now.projects);
            let before = projects.find(|one| one.id == *project);
            let before = before.map(|one| one.level.preset.word());
            let what = format!("How murmur checks {}", clean(key));
            Facts::new(what, before, level.preset.word()).means(level.preset.about())
        }
        Change::Pace {
            key, phase, rule, ..
        } => {
            let pace = status.and_then(|status| status.settings.pace_of(key));
            let what = format!("When agents write and test in {}", clean(key));
            match (phase, rule) {
                (Some(phase), _) => {
                    let before = pace.map(|pace| pace.phase.word());
                    Facts::new(what, before, phase.word()).means(phase.about())
                }
                (None, rule) => {
                    let before = pace.map(|pace| pace.rule.words());
                    let after = rule.unwrap_or_default().words();
                    Facts::new(what, before.as_deref(), after)
                        .means("murmur tells your agents. It cannot stop what they run.")
                }
            }
        }
        Change::Program {
            project,
            key,
            command,
        } => {
            let now = status.map(|status| &status.settings);
            let mut projects = now.into_iter().flat_map(|now| &now.projects);
            let before = projects.find(|one| one.id == *project);
            let word = |command: &Option<String>| {
                let command = command.as_deref().map(clean);
                command.map_or_else(|| "nothing".to_owned(), Into::into)
            };
            let before = before.map(|one| word(&one.program));
            let what = format!(
                "What agents run before they finish a task of {}",
                clean(key)
            );
            Facts::new(what, before.as_deref(), word(command)).means(match command {
                Some(_) => "murmur looks whether it ended well, and does not run it itself.",
                None => "Agents then finish tasks without it.",
            })
        }
        Change::Plane { address, .. } if address.is_empty() => {
            Facts::new("Plane", None, "no account in this room")
                .means("Its agents get no more tasks. They stay in Plane.")
        }
        Change::Projects { projects } => {
            let keys: Vec<_> = projects.iter().map(|one| clean(&one.key)).collect();
            let after = match keys.is_empty() {
                true => "only those of its agents".into(),
                false => keys.join(", "),
            };
            Facts::new("Projects of the room", None, after)
                .means("The lead and the agents see the tasks in them.")
        }
        Change::Plane {
            address, workspace, ..
        } => {
            let after = format!("{}, {}", clean(address), clean(workspace));
            Facts::new("Plane", None, after)
                .means("Tasks are then read from there and written to it.")
        }
        Change::You { person } => {
            let name = person.as_ref().map(|person| clean(&person.name));
            Facts::new("You in Plane", None, name.unwrap_or("nobody".into()))
                .means("Tasks of this account count as yours, and may begin without asking you.")
        }
        Change::MoveAgent { agent, room } => {
            let rooms = status.map(|status| status.rooms.iter());
            let mut rooms = rooms.into_iter().flatten();
            let name = rooms.find(|one| one.id == *room);
            let name = name.map_or("another room".into(), |room| room.name.to_string());
            Facts::new(agent.to_string(), None, format!("goes to {name}"))
                .means("Its roles and its project here end, and so do its open messages.")
        }
        Change::ForGuest {
            agent, name, wish, ..
        } => {
            let (after, means) = wish.words();
            Facts::new(agent.to_string(), None, after)
                .means(format!("{} asks for it. {means}", clean(name)))
        }
        Change::RenameRoom { name } => {
            let before = status.and_then(|status| status.room.as_ref());
            Facts::new("Name of the room", before.map(Label::as_str), name.as_str())
                .means("Everything in it stays. Others join with the new name.")
        }
        Change::Leave { machine } => Facts::new(machine.as_str(), None, "leaves the room")
            .means(format!("What {machine} has of this room is deleted there.")),
        Change::PlaneKey { machine } => {
            Facts::new("The key of Plane", None, format!("goes to {machine} too")).means(format!(
                "{machine} can then do in Plane all that the key allows. If you did not choose \
                 that, say no."
            ))
        }
        Change::Run { machine, .. } => {
            Facts::new(machine.as_str(), None, "runs one command for an agent")
        }
        Change::Typed { command, .. } => Facts::new("murmur then does", None, clean(command)),
    }
}

fn limit_words(limits: Option<&WorkLimits>) -> String {
    let lines = limits.map(WorkLimits::lines).unwrap_or_default();
    match lines.is_empty() {
        true => "nothing is set".into(),
        false => lines.join(", "),
    }
}

fn work_of<'a>(settings: &'a RoomSettings, agent: &Address) -> Option<&'a Work> {
    settings.agents.iter().find(|one| one.agent == *agent)
}

/// A policy, or what counts instead.
fn word(policy: Option<Policy>, none: &'static str) -> &'static str {
    policy.map_or(none, policy_name)
}

fn approval(
    of: &ApprovalOf<Address, Label>,
    policy: Option<Policy>,
    status: Option<&Status>,
) -> Facts {
    let agent = |address: &Address| {
        let machines = &status?.machines;
        let machine = machines.iter().find(|one| one.name == address.machine)?;
        machine.agents.iter().find(|one| one.name == address.agent)
    };
    let (what, before, none, rest) = match of {
        ApprovalOf::Machine(machine) => {
            let machines = status.map(|status| status.machines.iter());
            let mut machines = machines.into_iter().flatten();
            let known = machines.find(|one| one.name == *machine);
            // Only an agent without a policy of its own shows that of its machine.
            let mut agents = known.into_iter().flat_map(|machine| &machine.agents);
            let shown = agents.find(|agent| agent.policy.source != PolicySource::Agent);
            let is_set = |agent: &murmur_proto::AgentInfo| {
                (agent.policy.source == PolicySource::Machine).then_some(agent.policy.policy)
            };
            (
                format!("Messages to agents on {machine}"),
                shown.map(is_set),
                "the default, ask",
                "all others.".into(),
            )
        }
        ApprovalOf::Agent(address) => {
            let own = agent(address).map(|agent| {
                (agent.policy.source == PolicySource::Agent).then_some(agent.policy.policy)
            });
            (
                format!("Messages to {address}"),
                own,
                "as its machine",
                "all others.".into(),
            )
        }
        ApprovalOf::Room => (
            "Messages between the agents of the room".into(),
            status.map(|status| status.settings.approval),
            "not set",
            "agents with a policy of their own, and those of other Humans.".into(),
        ),
    };
    let before = before.map(|before| word(before, none));
    // The daemon says what it means that no one is asked.
    Facts::new(what, before, word(policy, none)).rest(rest)
}

const FLOWS: [(Policy, &str); 4] = [
    (Policy::Auto, "From then on, without asking you:"),
    (Policy::Inbox, "Without asking you, on its next turn:"),
    (Policy::Ask, "You are asked first:"),
    (Policy::Block, "No longer possible:"),
];

/// What the Human decides about: what differs, who can then write to whom, and what
/// stays as it is.
pub fn effects(look: &Look, facts: &Facts, outcome: Option<&Outcome>) -> String {
    let mut text = indent(&facts.line(), 2, look.width);
    let mut group = |title: &str, lines: Vec<String>| {
        if lines.is_empty() {
            return;
        }
        text += &format!("  {}\n", look.paint(Tone::Strong, title));
        for line in lines {
            let line = indent(&clean(&line), 6, look.width);
            text += &format!("    - {}", line.trim_start());
        }
    };
    let flows = outcome.map_or(&[][..], |outcome| &outcome.flows);
    for (policy, title) in FLOWS {
        let flows = flows.iter().filter(|flow| flow.after == policy);
        let line = |flow: &murmur_proto::Flow| {
            let from: Vec<_> = flow.from.iter().map(ToString::to_string).collect();
            format!("{} -> {}", from.join(", "), flow.to)
        };
        group(title, flows.map(line).collect());
    }
    let notes = outcome.map_or(&[][..], |outcome| &outcome.notes);
    let notes = facts.means.iter().chain(notes).cloned().collect();
    group("Good to know:", notes);
    if let Some(rest) = &facts.rest {
        text += &indent(&format!("Still as before: {rest}"), 2, look.width);
    }
    text
}
