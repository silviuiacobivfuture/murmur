//! Things the Human asked for, and how their results are described.

mod net;
mod sent;

use murmur_core::{Address, Label, Popups, Recipient};
use murmur_proto::{DialogReply, EntryId, NetChange, PageAsk, Reply, UpdateAnswer};

use crate::{
    driving::Doing,
    look,
    manage::Manage,
    model::Model,
    moving::request::Moved,
    outbox::Change,
    own::Own,
    persons::Meeting,
    router::Routing,
    setup::Tied,
    share::Sharing,
    sounds::Sounding,
    starting::Starting,
    text,
    texts::Telling,
    views::{humans::invited, updates},
    ways::Way,
};

use net::net;
pub use net::show_path;
use sent::{again, sent};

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
    /// With what the Human said.
    Answer(EntryId, Address, String),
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
    Sounds(Sounding),
    /// Of what this machine keeps.
    Limits,
    /// What the Human does to a task. `None` for a new one.
    Task {
        key: Option<String>,
        said: &'static str,
    },
    /// What murmur checks in a project, and what is said afterwards.
    Level {
        key: String,
        said: String,
    },
    /// A new one, which this agent gets next.
    NewTask {
        to: Address,
    },
    /// The second half of that.
    GiveNew {
        key: String,
        to: Address,
    },
    RefreshTasks,
    Plane(Tied),
    Backup(crate::backup::Backing),
    AnswerUpdate {
        version: String,
        answer: UpdateAnswer,
        is_new: bool,
    },
    LookForUpdates(bool),
    CheckUpdates,
    AgentsReadLog(bool),
    Net(NetChange),
    Revoke(Label),
    /// Which machine serves the page, and which devices are signed in there.
    Page(PageAsk),
    RemoveMachine(Label),
    /// Of another Human, or of a machine of this one.
    Invite(Option<Label>),
    CancelInvitation(Option<Label>),
    /// Of somebody else, to their room.
    Accept,
    NameHuman(Label),
    RemoveHuman(Label),
    Unlock,
    LogIn,
    /// The password and the machines of the Human.
    Own(Own),
    SetPin(PinChange),
    /// What Claude Code asked for this agent.
    Dialog {
        dialog: EntryId,
        agent: String,
        reply: DialogReply,
    },
    /// A new lead on this machine.
    Start(Label),
    /// For the lead to come back.
    Wait,
    /// Whether a Claude may be started on this machine.
    AllowStart(Label, bool),
    /// When this machine warns.
    Warnings(Label),
    /// A machine changes something of its own, asked from here.
    Afar {
        machine: Label,
        done: &'static str,
        /// To ask for once more, if the machine says first what happens.
        again: Option<Box<crate::machines::afar::Change>>,
    },
    /// Opens a terminal, in a window on this machine.
    SshWindow(Label),
    /// The offer to open this machine is not made again.
    NotNow,
    /// Starts stay allowed, now that murmur also starts leads.
    KeepStarts,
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
    /// About a text for agents.
    Telling(Box<Telling>),
    /// An agent that goes to another room.
    Move(Moved),
    /// What is set or run in an agent.
    Driving(Box<Doing>),
    /// A room that two people control.
    Share(Sharing),
    Meet(Meeting),
    /// A text for the clipboard, or an agent that goes on.
    Way(Way),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinChange {
    Set,
    Change,
    Remove,
    /// A new one, with the murmur password in place of the old one.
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
            Self::Start(machine) => format!("No lead was started on {machine}"),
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
            Self::Manage(manage) => manage.failed(),
            Self::Router(routing) => routing.failed(),
            Self::Starting(starting) => starting.failed(),
            Self::Telling(telling) => telling.failed(),
            Self::Move(moved) => moved.failed(),
            Self::Driving(doing) => doing.failed(),
            Self::Share(sharing) => sharing.failed(),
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
            Self::Level { said, .. } => said.clone(),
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
            Self::Start(machine) => format!("Starting a new lead on {machine}"),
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
