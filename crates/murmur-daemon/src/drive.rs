//! What the Human sets and runs in an agent that is there: its model, its effort, and the
//! commands that begin with a slash. See `murmur_proto::DriveAsk`.
//!
//! The machine of the agent does it, and another one asks it through `control`, with the
//! proof that each change from afar needs. Here the plugin in the Claude carries it out
//! (`listen`). `kept` remembers what was chosen and what came of it. `rooms` has what new
//! agents start with. Nothing is ever typed into a terminal.

mod fresh;
mod kept;
mod listen;
mod parts;
mod rooms;
mod set;
mod values;

use std::sync::Arc;

use murmur_core::{Address, Label};
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_proto::{
    AgentAbout, AgentCommand, AgentSpent, AgentState, AgentStatus, CommandSource, ControlAsk,
    ControlReply, DriveAsk, DriveOrder, DriveReply, DriveWay, LiveParts, MAX_RUN_WORDS, Reply,
    Request, RunAsk, Usable, main_name, read_server,
};

pub(crate) use self::{
    kept::{State, flags, tuned},
    listen::listen,
    parts::{Yes, change},
    rooms::{heard, set as set_start_tune, stored as start_tune, with_defaults},
    set::{of_router, set},
};
use crate::{
    ControlError, DaemonError, DriveError,
    clients::By,
    control,
    house::{House, Room},
    hub::Hub,
    limits,
    requests::After,
    start,
};

/// More at once would only pile up behind the turn of the agent.
const MAX_OPEN: usize = 10;
/// Of the commands of Claude Code, those that only work in the conversation. All others can
/// change settings or files of the owner without a question.
const FOR_GUESTS: [&str; 17] = [
    "code-review",
    "compact",
    "context",
    "cost",
    "debug",
    "goal",
    "init",
    "loop",
    "plan",
    "recap",
    "review",
    "run",
    "security-review",
    "simplify",
    "subtask",
    "usage",
    "verify",
];

/// Who wants something of an agent here.
#[derive(Clone, Copy)]
pub(crate) enum Who<'a> {
    Human,
    /// With full access to the room, by name.
    Guest(Option<&'a Label>),
}

impl Who<'_> {
    fn is_guest(self) -> bool {
        matches!(self, Self::Guest(_))
    }
}

/// For the clients of this machine, and for those of another one through `control`.
pub(crate) async fn handle(
    house: &House,
    room: &Arc<Room>,
    ask: DriveAsk,
    by: By,
) -> Result<(Reply, After), DaemonError> {
    let hub = &room.hub;
    if let Some(agent) = ask.agent() {
        let machine = agent.machine.clone();
        let is_here = hub.with(|active| {
            let engine = &active.engine;
            engine.find_agent(agent)?;
            Ok::<_, DaemonError>(engine.own_machine(&machine)? == engine.id())
        })?;
        if !is_here {
            return there(house, room, machine, ask, by).await;
        }
    }
    let reply = match ask {
        DriveAsk::Look { agent } => {
            DriveReply::State(Box::new(look(hub, &agent.agent, Who::Human)?))
        }
        DriveAsk::Set { agent, set } => set::set(house, hub, &agent, set, Who::Human).await?,
        DriveAsk::Run { agent, run } => self::run(house, hub, &agent, run, Who::Human).await?,
        DriveAsk::Room => DriveReply::Room {
            tune: hub.with(|active| start_tune(&active.engine))?.1,
        },
        DriveAsk::SetRoom { tune } => {
            rooms::set(hub, tune)?;
            DriveReply::Set
        }
        DriveAsk::Tell {
            claude_session,
            told,
        } => {
            listen::tell(hub, &claude_session, told)?;
            return Ok((Reply::Done, After::Nothing));
        }
        DriveAsk::Ran {
            claude_session,
            id,
            how,
        } => {
            listen::ran(hub, &claude_session, &id, how)?;
            return Ok((Reply::Done, After::Nothing));
        }
        DriveAsk::Fresh { agent, fresh } => fresh::begin(hub, &agent, fresh)?,
        DriveAsk::Freshed {
            claude_session,
            id,
            to,
            why,
        } => {
            fresh::done(hub, &claude_session, &id, (to, &why))?;
            return Ok((Reply::Done, After::Nothing));
        }
        DriveAsk::Parts { agent } => {
            DriveReply::Parts(Box::new(parts::look(house, hub, &agent.agent).await?))
        }
        DriveAsk::ReadServer { text } => {
            let (name, scope, server) = read_server(&text.0)?;
            DriveReply::Server {
                name,
                scope,
                server: Box::new(server),
            }
        }
        DriveAsk::Change {
            agent,
            change,
            sure,
            password,
        } => {
            let yes = match sure {
                true => Yes::Here(&by, password),
                false => Yes::Asked,
            };
            parts::change(house, hub, &agent, *change, yes).await?
        }
        // The screen for it comes later.
        DriveAsk::Memory { .. } => return Err(ControlError::NotOffered.into()),
        // `clients` keeps that connection itself.
        DriveAsk::Listen { .. } => return Err(EngineError::Internal.into()),
    };
    Ok((Reply::Drive(reply), After::Nothing))
}

/// Has the machine of the agent do it, now or not at all.
async fn there(
    house: &House,
    room: &Arc<Room>,
    machine: Label,
    mut ask: DriveAsk,
    by: By,
) -> Result<(Reply, After), DaemonError> {
    // It proves who asks, and does not travel.
    let password = match &mut ask {
        DriveAsk::Change { password, .. } => password.take(),
        _ => None,
    };
    let ask = ControlAsk::Do {
        machine,
        room: None,
        change: Box::new(Request::Drive(ask)),
        sure: false,
        password,
    };
    match control::handle(house, room, ask, by).await? {
        (Reply::Control(ControlReply::Done { answer }), after) => Ok((*answer, after)),
        _ => Err(NetError::Incompatible.into()),
    }
}

/// An agent of this machine.
struct Here {
    session: String,
    status: AgentStatus,
    way: DriveWay,
}

fn find(hub: &Hub, agent: &Label) -> Result<Here, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let unknown = || {
            let machine = engine.last_name(engine.id())?;
            let agent = agent.clone();
            Some(EngineError::UnknownAgent(Address { agent, machine }))
        };
        let found = engine.session_named(agent);
        let session = found.ok_or_else(|| unknown().unwrap_or(EngineError::Internal))?;
        let agents = engine.agents().into_iter();
        let status = agents
            .filter(|one| one.name == *agent)
            .map(|one| one.status)
            .next()
            .unwrap_or(AgentStatus::Offline);
        let can_restart =
            || status == AgentStatus::Offline || hub.fleet.own(engine).restartable.contains(agent);
        let way = match hub.fleet.drive.is_listening(&session) {
            true => DriveWay::Live,
            false if can_restart() => DriveWay::Restart,
            false => DriveWay::Terminal,
        };
        Ok::<_, DaemonError>(Here {
            session,
            status,
            way,
        })
    })
    .map(|mut here| {
        if here.way == DriveWay::Terminal && start::is_in_background(hub, &here.session) {
            here.way = DriveWay::Restart;
        }
        here
    })
}

/// A mark of a conversation, which says nothing about it.
fn mark(session: &str) -> String {
    let hash = blake3::hash(session.as_bytes());
    hash.to_hex().as_str()[..16].to_owned()
}

pub(crate) fn look(hub: &Hub, agent: &Label, who: Who<'_>) -> Result<AgentState, DaemonError> {
    let here = find(hub, agent)?;
    let kept = hub.with(|active| kept::of(&active.engine, &here.session))?;
    let known = hub.fleet.drive.known(&here.session);
    let problem = no_way(&here, agent).map(|error| (&DaemonError::from(error)).into());
    let (used, about) = match who {
        Who::Human => private(hub, agent, &here.session, known.parts)?,
        Who::Guest(_) => (None, None),
    };
    let mut commands = known.commands;
    if who.is_guest() {
        commands.iter_mut().for_each(for_guest);
    }
    Ok(AgentState {
        conversation: mark(&here.session),
        way: here.way,
        now: kept.tunes.agent.or(&known.own),
        subagents: known.subagents,
        problem,
        commands,
        used,
        about,
        runs: kept.seen(hub.fleet.drive.is_listening(&here.session)),
        chosen: kept.tunes,
    })
}

type Private = (Option<Box<AgentSpent>>, Option<Box<AgentAbout>>);

/// What only the Human of this machine sees: what it used, and where it runs.
fn private(
    hub: &Hub,
    agent: &Label,
    session: &str,
    parts: Option<LiveParts>,
) -> Result<Private, DaemonError> {
    let knows_servers = parts.is_some();
    let parts = parts.unwrap_or_default();
    let state = |word: String| serde_json::from_value(word.into()).unwrap_or_default();
    let servers = parts.servers.into_iter();
    hub.with(|active| {
        let engine = &active.engine;
        let mut all = engine.agents().into_iter();
        let folder = all.find(|one| one.name == *agent).map(|one| one.folder);
        let about = AgentAbout {
            folder: folder.unwrap_or_default(),
            version: parts.version,
            account: limits::kind_of(engine, session),
            servers: servers.map(|one| (one.name, state(one.state))).collect(),
            knows_servers,
        };
        let used = limits::spent(engine, session);
        Ok::<_, DaemonError>((Some(Box::new(used)), Some(Box::new(about))))
    })
}

/// Why no command can run in it now.
fn no_way(here: &Here, agent: &Label) -> Option<DriveError> {
    match (here.way, here.status) {
        (DriveWay::Live, _) => None,
        (_, AgentStatus::Offline) => Some(DriveError::Offline(agent.to_string())),
        _ => Some(DriveError::NotThere(agent.to_string())),
    }
}

fn for_guest(command: &mut AgentCommand) {
    // They show what belongs to the owner.
    command.screen = None;
    let is_own = command.source == CommandSource::BuiltIn
        && !matches!(command.usable, Usable::Blocked { .. } | Usable::Chooser)
        && !FOR_GUESTS.contains(&command.name.as_str());
    if is_own {
        command.usable = Usable::Blocked {
            why: "It can change settings or files of the owner.".into(),
            instead: "Ask the owner of this machine.".into(),
        };
    }
}

/// Runs a command in the conversation that the Human saw, or in none.
pub(crate) async fn run(
    house: &House,
    hub: &Hub,
    agent: &Address,
    ask: RunAsk,
    who: Who<'_>,
) -> Result<DriveReply, DaemonError> {
    let here = find(hub, &agent.agent)?;
    let words = ask.words.trim().to_owned();
    if ask.conversation != mark(&here.session) {
        return Err(DriveError::Moved(agent.agent.to_string()).into());
    }
    if let Some(error) = no_way(&here, &agent.agent) {
        return Err(error.into());
    }
    if words.len() > MAX_RUN_WORDS {
        return Err(DriveError::TooLong.into());
    }
    let all = hub.fleet.drive.known(&here.session).commands;
    let named = |name: &str| all.iter().find(|one| one.name == name).cloned();
    let found = named(&ask.command).or_else(|| named(main_name(&ask.command)));
    let mut command = found.ok_or_else(|| DriveError::Unknown {
        agent: agent.agent.to_string(),
        command: ask.command.clone(),
    })?;
    if who.is_guest() {
        for_guest(&mut command);
    }
    let name = command.name;
    match command.usable {
        Usable::Blocked { why, instead } => {
            return Err(DriveError::Blocked {
                command: name,
                why,
                instead,
            }
            .into());
        }
        Usable::WithWords { why } if words.is_empty() => {
            return Err(DriveError::WordsNeeded { command: name, why }.into());
        }
        Usable::Chooser => return set::choose(house, hub, agent, (&name, &words), who).await,
        Usable::WithWords { .. } | Usable::Runs => {}
    }
    let id = start::letters::<8>()?;
    let run = kept::begun(&id, &name, &words, who);
    hub.with(|active| {
        kept::change(&active.engine, &here.session, |kept| {
            if kept.runs.iter().filter(|run| run.state.is_open()).count() >= MAX_OPEN {
                return Err(DriveError::Busy(agent.agent.to_string()).into());
            }
            kept.add(run);
            Ok(())
        })
    })?;
    let order = DriveOrder::Run {
        id: id.clone(),
        command: name,
        words,
    };
    // It is sent once. If nobody took it, it never runs later.
    if !hub.fleet.drive.send(&here.session, order) {
        listen::lost(hub, &here.session)?;
    }
    hub.fleet.drive.touch(&here.session);
    hub.changed();
    Ok(DriveReply::Began { id })
}
