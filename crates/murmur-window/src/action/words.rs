//! What is said when something failed, and when it worked.

use super::*;
use super::{
    net::net,
    sent::{again, sent},
};
use crate::{
    look,
    model::Model,
    views::{humans::invited, updates},
};
use murmur_proto::{PageAsk, Reply};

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
            Self::Answer(_, agent, _) => {
                format!("{agent} did not get your answer. Your text is kept")
            }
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
            Self::Sounds(sounding) => sounding.failed(),
            Self::FastSending(_) => "The way of sending is unchanged".into(),
            Self::Limits => "The storage limits are unchanged".into(),
            Self::Task { key: Some(key), .. } => format!("{key} is unchanged"),
            Self::Task { .. } | Self::NewTask { .. } => "The task was not created".into(),
            Self::GiveNew { key, .. } => format!("{key} is there, but nobody has it yet"),
            Self::Level { key, .. } => format!("The checks of {key} are unchanged"),
            Self::RefreshTasks => "murmur did not look in Plane".into(),
            Self::Plane(tied) => tied.failed(),
            Self::AnswerUpdate { .. } => "murmur keeps asking about the new version".into(),
            Self::LookForUpdates(_) => "Looking for new versions is unchanged".into(),
            Self::AgentsReadLog(_) => "Whether agents may read the log is unchanged".into(),
            Self::StartWindows(_) => "How new agents start is unchanged".into(),
            Self::CheckUpdates => "murmur could not look for a new version".into(),
            Self::Net(NetChange::Use { net }) => format!("This machine did not switch to {net}"),
            Self::Net(_) => "The trusted nets are unchanged".into(),
            Self::Web(true) => "The web page was not turned on".into(),
            Self::Web(false) => "The web page was not turned off".into(),
            Self::Revoke(phone) => format!("{phone} is still signed in"),
            Self::Page(ask) => match ask {
                PageAsk::Known { .. } => "The notice stays".into(),
                PageAsk::EndAll { .. } => "The devices are still signed in".into(),
                _ => "The machine that serves the page is unchanged".into(),
            },
            Self::RemoveMachine(machine) => format!("{machine} was not removed"),
            Self::Invite(_) => "No invitation was created".into(),
            Self::CancelInvitation(whom) => {
                format!("The invitation for {} still works", invited(whom.as_ref()))
            }
            Self::Accept => "This machine did not join the room".into(),
            Self::NameHuman(_) => "Your name is unchanged".into(),
            Self::RemoveHuman(human) => format!("{human} was not removed"),
            Self::Unlock => "The window stays locked".into(),
            Self::LogIn => "You are not logged in".into(),
            Self::SetPin(_) => "The PIN is unchanged".into(),
            Self::Dialog { agent, .. } => format!("Your answer to {agent} was not used"),
            Self::Wait => "murmur keeps asking about the lead".into(),
            Self::AllowStart(..) => "Whether Claude may start here is unchanged".into(),
            Self::Warnings(machine) => format!("The warnings of {machine} are unchanged"),
            Self::Afar { machine, .. } => format!("Nothing was changed on {machine}"),
            Self::SshWindow(on) => format!("No terminal opened on {on}"),
            Self::NotNow | Self::KeepStarts => "The question stays".into(),
            Self::Permits => "What is allowed on your machines is not known".into(),
            Self::Permit { machine, .. } => format!("What is allowed on {machine} is unchanged"),
            Self::Own(own) => own.failed(),
            Self::Backup(backing) => backing.failed(),
            Self::Nets(netting) => netting.failed(),
            Self::Manage(manage) => manage.failed(),
            Self::Router(routing) => routing.failed(),
            Self::Starting(starting) => starting.failed(),
            Self::Telling(telling) => telling.failed(),
            Self::Move(moved) => moved.failed(),
            Self::Driving(doing) => doing.failed(),
            Self::Share(sharing) => sharing.failed(),
            Self::Limiting { failed, .. } => failed.clone(),
            Self::Meet(meeting) => meeting.failed(),
            Self::Way(way) => way.failed(),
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
            Self::Answer(_, agent, _) => format!("Answered {agent}"),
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
            Self::Sounds(sounding) => sounding.succeeded(),
            Self::FastSending(true) => "Faster sending is on".into(),
            Self::FastSending(false) => "Faster sending is off".into(),
            Self::Limits => "Storage limits changed".into(),
            Self::Task {
                key: Some(key),
                said,
            } => format!("{said} {key}"),
            Self::Level { said, .. } | Self::Limiting { done: said, .. } => said.clone(),
            Self::Task { said, .. } => (*said).into(),
            Self::NewTask { .. } => "Created the task".into(),
            Self::GiveNew { key, to } => format!("Created {key} and gave it to {to}"),
            Self::RefreshTasks => "Looking in Plane".into(),
            Self::Plane(tied) => tied.succeeded(),
            Self::AnswerUpdate {
                version,
                answer,
                is_new,
            } => updates::answered(version, *answer, *is_new),
            Self::LookForUpdates(true) => "murmur looks once a day".into(),
            Self::LookForUpdates(false) => "murmur does not look any more".into(),
            Self::AgentsReadLog(true) => "Your agents may read the log".into(),
            Self::AgentsReadLog(false) => "Your agents may not read the log any more".into(),
            Self::StartWindows(true) => "New agents get a terminal window".into(),
            Self::StartWindows(false) => "New agents run in the background".into(),
            Self::CheckUpdates => updates::checked(reply),
            Self::Net(change) => net(change),
            Self::Web(true) => "The web page is on".into(),
            Self::Web(false) => "The web page is off".into(),
            Self::Revoke(phone) => format!("{phone} is signed out"),
            Self::Page(ask) => match ask {
                PageAsk::Move { to: Some(to) } => {
                    format!("{to} gets the page. This takes some seconds")
                }
                PageAsk::Move { to: None } => "murmur picks the machine".into(),
                PageAsk::Never { machine, never } => match never {
                    true => format!("{machine} does not serve the page any more"),
                    false => format!("{machine} may serve the page"),
                },
                PageAsk::EndAll { .. } => "All devices are signed out".into(),
                PageAsk::Known { .. } | PageAsk::SignIn { .. } => "The device is yours".into(),
            },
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
            Self::LogIn => "Logged in".into(),
            Self::SetPin(PinChange::Set) => "PIN set".into(),
            Self::SetPin(PinChange::Change | PinChange::Forgot) => "PIN changed".into(),
            Self::SetPin(PinChange::Remove) => "PIN removed".into(),
            Self::Dialog { agent, reply, .. } => match reply {
                DialogReply::Picks(_) => format!("Answered {agent}"),
                DialogReply::Allow(true) => format!("Allowed it for {agent}"),
                DialogReply::Allow(false) => format!("Denied it to {agent}"),
            },
            Self::Wait => "Waiting for the lead".into(),
            Self::AllowStart(machine, true) => format!("A Claude may start on {machine}"),
            Self::AllowStart(machine, false) => format!("No Claude starts on {machine}"),
            Self::Warnings(machine) => format!("The warnings of {machine} are changed"),
            Self::Afar { machine, done, .. } => format!("{done} on {machine}"),
            Self::SshWindow(on) => format!("The terminal opens on {on}"),
            Self::NotNow => "Not asked again. You find it on the page of the machine".into(),
            Self::KeepStarts => "The permission stays".into(),
            Self::Permits => String::new(),
            Self::Permit { machine, allowed } => match allowed {
                true => format!("Your other machines can work on {machine}"),
                false => format!("Your other machines cannot work on {machine} any more"),
            },
            Self::Own(own) => own.succeeded(),
            Self::Backup(backing) => backing.succeeded(),
            Self::Nets(netting) => netting.succeeded(),
            Self::Manage(manage) => manage.succeeded(reply),
            Self::Router(routing) => routing.succeeded(),
            Self::Starting(starting) => starting.succeeded(),
            Self::Telling(telling) => telling.succeeded(),
            Self::Move(moved) => moved.succeeded(reply),
            Self::Driving(doing) => doing.succeeded(),
            Self::Share(sharing) => sharing.succeeded(),
            Self::Meet(meeting) => meeting.succeeded(),
            Self::Way(way) => way.succeeded(),
        }
    }
}
