//! What a change is about, in the same words as in the window and on the page.

use murmur_core::{Address, Label, Policy, PolicySource};
use murmur_proto::{
    ApprovalOf, Author, ChangeInfo, Finisher, NamedChange, Outcome, RoomSettings, Status, Work,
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

/// `status` is that of the room of the change, if it is known.
pub fn facts(change: &NamedChange, status: Option<&Status>) -> Facts {
    use murmur_proto::Change;
    let now = status.map(|status| &status.settings);
    match change {
        Change::Approval { of, policy } => approval(of, *policy, status),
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
        Change::Plane { address, workspace } => {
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
                "{machine} can then do in Plane all that the key allows. It is to stand in for \
                 the main machine, or to be it. If you did not choose that, say no."
            ))
        }
        Change::Run { machine, .. } => {
            Facts::new(machine.as_str(), None, "runs one command for an agent")
        }
        Change::Typed { command, .. } => Facts::new("murmur then does", None, clean(command)),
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

/// "api@desk asks for a change", and the same for the others.
pub fn wisher(info: &ChangeInfo) -> String {
    if matches!(info.change, Some(murmur_proto::Change::Typed { .. })) {
        return match &info.by {
            Author::Agent(agent) => format!("Typed in {agent}@{}", info.machine),
            _ => format!("Typed in a Claude on {}", info.machine),
        };
    }
    match &info.by {
        Author::Agent(agent) => format!("{agent}@{} asks for a change", info.machine),
        Author::Human => "You asked for a change".into(),
        Author::Somebody => format!("Somebody on {} asks for a change", info.machine),
    }
}

/// In one line, for lists.
pub fn title(info: &ChangeInfo, status: Option<&Status>) -> String {
    let what = match &info.change {
        Some(murmur_proto::Change::Typed { command, .. }) => clean(command),
        Some(change) => facts(change, status).line(),
        None => "only a newer murmur can show it".into(),
    };
    format!("{}: {what}", wisher(info))
}

/// All about a change that waits.
pub fn card(look: &Look, info: &ChangeInfo, status: Option<&Status>, id: &str) -> String {
    let mut text = format!(
        "{}  {}\n",
        look.paint(Tone::Warn, &format!("? {}", wisher(info))),
        look.paint(Tone::Strong, id)
    );
    text += &format!("  At {}\n", look.time(info.at));
    match &info.change {
        Some(change) => {
            text += &effects(look, &facts(change, status), info.outcome.as_ref());
        }
        None => {
            let words = "This machine cannot show it. Update murmur here, or say no.";
            text += &indent(words, 2, look.width);
        }
    }
    // In one paragraph, or its lines could pass for those around it.
    let why = clean(&info.why);
    if !why.trim().is_empty() {
        text += &indent(
            &format!("Why, as they say: “{}”", why.trim()),
            2,
            look.width,
        );
    }
    if let Some(blocked) = &info.blocked {
        let words = format!(
            "A yes is not possible now: {}. Fix: {}.",
            clean(&blocked.message),
            clean(&blocked.fix)
        );
        text += &look.paint(Tone::Bad, &indent(&words, 2, look.width));
    }
    text
}
