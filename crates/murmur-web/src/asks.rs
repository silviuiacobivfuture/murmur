//! The groups of requests, one path for each. The page sends the `ask` of a
//! group as JSON. It always speaks for the Human: a page that could name an agent as
//! the sender would get around who may do what.

use std::time::Duration;

use murmur_proto::{
    AroundAsk, ArrangeAsk, BackupAsk, ChangeAsk, ClipAsk, ContextAsk, ControlAsk, DefaultsAsk,
    DriveAsk, FindAsk, HELP_SECONDS, LimitAsk, LogAsk, LoginAsk, PeopleAsk, PlaneAsk, Reply,
    Request, RoomAsk, RouteAsk, Secret, Sender, ShareAsk, SoundAsk, SshAsk, StartAsk, SubagentAsk,
    TaskAsk, UpdateAsk,
};
use serde::{Deserialize, de::DeserializeOwned};

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    owner::Owners,
    phones::Paired,
    respond::{Response, done, json},
};

/// Claude is asked who gets a message, for which the daemon waits 45 seconds.
const CHOOSING: Duration = Duration::from_secs(55);

/// Claude writes a text, perhaps on another machine, which gives up first.
const WRITING: Duration = Duration::from_secs(HELP_SECONDS + 60);

/// Another machine carries it out. The daemon gives up before.
const AFAR: Duration = Duration::from_secs(75);

/// A large backup is written, read or sent.
const BACKING: Duration = Duration::from_secs(30 * 60);

/// The paths below `/api/asks/`.
pub(crate) const GROUPS: [&str; 23] = [
    "room",
    "change",
    "task",
    "plane",
    "arrange",
    "updates",
    "defaults",
    "route",
    "context",
    "control",
    "start",
    "ssh",
    "subagents",
    "sounds",
    "find",
    "login",
    "share",
    "log",
    "drive",
    "backup",
    "people",
    "limits",
    "clip",
];

/// Access for another person, with the murmur password that was typed for it.
#[derive(Deserialize)]
struct Given<T> {
    #[serde(flatten)]
    ask: T,
    #[serde(default)]
    password: Option<Secret>,
}

impl From<Given<ShareAsk>> for (Request, Option<Secret>) {
    fn from(Given { ask, password }: Given<ShareAsk>) -> Self {
        (Request::Share(ask), password)
    }
}

impl From<Given<PeopleAsk>> for (Request, Option<Secret>) {
    fn from(Given { ask, password }: Given<PeopleAsk>) -> Self {
        (Request::People(ask), password)
    }
}

fn read<T: DeserializeOwned>(body: &[u8], group: fn(T) -> Request) -> Result<Request, WebError> {
    let mut request = group(parse(body)?);
    match &mut request {
        Request::Room(RoomAsk::Change { from, .. } | RoomAsk::UseTemplate { from, .. } | RoomAsk::LeadNotes { from, .. })
        | Request::Change(ChangeAsk::Ask { from, .. })
        | Request::Task(TaskAsk::Act { from, .. } | TaskAsk::Plan { from, .. })
        | Request::Context(ContextAsk::Set { from, .. } | ContextAsk::Propose { from, .. }) => {
            *from = Sender::User
        }
        Request::Start(StartAsk::Wish { from, .. }) => *from = Sender::User,
        // By the desktop part and the window that it opened.
        Request::Start(
            StartAsk::Desktop { .. }
            | StartAsk::Opened { .. }
            | StartAsk::Take { .. }
            | StartAsk::Ran { .. },
        )
        // It names files of the computer. `/api/person` takes uploads.
        | Request::People(PeopleAsk::Write { .. })
        // They need a program with a key, or are for an agent.
        | Request::Subagents(SubagentAsk::Take { .. } | SubagentAsk::Stop { .. })
        | Request::Drive(
            DriveAsk::Listen { .. }
            | DriveAsk::Tell { .. }
            | DriveAsk::Ran { .. }
            | DriveAsk::Freshed { .. },
        )
        | Request::Sounds(SoundAsk::Desk | SoundAsk::Used { .. })
        // The page is no place where the Human logs in or out: they signed in once.
        | Request::Login(LoginAsk::Key | LoginAsk::Use { .. } | LoginAsk::Out { .. })
        // What agents and the desktop part say of themselves. For the others see `log`.
        | Request::Log(LogAsk::Open { .. } | LogAsk::Close | LogAsk::Read { .. } | LogAsk::ByAgent { .. } | LogAsk::NotShown { .. } | LogAsk::CanShow | LogAsk::Clipboard(_))
        | Request::Ssh(SshAsk::Connect { .. } | SshAsk::Close { .. } | SshAsk::Result { .. })
        // Only the router itself hands on. What the Human writes to it comes by `/api/say`,
        // where files are uploads and no paths of this machine.
        | Request::Route(RouteAsk::HandOn { .. } | RouteAsk::Say { .. }) => {
            return Err(WebError::NotOffered);
        }
        // Without a name it would be the window.
        Request::Sounds(SoundAsk::Here { place, .. }) if place.is_empty() => {
            return Err(WebError::NotOffered);
        }
        _ => {}
    }
    Ok(request)
}

/// Whether it opens a machine for all that comes later.
fn opens(request: &Request) -> bool {
    matches!(
        request,
        Request::Start(StartAsk::Allow { allowed: true, .. })
            | Request::Ssh(SshAsk::Allow { allowed: true, .. })
    )
}

pub(crate) async fn handle(
    owners: &Owners,
    daemon: &Daemon,
    group: &str,
    body: &[u8],
    (paired, is_here): (&Paired, bool),
) -> Result<Response, WebError> {
    if group == "log"
        && let Some(answer) = owners.logs.handle(daemon, body, paired).await?
    {
        return Ok(answer);
    }
    let mut request = match group {
        "room" => read::<RoomAsk>(body, Request::Room),
        "change" => read::<ChangeAsk>(body, Request::Change),
        "task" => read::<TaskAsk>(body, Request::Task),
        "plane" => read::<PlaneAsk>(body, Request::Plane),
        "arrange" => read::<ArrangeAsk>(body, Request::Arrange),
        "updates" => read::<UpdateAsk>(body, Request::Updates),
        "defaults" => read::<DefaultsAsk>(body, Request::Defaults),
        "context" => read::<ContextAsk>(body, Request::Context),
        "route" => read::<RouteAsk>(body, Request::Route),
        "control" => read::<ControlAsk>(body, Request::Control),
        "start" => read::<StartAsk>(body, Request::Start),
        "ssh" => read::<SshAsk>(body, Request::Ssh),
        "subagents" => read::<SubagentAsk>(body, Request::Subagents),
        "drive" => read::<DriveAsk>(body, Request::Drive),
        "people" => read::<PeopleAsk>(body, Request::People),
        "share" => read::<ShareAsk>(body, Request::Share),
        "sounds" => read::<SoundAsk>(body, Request::Sounds),
        "find" => read::<FindAsk>(body, Request::Find),
        "login" => read::<LoginAsk>(body, Request::Login),
        "log" => read::<LogAsk>(body, Request::Log),
        "limits" => read::<LimitAsk>(body, Request::Limits),
        "backup" => read::<BackupAsk>(body, Request::Backup),
        "clip" => read::<ClipAsk>(body, Request::Clip),
        _ => Err(WebError::NotOffered),
    }?;
    // The page cannot say that it is another device.
    if let Request::Sounds(SoundAsk::Here { name, .. }) = &mut request {
        *name = paired.name.to_string();
    }
    if request.rule().manages || opens(&request) {
        let status = daemon.status().await?;
        let checked = owners.check_managing(daemon, &status, paired, is_here);
        checked.await?;
    }
    if matches!(request, Request::Share(ShareAsk::Give { .. })) {
        return owners
            .with_password::<Given<ShareAsk>>(daemon, body, AFAR)
            .await;
    }
    if matches!(
        request,
        Request::People(
            PeopleAsk::Lend { .. }
                | PeopleAsk::Around(AroundAsk::Yes { .. } | AroundAsk::AskAgent { .. })
        )
    ) {
        return owners
            .with_password::<Given<PeopleAsk>>(daemon, body, AFAR)
            .await;
    }
    let reply = match &request {
        // It takes long, and needs no PIN. On a connection of its own it holds up nothing.
        Request::Route(RouteAsk::Find { .. }) => daemon.ask_within(&request, CHOOSING).await?,
        // It waits for what the program says, so it must hold up nothing else. The ID is
        // enough for it, which only a page with the PIN gets.
        Request::Ssh(SshAsk::Terminal { act, .. }) if !act.needs_pin() => {
            daemon.ask_within(&request, AFAR).await?
        }
        // The password was typed for this alone, so nothing else may follow it. What needs none
        // looks for other machines, which takes long.
        Request::Login(LoginAsk::In { .. } | LoginAsk::Find | LoginAsk::Rooms) => {
            daemon.ask_within(&request, AFAR).await?
        }
        Request::Login(_) => owners.ask_within(daemon, &request, AFAR).await?,
        Request::Backup(_) => owners.ask_within(daemon, &request, BACKING).await?,
        // The other machine may need time, for example to test its hotkeys.
        Request::Control(_)
        | Request::Start(_)
        | Request::Ssh(_)
        | Request::Subagents(_)
        | Request::Drive(_)
        | Request::People(PeopleAsk::Around(_))
        | Request::Share(ShareAsk::Guest { .. }) => {
            owners.ask_within(daemon, &request, AFAR).await?
        }
        Request::Context(ContextAsk::Help(_)) => daemon.ask_within(&request, WRITING).await?,
        // The PIN of another room is no way around that of the page. The router sees all rooms.
        Request::Route(ask) if !matches!(ask, RouteAsk::Show) => {
            let status = daemon.status().await?;
            owners.check_page(daemon, &status, paired).await?;
            owners.ask_within(daemon, &request, AFAR).await?
        }
        _ => owners.ask(daemon, &request).await?,
    };
    match reply {
        Reply::Done => Ok(done()),
        Reply::Sent { messages } => json(&messages),
        Reply::Items { items } => json(&items),
        reply @ (Reply::ChangeWaits { .. }
        | Reply::Outcome(_)
        | Reply::Why(_)
        | Reply::Tasks(_)
        | Reply::Task(_)
        | Reply::Flows(_)
        | Reply::Levels(_)
        | Reply::Paces(_)
        | Reply::PlaneCheck(_)
        | Reply::PlaneProjects { .. }
        | Reply::PlaneAccounts { .. }
        | Reply::Templates { .. }
        | Reply::Claudes { .. }
        | Reply::Defaults { .. }
        | Reply::Release { .. }
        | Reply::Context(_)
        | Reply::Routed(_)
        | Reply::Control(_)
        | Reply::Start(_)
        | Reply::Ssh(_)
        | Reply::Login(_)
        | Reply::Router { .. }
        | Reply::RouteTargets { .. }
        | Reply::Handed(_)
        | Reply::Sounds(_)
        | Reply::Share(_)
        | Reply::Drive(_)
        | Reply::People(_)
        | Reply::Terminal(_)
        | Reply::Found(_)
        | Reply::Reaches { .. }
        | Reply::WhyGone(_)
        | Reply::LogLook(_)
        | Reply::Past(_)
        | Reply::Used(_)
        | Reply::Backup(_)) => json(&reply),
        _ => Err(unexpected()),
    }
}
