//! Starting agents as a daemon answers about it. The tests of the window use it too.

#[path = "drive.rs"]
pub mod drive;
#[path = "sounds.rs"]
pub mod sounds;
#[path = "subagents.rs"]
pub mod subagents;
#[path = "texts.rs"]
pub mod texts;
#[path = "wishes.rs"]
mod wishes;

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::Label;
use murmur_proto::{
    ArrangeAsk, ControlAsk, ControlReply, Delivery, EntryId, Facts, Failure, FoundClaude, Reply,
    Request, Sent, StartAsk, StartFolder, StartFolders, StartInfo, StartList, StartPlace,
    StartReply, StartStep, StartedAgent, Status, SubagentAsk, start_terms,
};

pub use self::wishes::{asked, wish};
use super::permits;

pub const PIN: &str = "1234";
pub const MINUTE: u64 = 60_000;

pub fn now() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    elapsed.as_millis().try_into().unwrap()
}

pub fn failure(code: &str, message: &str, why: &str, fix: &str) -> Failure {
    Failure {
        code: code.into(),
        message: message.into(),
        why: why.into(),
        fix: fix.into(),
    }
}

/// What the machines allow, and what goes wrong there.
#[derive(Default)]
pub struct Starting {
    pub allowed: Vec<Label>,
    pub texts: Option<texts::Texts>,
    /// Nothing can start at all.
    pub missing: Option<Failure>,
    pub no_window: Option<Failure>,
    /// Answers each start with this.
    pub refuse: Option<Failure>,
    /// The first yes from another machine needs the password.
    pub password: bool,
    pub sounds: sounds::Sounds,
    pub drive: drive::Driving,
    begun: u32,
    /// What the Human allowed, and what the machines say about themselves.
    pub open: permits::Open,
}

impl Starting {
    /// Allowed on this machine only.
    pub fn on(machine: &str) -> Self {
        Self {
            allowed: vec![machine.parse().unwrap()],
            ..Self::default()
        }
    }
}

fn folder(path: &str, trusted: bool, allowed: bool) -> StartFolder {
    StartFolder {
        path: format!("/home/dev/{path}"),
        name: path.rsplit('/').next().unwrap().into(),
        trusted,
        allowed,
    }
}

fn place(starting: &Starting, machine: &Label) -> StartPlace {
    let any = StartFolders {
        any: true,
        ..StartFolders::default()
    };
    StartPlace {
        allowed: starting.allowed.contains(machine),
        is_paused: false,
        folders: StartFolders::default(),
        terms: start_terms(machine.as_str(), &StartFolders::default()),
        terms_any: start_terms(machine.as_str(), &any),
        terminal: starting.no_window.is_none().then(|| "ghostty".into()),
        no_window: starting.no_window.clone(),
        background: true,
        missing: starting.missing.clone(),
        home: "/home/dev".into(),
        recent: vec![
            folder("projects/shop", true, true),
            folder("projects/shop-api", true, true),
            folder("projects/coffee-site", false, true),
            folder("notes", true, false),
        ],
    }
}

fn browse(from: Option<&str>) -> StartList {
    let path = from.unwrap_or("/home/dev").replace('~', "/home/dev");
    let is_home = path == "/home/dev";
    let names: &[&str] = match path.as_str() {
        "/home/dev" => &["documents", "notes", "projects"],
        "/home/dev/projects" => &["coffee-site", "shop", "shop-api"],
        _ => &[],
    };
    let folder = |name: &&str| StartFolder {
        path: format!("{path}/{name}"),
        name: (*name).into(),
        trusted: false,
        allowed: format!("{path}/{name}").contains("projects"),
    };
    StartList {
        parent: (!is_home).then(|| path.rsplit_once('/').unwrap().0.into()),
        folders: names.iter().map(folder).collect(),
        path,
        more: false,
    }
}

pub fn facts<'a>(status: &'a mut Status, machine: &Label) -> &'a mut Facts {
    let mut machines = status.machines.iter_mut();
    let found = machines.find(|one| one.name == *machine).unwrap();
    found.facts.get_or_insert_default()
}

pub fn info(id: &str, name: &str, step: StartStep) -> StartInfo {
    StartInfo {
        id: id.into(),
        name: name.parse().ok(),
        lead: false,
        window: true,
        folder: "/home/dev/projects/shop".into(),
        step,
        since: now() - 4_000,
        failure: None,
        hint: None,
        wish: None,
    }
}

/// Puts a start into the state of a machine, in the place of one with the same ID.
pub fn put(status: &mut Status, machine: &str, info: StartInfo) {
    let starts = &mut facts(status, &machine.parse().unwrap()).starts;
    let now = &mut starts.get_or_insert_default().now;
    now.retain(|one| one.id != info.id);
    now.push(info);
}

/// Those that murmur started, with whether they have a window.
pub fn started(status: &mut Status, machine: &str, agent: &str, window: bool) {
    let starts = &mut facts(status, &machine.parse().unwrap()).starts;
    starts.get_or_insert_default().agents.push(StartedAgent {
        agent: agent.parse().unwrap(),
        window,
    });
}

pub fn answer(starting: &mut Starting, status: &mut Status, request: &Request) -> Reply {
    let ask = match request {
        Request::Subagents(SubagentAsk::Tell { agent, .. }) => {
            return Reply::Sent {
                messages: vec![Sent {
                    id: EntryId {
                        author: status.machines[0].id,
                        sequence: 7001,
                    },
                    to: agent.clone(),
                    state: Delivery::Ready,
                }],
            };
        }
        Request::Context(ask) => {
            let texts = &mut starting.texts;
            let texts = texts.get_or_insert_with(|| texts::Texts::sample(status));
            return texts::answer(texts, status, ask);
        }
        Request::Control(ask) => return control(starting, status, ask),
        Request::Sounds(ask) => return starting.sounds.answer(status, ask),
        Request::Drive(ask) => return drive::answer(&mut starting.drive, ask),
        Request::Ssh(ask) => return permits::ssh(&mut starting.open, ask),
        Request::Start(ask) => ask,
        _ => return Reply::Done,
    };
    let is_start = matches!(
        ask,
        StartAsk::New { .. } | StartAsk::Again { .. } | StartAsk::Show { .. }
    );
    if let Some(failure) = starting.refuse.clone().filter(|_| is_start) {
        return Reply::Failed(failure);
    }
    let mut begin = |starting: &mut Starting, machine: &Label, name: Option<&Label>, window| {
        starting.begun += 1;
        let id = format!("s{}", starting.begun);
        let mut begun = info(&id, "", StartStep::Asked);
        (begun.name, begun.window, begun.since) = (name.cloned(), window, now());
        put(status, machine.as_str(), begun);
        StartReply::Begun { id }
    };
    Reply::Start(match ask {
        StartAsk::Look { machine } => StartReply::Place(Box::new(place(starting, machine))),
        StartAsk::Browse { folder, .. } => StartReply::Folders(browse(folder.as_deref())),
        StartAsk::New { machine, agent } => {
            begin(starting, machine, agent.name.as_ref(), agent.window)
        }
        StartAsk::Again { agent, window } => {
            begin(starting, &agent.machine, Some(&agent.agent), *window)
        }
        StartAsk::Show { agent } => begin(starting, &agent.machine, Some(&agent.agent), true),
        StartAsk::Answer {
            machine, id, agent, ..
        } => {
            let answered = match agent {
                Some(agent) => begin(starting, machine, agent.name.as_ref(), agent.window),
                None => StartReply::Done,
            };
            if let Some(starts) = &mut facts(status, machine).starts {
                starts.now.retain(|one| one.id != *id);
            }
            answered
        }
        StartAsk::Wish { .. } => StartReply::Begun { id: "w9".into() },
        _ => StartReply::Done,
    })
}

/// What another machine does for the page, as far as these screens need it.
fn control(starting: &mut Starting, status: &mut Status, ask: &ControlAsk) -> Reply {
    match ask {
        ControlAsk::Permit {
            machine,
            allowed,
            password,
            ..
        } => {
            if starting.password && *allowed && password.is_none() {
                return Reply::Failed(failure(
                    "proof.password",
                    &format!("{machine} wants the password of the room as well"),
                    "it does not know yet that this PIN is yours",
                    "type the password of the room",
                ));
            }
            let reply = permits::answer(&mut starting.open, status, ask);
            if matches!(reply, Reply::Control(_)) {
                starting.allowed.retain(|one| one != machine);
                if *allowed {
                    starting.allowed.push(machine.clone());
                }
            }
            reply
        }
        ControlAsk::Do {
            machine, change, ..
        } => {
            let answer = match &**change {
                Request::Arrange(ArrangeAsk::FindClaudes)
                    if !starting.allowed.contains(machine) =>
                {
                    return Reply::Failed(failure(
                        "control.not_allowed",
                        &format!("{machine} takes no changes from other machines"),
                        "you did not say yes for that machine yet, or took it back",
                        "allow it",
                    ));
                }
                Request::Arrange(ArrangeAsk::FindClaudes) => Reply::Claudes {
                    claudes: vec![FoundClaude {
                        claude_session: format!("there-{machine}"),
                        title: "Price list".into(),
                        folder: "/home/dev/projects/prices".into(),
                        is_open: true,
                        agent: None,
                    }],
                    failure: None,
                },
                Request::EnableAgent { .. } | Request::Sounds(_) => Reply::Done,
                Request::Plane(_) => match super::board::answer(status, change) {
                    refused @ Reply::Failed(_) => return refused,
                    answer => {
                        if let Some(plane) = &mut status.plane
                            && matches!(answer, Reply::Done)
                            && !plane.keepers.contains(&machine.to_string())
                        {
                            plane.keepers.push(machine.to_string());
                        }
                        answer
                    }
                },
                _ => return permits::answer(&mut starting.open, status, ask),
            };
            Reply::Control(ControlReply::Done {
                answer: Box::new(answer),
            })
        }
        _ => permits::answer(&mut starting.open, status, ask),
    }
}

/// Commands of `examples/preview.rs`.
pub fn play(command: &str, starting: &mut Starting, status: &mut Status) -> bool {
    let this = status.machines[0].name.clone();
    let on = this.as_str();
    let all: Vec<Label> = status.machines.iter().map(|one| one.name.clone()).collect();
    let agent = status.machines[0].agents[0].name.clone();
    let mut shown = info("p1", "shop", StartStep::Asked);
    match command {
        "sounds deaf" => starting.sounds.deaf = true,
        "sounds page" => starting.sounds.page = true,
        "start allow" => starting.allowed = all,
        "start missing" => starting.missing = Some(no_claude()),
        "start no-window" => starting.no_window = Some(no_screen()),
        "start refuse" => starting.refuse = Some(no_folder()),
        "start mend" => (starting.missing, starting.refuse) = (None, None),
        "start password" => starting.password = true,
        "start wish" => wish(status, on),
        "asked" => asked(status),
        "start background" => started(status, on, agent.as_str(), false),
        "subagents" => subagents::subagents(status, on, agent.as_str()),
        "stopped" => {
            let second = status.machines[0].agents[1].name.clone();
            subagents::stopped(status, on, second.as_str());
        }
        "start opened" | "start running" | "start joined" | "start failed" | "start hint" => {
            shown.step = match &command[6..] {
                "running" => StartStep::Running,
                "joined" => StartStep::Joined,
                _ => StartStep::Opened,
            };
            shown.failure = (command == "start failed").then(not_signed_in);
            shown.hint = (command == "start hint").then(trust);
            let starts = facts(status, &this).starts.get_or_insert_default();
            // The one that a page began goes on.
            if let Some(last) = starts.now.iter_mut().rfind(|one| one.wish.is_none()) {
                (shown.id, shown.name) = (last.id.clone(), last.name.clone());
                *last = shown;
            } else {
                starts.now.push(shown);
            }
        }
        text => {
            let texts = &mut starting.texts;
            let texts = texts.get_or_insert_with(|| texts::Texts::sample(status));
            return texts::play(text, texts, status);
        }
    }
    true
}

pub fn no_claude() -> Failure {
    failure(
        "start.claude_missing",
        "Claude Code is not installed on this machine",
        "murmur found no program called claude",
        "install it from claude.com, then try again",
    )
}

pub fn no_screen() -> Failure {
    failure(
        "start.no_desktop",
        "no window can open on this machine",
        "nobody is signed in at its screen",
        "start the agent without a window",
    )
}

pub fn no_folder() -> Failure {
    failure(
        "start.folder",
        "the folder /home/dev/projects/shop is not there",
        "it was moved or removed",
        "choose another folder, or let murmur make it",
    )
}

pub fn not_signed_in() -> Failure {
    failure(
        "start.not_logged_in",
        "Claude Code is not signed in on this machine",
        "it asked for an account in its window",
        "sign in there, then try again",
    )
}

pub fn trust() -> Failure {
    failure(
        "start.trust",
        "Claude asks in its window if you trust the folder",
        "it was not used there before",
        "answer it at the machine",
    )
}
