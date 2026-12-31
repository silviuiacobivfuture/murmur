//! Things the Human asked for, and how their results are described.

use std::borrow::Cow;

use murmur_core::{Address, Label, Popups, Recipient};
use murmur_proto::{DialogReply, EntryId, NetChange, Reply, UpdateAnswer};

use crate::{
    look,
    manage::Manage,
    model::Model,
    outbox::Change,
    router::Routing,
    starting::Starting,
    text,
    views::{humans::invited, updates},
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Send(Recipient),
    /// A message that no agent has yet.
    TakeBack(EntryId),
    /// The same words once more.
    Again(EntryId),
    /// Other words in place of a message.
    Reword(Recipient),
    /// To this agent, which passes it on to a subagent.
    Through(EntryId, Address),
    /// A file on its way: whether it is fetched again. Else it stops.
    Transfer {
        name: String,
        again: bool,
    },
    Answer(EntryId, Address),
    /// Of this machine, or of all.
    Update(Option<Label>),
    Restart(Address),
    /// Who leads the work of the room.
    Lead(Address),
    /// Something another machine may have to carry out.
    Change(Change),
    RenameMachine {
        from: Label,
        to: Label,
    },
    /// Holds the name for display only.
    Save(String),
    ShareFiles(u64),
    ContinuePaste,
    ForgetPaste,
    Web(bool),
    Popups(Popups),
    FastSending(bool),
    /// Of what this machine keeps.
    Limits,
    /// What the Human does to a task. `None` for a new one.
    Task {
        key: Option<String>,
        said: &'static str,
    },
    RefreshTasks,
    PlaneOff,
    AnswerUpdate {
        version: String,
        answer: UpdateAnswer,
        is_new: bool,
    },
    LookForUpdates(bool),
    CheckUpdates,
    Net(NetChange),
    Pair,
    Revoke(Label),
    RemoveMachine(Label),
    /// Of another Human, or of a machine of this one.
    Invite(Option<Label>),
    CancelInvitation(Option<Label>),
    /// Of somebody else, to their room.
    Accept,
    NameHuman(Label),
    RemoveHuman(Label),
    Unlock,
    SetPin(PinChange),
    /// What Claude Code asked for this agent.
    Dialog {
        dialog: EntryId,
        agent: String,
        reply: DialogReply,
    },
    /// Asks whether a machine gets a role, which is named here.
    Role {
        to: Label,
        role: String,
    },
    AnswerRole {
        id: EntryId,
        to: Label,
        role: String,
        allow: bool,
    },
    CancelRole(EntryId),
    MainOrder,
    /// A new lead on this machine.
    Start(Label),
    /// For the lead to come back.
    Wait,
    /// Whether a Claude may be started on this machine.
    AllowStart(Label, bool),
    /// What is open on the machines of the Human.
    Permits,
    /// One yes for what the other machines may do on one, or its end.
    Permit {
        machine: Label,
        allowed: bool,
    },
    /// Rooms, names and what waits for a yes.
    Manage(Box<Manage>),
    /// A message for which murmur finds the agent.
    Router(Routing),
    /// Agents that start or stop, and words for a subagent.
    Starting(Starting),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinChange {
    Set,
    Change,
    Remove,
    /// A new one, with the room password in place of the old one.
    Forgot,
}

impl Action {
    /// What failed, as the start of the error.
    pub fn failed(&self) -> String {
        match self {
            Self::Send(to) => format!("The message to {to} was not sent. Your text is kept"),
            Self::TakeBack(_) => "Your message was not taken back".into(),
            Self::Again(_) => "Your message was not sent again".into(),
            Self::Reword(_) => "Your message was not changed. Your text is kept".into(),
            Self::Through(_, agent) => format!("{agent} did not get your message"),
            Self::Transfer { name, again: true } => format!("{name} is not fetched again"),
            Self::Transfer { name, .. } => format!("{name} was not stopped"),
            Self::Answer(_, agent) => format!("{agent} did not get your answer. Your text is kept"),
            Self::Update(Some(machine)) => format!("{machine} was not asked to update"),
            Self::Update(None) => "The machines were not asked to update".into(),
            Self::Restart(agent) => format!("{agent} was not restarted"),
            Self::Lead(agent) => format!("{agent} did not become the lead"),
            Self::Change(Change::Decide { from, .. }) => {
                format!("The message from {from} was not answered")
            }
            Self::Change(Change::Policy { whose, .. }) => {
                format!("The policy of {whose} was not changed")
            }
            Self::Change(Change::Dismiss { agent, .. }) => format!("{agent} was not removed"),
            Self::RenameMachine { from, .. } => format!("{from} was not renamed"),
            Self::Save(name) => format!("{name} was not saved"),
            Self::ShareFiles(_) => "The files were not put on the clipboard".into(),
            Self::ContinuePaste => "The paste did not continue".into(),
            Self::ForgetPaste => "The interrupted paste is still kept".into(),
            Self::Popups(_) => "The notifications are unchanged".into(),
            Self::FastSending(_) => "The way of sending is unchanged".into(),
            Self::Limits => "The storage limits are unchanged".into(),
            Self::Task { key: Some(key), .. } => format!("{key} is unchanged"),
            Self::Task { .. } => "The task was not created".into(),
            Self::RefreshTasks => "murmur did not look in Plane".into(),
            Self::PlaneOff => "Plane is still connected".into(),
            Self::AnswerUpdate { .. } => "murmur keeps asking about the new version".into(),
            Self::LookForUpdates(_) => "Looking for new versions is unchanged".into(),
            Self::CheckUpdates => "murmur could not look for a new version".into(),
            Self::Net(NetChange::Use { net }) => format!("This machine did not switch to {net}"),
            Self::Net(_) => "The trusted nets are unchanged".into(),
            Self::Web(true) => "The web page was not turned on".into(),
            Self::Web(false) => "The web page was not turned off".into(),
            Self::Pair => "No pairing code was created".into(),
            Self::Revoke(phone) => format!("{phone} was not removed"),
            Self::RemoveMachine(machine) => format!("{machine} was not removed"),
            Self::Invite(_) => "No invitation was created".into(),
            Self::CancelInvitation(whom) => {
                format!("The invitation for {} still works", invited(whom.as_ref()))
            }
            Self::Accept => "This machine did not join the room".into(),
            Self::NameHuman(_) => "Your name is unchanged".into(),
            Self::RemoveHuman(human) => format!("{human} was not removed"),
            Self::Unlock => "The window stays locked".into(),
            Self::SetPin(_) => "The PIN is unchanged".into(),
            Self::Dialog { agent, .. } => format!("Your answer to {agent} was not used"),
            Self::Role { to, role } => format!("{to} was not proposed as {role}"),
            Self::AnswerRole { to, .. } => format!("Your answer about {to} did not count"),
            Self::CancelRole(_) => "The request was not withdrawn".into(),
            Self::MainOrder => "The order is unchanged".into(),
            Self::Start(machine) => format!("No lead was started on {machine}"),
            Self::Wait => "murmur keeps asking about the lead".into(),
            Self::AllowStart(..) => "Whether Claude may start here is unchanged".into(),
            Self::Permits => "What is allowed on your machines is not known".into(),
            Self::Permit { machine, .. } => format!("What is allowed on {machine} is unchanged"),
            Self::Manage(manage) => manage.failed(),
            Self::Router(routing) => routing.failed(),
            Self::Starting(starting) => starting.failed(),
        }
    }

    pub fn succeeded(&self, model: &Model, reply: &Reply) -> String {
        match self {
            Self::Send(to) => sent(model, to, reply),
            Self::TakeBack(_) => "Taken back. The agent does not get it".into(),
            Self::Again(_) | Self::Reword(_) => again(model, reply),
            Self::Through(_, agent) => format!("Sent to {agent}, which passes it on"),
            Self::Transfer { name, again: true } => format!("Fetching the rest of {name}"),
            Self::Transfer { name, .. } => format!("Stopped {name}"),
            Self::Answer(_, agent) => format!("Answered {agent}"),
            Self::Update(Some(machine)) => format!("Asked {machine} to update"),
            Self::Update(None) => "Asked every machine to update".into(),
            Self::Restart(agent) => format!("Restarting {agent}"),
            Self::Lead(agent) => format!("{agent} is the lead now"),
            Self::Change(Change::Decide { from, allow, .. }) => match allow {
                true => format!("Allowed the message from {from}"),
                false => format!("Denied the message from {from}"),
            },
            Self::Change(Change::Policy { whose, policy, .. }) => {
                let word = policy.map_or("inherited".into(), |policy| look::policy(policy).word);
                format!("Policy of {whose}: {}", word.to_lowercase())
            }
            Self::Change(Change::Dismiss { agent, .. }) => {
                format!("Removed {agent} from the room")
            }
            Self::RenameMachine { from, to } => format!("Renamed {from} to {to}"),
            Self::Save(name) => match reply {
                Reply::Saved { path } => format!("Saved {}", show_path(path)),
                _ => format!("Saved {name}"),
            },
            Self::ShareFiles(count) => format!(
                "Put {} on the shared clipboard",
                text::plural(*count, "file", "files")
            ),
            Self::ContinuePaste => "The paste continues".into(),
            Self::ForgetPaste => "Gave up the interrupted paste".into(),
            Self::Popups(popups) => format!("Notifications: {popups}"),
            Self::FastSending(true) => "Faster sending is on".into(),
            Self::FastSending(false) => "Faster sending is off".into(),
            Self::Limits => "Storage limits changed".into(),
            Self::Task {
                key: Some(key),
                said,
            } => format!("{said} {key}"),
            Self::Task { said, .. } => (*said).into(),
            Self::RefreshTasks => "Looking in Plane".into(),
            Self::PlaneOff => "Plane is disconnected".into(),
            Self::AnswerUpdate {
                version,
                answer,
                is_new,
            } => updates::answered(version, *answer, *is_new),
            Self::LookForUpdates(true) => "murmur looks once a day".into(),
            Self::LookForUpdates(false) => "murmur does not look any more".into(),
            Self::CheckUpdates => updates::checked(reply),
            Self::Net(change) => net(change),
            Self::Web(true) => "The web page is on".into(),
            Self::Web(false) => "The web page is off".into(),
            Self::Pair => "Pairing code created".into(),
            Self::Revoke(phone) => format!("Removed the device {phone}"),
            Self::RemoveMachine(machine) => format!("Removed {machine} from the room"),
            Self::Invite(whom) => format!("Invited {}", invited(whom.as_ref())),
            Self::CancelInvitation(whom) => {
                format!(
                    "The invitation for {} does not work any more",
                    invited(whom.as_ref())
                )
            }
            Self::Accept => match reply {
                Reply::Status(murmur_proto::Status {
                    room: Some(name), ..
                }) => format!("This machine is in the room {name} now"),
                _ => "This machine joined the room".into(),
            },
            Self::NameHuman(name) => format!("The others in this room see you as {name} now"),
            Self::RemoveHuman(human) => format!("Removed {human} from the room"),
            Self::Unlock => "Unlocked".into(),
            Self::SetPin(PinChange::Set) => "PIN set".into(),
            Self::SetPin(PinChange::Change | PinChange::Forgot) => "PIN changed".into(),
            Self::SetPin(PinChange::Remove) => "PIN removed".into(),
            Self::Dialog { agent, reply, .. } => match reply {
                DialogReply::Picks(_) => format!("Answered {agent}"),
                DialogReply::Allow(true) => format!("Allowed it for {agent}"),
                DialogReply::Allow(false) => format!("Denied it to {agent}"),
            },
            Self::Role { .. } => "Asked. Now accept it above, or nothing moves".into(),
            Self::AnswerRole {
                to, role, allow, ..
            } => {
                let word = if *allow { "Accepted" } else { "Refused" };
                format!("{word}: {to} as {role}")
            }
            Self::CancelRole(_) => "Request withdrawn. Nothing moves".into(),
            Self::MainOrder => "Order changed".into(),
            Self::Start(machine) => format!("Starting a new lead on {machine}"),
            Self::Wait => "Waiting for the lead".into(),
            Self::AllowStart(machine, true) => format!("A Claude may start on {machine}"),
            Self::AllowStart(machine, false) => format!("No Claude starts on {machine}"),
            Self::Permits => String::new(),
            Self::Permit { machine, allowed } => match allowed {
                true => format!("Your other machines can work on {machine}"),
                false => format!("Your other machines cannot work on {machine} any more"),
            },
            Self::Manage(manage) => manage.succeeded(reply),
            Self::Router(routing) => routing.succeeded(),
            Self::Starting(starting) => starting.succeeded(),
        }
    }
}

fn net(change: &NetChange) -> String {
    match change {
        NetChange::Add { name } => format!("{name} is a trusted net now"),
        NetChange::Rename { net, name } => format!("Renamed the net {net} to {name}"),
        NetChange::Remove { net } => format!("{net} is no longer trusted"),
        NetChange::Allow {
            net,
            machine,
            allowed: true,
        } => format!("{machine} may work on {net} now"),
        NetChange::Allow { net, machine, .. } => format!("Took {machine} off {net}"),
        NetChange::Move { net } => {
            format!("The room belongs to {net} now. Switch each machine to it")
        }
        NetChange::Use { net } => format!("This machine is on {net} now"),
    }
}

/// How a message fares that was written again.
fn again(model: &Model, reply: &Reply) -> String {
    match reply {
        Reply::Sent { messages } => match messages.as_slice() {
            [one] => sent(model, &Recipient::Agent(one.to.clone()), reply),
            many => format!(
                "Sent again to {}",
                text::plural(many.len() as u64, "agent", "agents")
            ),
        },
        _ => "Sent again".into(),
    }
}

fn sent(model: &Model, to: &Recipient, reply: &Reply) -> String {
    let Reply::Sent { messages } = reply else {
        return format!("Sent to {to}");
    };
    match messages.as_slice() {
        [] => format!("Nobody received it: no agent is in {to}"),
        [one] => format!(
            "To {}: {}",
            one.to,
            model.delivery(one.state, &one.to).0.word.to_lowercase()
        ),
        many => {
            let mut counts: Vec<(Cow<'static, str>, u64)> = Vec::new();
            for message in many {
                let word = model.delivery(message.state, &message.to).0.word;
                match counts.iter_mut().find(|(known, _)| *known == word) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((word, 1)),
                }
            }
            let parts: Vec<_> = counts
                .iter()
                .map(|(word, count)| format!("{count} {}", word.to_lowercase()))
                .collect();
            format!("To {to}: {}", parts.join(", "))
        }
    }
}

pub fn show_path(path: &std::path::Path) -> String {
    text::one_line(&path.display().to_string(), 200)
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::MachineId;
    use murmur_proto::{Delivery, EntryId, Sent};

    #[test]
    fn a_message_to_a_group_counts_each_state() {
        let messages = [Delivery::Delivered, Delivery::Queued, Delivery::Delivered]
            .into_iter()
            .map(|state| Sent {
                id: EntryId {
                    author: MachineId([0; 32]),
                    sequence: 1,
                },
                to: "a@b".parse().unwrap(),
                state,
            })
            .collect();
        let text = Action::Send("@web".parse().unwrap())
            .succeeded(&Model::new(), &Reply::Sent { messages });
        assert_eq!(text, "To @web: 2 delivered, 1 queued");
    }
}
