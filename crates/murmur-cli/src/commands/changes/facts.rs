//! What a change is about, in the same words as in the window and on the page.

use murmur_core::{Address, Label, Policy, PolicySource};
use murmur_proto::{
    ApprovalOf, Author, ChangeInfo, Finisher, NamedChange, Outcome, Status, TeamSettings,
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

pub fn settings<'a>(status: &'a Status, team: &Label) -> Option<&'a TeamSettings> {
    let team = status.teams.iter().find(|one| one.name == *team)?;
    team.settings.as_ref()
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
    let now = |team: &Label| status.and_then(|status| settings(status, team));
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
        Change::Member {
            team,
            agent,
            member,
            ..
        } => {
            let (out, within) = ("not in it", "member");
            let (before, after) = if *member {
                (out, within)
            } else {
                (within, out)
            };
            Facts::new(format!("{agent} in @{team}"), Some(before), after)
                .rest(format!("everybody outside @{team}."))
        }
        Change::Team { team, patch } if patch.deleted => {
            Facts::new(format!("Team @{team}"), Some("there"), "deleted")
                .means("Its texts, roles and settings are gone. The messages stay.")
        }
        Change::Team { team, patch } => match &patch.name {
            Some(name) => {
                let before = format!("@{team}");
                Facts::new("Name of the team", Some(&before), format!("@{name}"))
            }
            None => Facts::new(format!("Team @{team}"), None, "other texts or roles"),
        },
        Change::Tasks { team, on } => {
            let means = match on {
                true => format!("Agents of @{team} then work on tasks from Plane."),
                false => {
                    format!("Agents of @{team} get no more tasks. What is in Plane stays there.")
                }
            };
            Facts::new(format!("Tasks of @{team}"), Some(on_off(!on)), on_off(*on)).means(means)
        }
        Change::Project { team, key, on, .. } => {
            let key = clean(key);
            let means = match on {
                true => format!("Agents of @{team} can then read and change the tasks in {key}."),
                false => format!("Agents of @{team} no longer reach {key}."),
            };
            let what = format!("Project {key} for @{team}");
            Facts::new(what, Some(on_off(!on)), on_off(*on)).means(means)
        }
        Change::Finisher {
            team,
            finisher: who,
        } => {
            let before = now(team).map(|now| finisher(now.finisher));
            let what = format!("Who finishes tasks of @{team}");
            Facts::new(what, before, finisher(*who)).means(match who {
                Finisher::Human => "Each finished task then waits for you.",
                Finisher::Reviewer => "A task is then done without you once a reviewer accepts it.",
            })
        }
        Change::LeadBegins { team, allowed } => {
            let (ask, begin) = ("ask you first", "the lead begins");
            let (before, after) = if *allowed { (ask, begin) } else { (begin, ask) };
            let what = format!("Tasks that others write for @{team}");
            Facts::new(what, Some(before), after).means(match allowed {
                true => "Whoever can write in Plane can then set your agents to work.",
                false => "You are asked before one begins.",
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
                .means("It leaves its teams here, and its open messages end.")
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
                 the main machine, or to be it. Say no if you did not choose that."
            ))
        }
    }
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
    let set = |team: &Label| status.and_then(|status| settings(status, team));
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
        ApprovalOf::Team(team) => (
            format!("Approvals in @{team}"),
            set(team).map(|now| now.approval),
            "not set",
            format!("everybody outside @{team}."),
        ),
        ApprovalOf::Member { team, agent } => {
            let own = set(team).map(|now| {
                let mut members = now.members.iter();
                members
                    .find(|one| one.agent == *agent)
                    .and_then(|one| one.approval)
            });
            (
                format!("{agent} in @{team}"),
                own,
                "as the team",
                format!("everybody outside @{team}."),
            )
        }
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
    match &info.by {
        Author::Agent(agent) => format!("{agent}@{} asks for a change", info.machine),
        Author::Human => "You asked for a change".into(),
        Author::Somebody => format!("Somebody on {} asks for a change", info.machine),
    }
}

/// In one line, for lists.
pub fn title(info: &ChangeInfo, status: Option<&Status>) -> String {
    let what = match &info.change {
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
