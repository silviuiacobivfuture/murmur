//! The words of the history, each after who did it: "allowed a message from …".

use murmur_core::{Policy, show_command};
use murmur_proto::{
    ApprovalOf, Ask, Change, ContextEnd, ContextEvent, DialogReply, EntryId, Event, Finisher,
    LeadStep, Order, PastKind, Preset, Role, RoomPatch, UpdateAnswer,
};

use super::say::{Said, quoted, said, with};
use crate::Engine;

fn verb(allow: bool) -> &'static str {
    if allow { "allowed" } else { "said no to" }
}

fn policy_word(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => "Ask",
        Policy::Auto => "Auto",
        Policy::Inbox => "Inbox",
        Policy::Block => "Block",
    }
}

impl Engine {
    /// `None` for what is no decision and no change, such as a message.
    pub(super) fn said(&self, event: &Event) -> Option<Said> {
        use PastKind::{Agent, Decision, Room};
        let name = |machine| {
            let name = self.members.name(machine);
            name.map_or("a machine that left".to_owned(), |name| name.to_string())
        };
        match event {
            Event::Message(message) => {
                let Some(Event::Question(question)) = self.asked_before(message.reply_to?) else {
                    return None;
                };
                let what = format!("answered {}", quoted(&question.text));
                matches!(message.from, murmur_proto::Sender::User)
                    .then(|| with(Decision, what, &message.text))?
            }
            Event::Decision { message, allow } => {
                let Some(Event::Message(sent)) = self.asked_before(*message) else {
                    return said(Decision, format!("{} a message", verb(*allow)));
                };
                let from = self.past_sender(*message, &sent.from);
                let what = format!("{} a message from {from} to {}", verb(*allow), sent.to);
                with(Decision, what, &sent.text)
            }
            Event::DialogAnswer { dialog, reply } => self.said_of_dialog(*dialog, reply),
            Event::ChangeAsked { by, why, change } => {
                // What the Human does themselves is told once, with their yes.
                if !matches!(by, murmur_proto::Author::Agent(_)) {
                    return None;
                }
                let what = self.change_words(&change.read().ok()?);
                with(Room, format!("asked: {what}"), why)
            }
            Event::ChangeAnswered { request, allow, .. } => {
                let asked = self.asked_before(*request);
                let Some(Event::ChangeAsked { by, change, .. }) = asked else {
                    return said(Decision, format!("{} a change", verb(*allow)));
                };
                let what = change.read().ok();
                let what = what.map_or("a change".to_owned(), |change| self.change_words(&change));
                match by {
                    murmur_proto::Author::Agent(agent) => {
                        let from = self.past_sender(*request, &murmur_proto::Sender::Agent(agent));
                        said(
                            Decision,
                            format!("{} what {from} asked: {what}", verb(*allow)),
                        )
                    }
                    _ if *allow => said(Room, format!("changed: {what}")),
                    _ => None,
                }
            }
            Event::RoleAnswered { request, allow, .. } => {
                let Some(Event::RoleAsked { role, to, .. }) = self.asked_before(*request) else {
                    return said(Decision, format!("{} a move of a role", verb(*allow)));
                };
                let to = name(to);
                let what = match role {
                    Role::Main => format!("{to} as the main machine"),
                    Role::Lead => format!("{to} as the place for new leads"),
                };
                said(Decision, format!("{} {what}", verb(*allow)))
            }
            Event::UpdateAnswered { version, answer } => {
                let verb = match answer {
                    UpdateAnswer::Later => "put off",
                    UpdateAnswer::Skip => "skipped",
                };
                said(Decision, format!("{verb} the update to {version}"))
            }
            Event::Order { machine, order } => {
                let machine = name(*machine);
                match order {
                    Order::Update => said(Room, format!("asked {machine} to update murmur")),
                    Order::Restart(agent) => {
                        said(Agent, format!("asked to start {agent}@{machine} again"))
                    }
                    Order::Start { .. } => said(Agent, format!("asked {machine} to start a lead")),
                }
            }
            Event::Lead { machine, agent } => {
                said(Agent, format!("made {agent}@{} the lead", name(*machine)))
            }
            Event::LeadStep(step) => match step.read().ok()? {
                LeadStep::Takes { agent, started, .. } => {
                    let how = match started {
                        true => "started as the new lead",
                        false => "took over as the lead",
                    };
                    said(Agent, format!("let {agent} lead, which {how}"))
                }
                LeadStep::Starts { .. } => said(Agent, "began to start a new lead"),
                // The removal itself is the next entry.
                LeadStep::Renamed { .. }
                | LeadStep::Removed { .. }
                | LeadStep::Placed { .. }
                | LeadStep::Kept { .. } => None,
            },
            Event::RouterSet(set) => match set.read().ok()?.on {
                true => said(Room, "turned the router on"),
                false => said(Room, "turned the router off"),
            },
            Event::PolicySet {
                machine,
                agent,
                policy,
            } => {
                let machine = name(*machine);
                let whom = match agent {
                    Some(agent) => format!("{agent}@{machine}"),
                    None => format!("the agents on {machine}"),
                };
                said(
                    Agent,
                    match policy {
                        Some(policy) => {
                            format!("set the policy of {whom} to {}", policy_word(*policy))
                        }
                        None => format!("removed the policy of {whom}"),
                    },
                )
            }
            Event::AgentDismissed { machine, agent } => {
                said(Agent, format!("removed {agent}@{}", name(*machine)))
            }
            Event::AgentRenamed { from, to, .. } => {
                said(Agent, format!("gave the agent {from} the name {to}"))
            }
            Event::MachineJoined { name, .. } => said(Room, format!("let {name} into the room")),
            Event::MachineRemoved { machine, .. } => {
                said(Room, format!("removed {} from the room", name(*machine)))
            }
            Event::MachineRenamed { name, .. } => {
                said(Room, format!("gave a machine the name {name}"))
            }
            Event::HumanNamed { human, name } => said(
                Room,
                match human {
                    None => format!("took the name {name} in this room"),
                    Some(_) => format!("invited {name}"),
                },
            ),
            Event::RoomRenamed { name } => said(Room, format!("renamed the room to {name}")),
            Event::RoomSet { patch, .. } => {
                said(Room, format!("changed {}", room_words(&patch.read().ok()?)))
            }
            Event::RoomMoved { net } => said(
                Room,
                format!("moved the room to the network {}", net.tailnet),
            ),
            Event::NetNamed { net, name } => {
                let verb = if name.is_some() {
                    "trusts"
                } else {
                    "no longer trusts"
                };
                said(Room, format!("{verb} the network {}", net.tailnet))
            }
            Event::Main { page: false, .. } => said(Room, "turned the page off"),
            Event::Main { main, .. } => {
                said(Room, format!("made {} the main machine", name(*main)))
            }
            Event::LeadPlace { machine } => {
                said(Room, format!("lets new leads start on {}", name(*machine)))
            }
            Event::Phone { name: phone, .. } => said(
                Room,
                match phone {
                    Some(phone) => format!("added the phone {phone}"),
                    None => "removed a phone".into(),
                },
            ),
            Event::Template { name, body } => {
                let verb = if body.is_some() { "saved" } else { "deleted" };
                said(Room, format!("{verb} the template {name}"))
            }
            Event::Context(event) => self.said_of_text(event),
            _ => None,
        }
    }

    fn said_of_dialog(&self, dialog: EntryId, reply: &DialogReply) -> Option<Said> {
        let verb = match reply {
            DialogReply::Picks(_) => "answered",
            DialogReply::Allow(allow) => verb(*allow),
        };
        let Some(Event::Dialog(asked)) = self.asked_before(dialog) else {
            return said(PastKind::Decision, format!("{verb} a question of an agent"));
        };
        let from = murmur_proto::Sender::Agent(asked.from);
        let from = self.past_sender(dialog, &from);
        match asked.ask {
            Ask::Questions(all) => {
                let first = all.first().map_or(String::new(), |one| quoted(&one.text));
                said(PastKind::Decision, format!("{verb} {from}: {first}"))
            }
            Ask::Permission(permission) => {
                let what = format!("{verb} a use of {} by {from}", permission.tool);
                with(PastKind::Decision, what, &permission.detail)
            }
        }
    }

    fn said_of_text(&self, event: &ContextEvent) -> Option<Said> {
        use PastKind::{Decision, Room};
        match event {
            ContextEvent::Set(entry) => {
                let of = entry.read().ok()?.agent;
                let of = of.map_or("all agents".into(), |agent| self.past_agent(&agent));
                said(Room, format!("changed the text for {of}"))
            }
            ContextEvent::Shown { .. } => None,
            ContextEvent::Wished { of, .. } => {
                let of = match of {
                    murmur_proto::ContextOf::Global => "all agents".into(),
                    murmur_proto::ContextOf::Room => "this room".into(),
                    murmur_proto::ContextOf::Agent(agent) => self.past_agent(agent),
                };
                said(Room, format!("proposed a text for {of}"))
            }
            ContextEvent::Answered { answer, .. } => {
                let answer = answer.read().ok()?;
                let verb = match answer.how {
                    ContextEnd::Accepted => "accepted",
                    _ => "closed",
                };
                with(
                    Decision,
                    format!("{verb} a proposal for a text"),
                    &answer.note,
                )
            }
        }
    }

    pub(super) fn change_words(&self, change: &Change) -> String {
        let machine = |machine| {
            let name = self.members.name(machine);
            name.map_or("a machine that left".to_owned(), |name| name.to_string())
        };
        match change {
            Change::Approval { of, policy } => {
                let of = match of {
                    ApprovalOf::Machine(one) => format!("the agents on {}", machine(*one)),
                    ApprovalOf::Agent(agent) => self.past_agent(agent),
                    ApprovalOf::Room => "all agents of the room".into(),
                };
                match policy {
                    Some(policy) => format!("policy of {of}: {}", policy_word(*policy)),
                    None => format!("no policy of its own for {of}"),
                }
            }
            Change::Timed { .. }
            | Change::TimedOver { .. }
            | Change::TimedSeen { .. }
            | Change::FirstLevel { .. }
            | Change::StartModel { .. }
            | Change::Limit { .. }
            | Change::GoOn { .. } => self.bound_words(change),
            Change::Lead { agent } => format!("{} leads", self.past_agent(agent)),
            Change::StartLead { machine: on, .. } => format!("start a lead on {}", machine(*on)),
            Change::Include { agent, .. } => {
                let agent = self.past_agent(agent);
                format!("the policy of the room counts for {agent}")
            }
            Change::Work { agent, project } => {
                let agent = self.past_agent(agent);
                match project {
                    Some(project) => format!("{agent} works in {}", project.key),
                    None => format!("{agent} has no project"),
                }
            }
            Change::RoomTasks { on } => format!("tasks {}", if *on { "on" } else { "off" }),
            Change::RoomFinisher { finisher } => match finisher {
                Finisher::Human => "only you finish tasks",
                Finisher::Reviewer => "a reviewer can finish tasks",
            }
            .into(),
            Change::RoomLeadBegins { allowed } => match allowed {
                true => "the lead may begin tasks of others",
                false => "the lead asks before it begins tasks of others",
            }
            .into(),
            Change::Level { key, level, .. } => {
                let checks = level
                    .on()
                    .iter()
                    .map(|check| check.word())
                    .collect::<Vec<_>>();
                match level.preset {
                    Preset::Own if checks.is_empty() => format!("checks of {key}: none"),
                    Preset::Own => format!("checks of {key}: {}", checks.join(", ")),
                    preset => format!("checks of {key}: {}", preset.word()),
                }
            }
            Change::Pace {
                key,
                phase,
                rule,
                murmur,
                ..
            } => match (phase, rule) {
                (Some(phase), _) if *murmur => {
                    format!("{key} goes to the phase {} by itself", phase.word())
                }
                (Some(phase), _) => format!("{key} goes to the phase {}", phase.word()),
                _ => format!("when agents write and test in {key}"),
            },
            Change::Program { key, command, .. } => match command {
                Some(command) => format!("check command of {key}: {}", show_command(command)),
                None => format!("no check command for {key}"),
            },
            Change::Plane { address, .. } if address.is_empty() => "the room has no Plane".into(),
            Change::Plane { address, .. } => format!("Plane is at {address}"),
            Change::Projects { projects } => {
                let keys: Vec<_> = projects.iter().map(|one| one.key.as_str()).collect();
                match keys.is_empty() {
                    true => "the room has no projects of its own".into(),
                    false => format!("the projects are {}", keys.join(", ")),
                }
            }
            Change::You { .. } => "who you are in Plane".into(),
            Change::MoveAgent { agent, .. } => {
                format!("{} goes to another room", self.past_agent(agent))
            }
            Change::ForGuest {
                agent, name, wish, ..
            } => format!("{} {}, for {name}", self.past_agent(agent), wish.words().0),
            Change::RenameRoom { name } => format!("the room is called {name}"),
            Change::Leave { machine: one } => format!("{} leaves the room", machine(*one)),
            Change::PlaneKey { machine: one } => format!("{} has the key of Plane", machine(*one)),
            Change::Run {
                machine: on,
                command,
                ..
            } => format!("run on {}: {}", machine(*on), show_command(command)),
            Change::Typed {
                machine: on,
                command,
                ..
            } => format!(
                "typed in a Claude on {}: {}",
                machine(*on),
                show_command(command)
            ),
        }
    }
}

fn room_words(patch: &RoomPatch) -> String {
    let all = [
        (patch.purpose.is_some(), "what the room is for"),
        (patch.done.is_some(), "what done means"),
        (patch.rules.is_some(), "the text of the room"),
        (patch.language.is_some(), "the language of tasks"),
        (!patch.roles.is_empty(), "the roles of agents"),
    ];
    let all = all.iter().filter(|(is_there, _)| *is_there);
    let all: Vec<_> = all.map(|(_, what)| *what).collect();
    match all.is_empty() {
        true => "the room".into(),
        false => all.join(", "),
    }
}
