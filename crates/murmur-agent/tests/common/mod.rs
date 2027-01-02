//! A small daemon that follows the engine's rules for agents.
#![allow(dead_code, unused_imports)]

mod items;
pub mod logs;

pub mod mcp;
pub mod work;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use murmur_agent::Context;
use murmur_client::{Lines, Listener, Stream};
use murmur_core::{Address, MachineId, Policy, PolicySource, Resolved};
use murmur_proto::{
    AgentInfo, AgentStatus, Delivery, DialogReply, Failure, Item, MachineInfo, Reply, Request,
    Sent, Status, SubagentAsk, Versions,
};
use tokio::{sync::Notify, task::JoinHandle};

pub use items::{file, from_agent, id, item};

pub const DESK: MachineId = MachineId([0xd0; 32]);
pub const LAPTOP: MachineId = MachineId([0x1a; 32]);

#[derive(Default)]
pub struct State {
    pub agents: HashMap<String, AgentInfo>, // By their Claude session.
    pub ready: Vec<Item>,
    pub history: Vec<Item>,
    pub requests: Vec<Request>,
    pub waits: u32, // Counted, so that a newer one replaces an older one.
    pub approvals: Vec<Item>,
    /// How dialogs end. They stay open until it is set.
    pub dialog_ends: Option<Option<DialogReply>>,
    pub handover_by_key: HashMap<String, String>,
    /// Laptop has another version of murmur, so what is sent to it waits.
    pub versions: Option<Versions>,
    pub work: work::Work,
}

/// The key of a new agent that does not lead.
pub const JOINS: &str = "joins";

pub struct Fake {
    pub state: Arc<Mutex<State>>,
    pub changed: Arc<Notify>,
    pub context: Context,
    task: Option<JoinHandle<()>>,
    _folder: tempfile::TempDir,
}

impl Fake {
    pub async fn start() -> Self {
        let mut fake = Self::stopped();
        fake.restart().await;
        fake
    }

    pub fn stopped() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self {
            state: Arc::default(),
            changed: Arc::default(),
            context: Context {
                socket: folder.path().join("daemon.sock"),
                claude_session: Some("s1".into()),
                claude_pid: Some(std::process::id()),
                folder: PathBuf::from("/work/app"),
                launcher: None,
                start_key: None,
                has_terminal: true,
                texts: Default::default(),
            },
            task: None,
            _folder: folder,
        }
    }

    pub async fn restart(&mut self) {
        self.stop().await;
        let mut listener = Listener::bind(&self.context.socket).await.unwrap();
        let (state, changed) = (self.state.clone(), self.changed.clone());
        self.task = Some(tokio::spawn(async move {
            // Dropped with this task, which closes every connection.
            let mut clients = tokio::task::JoinSet::new();
            loop {
                let stream = listener.accept().await.unwrap();
                clients.spawn(serve(stream, state.clone(), changed.clone()));
            }
        }));
    }

    pub async fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            let _ = task.await;
        }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn enable(&self, session: &str, name: &str) {
        self.state().agents.insert(session.into(), agent(name));
    }

    pub fn arrive(&self, item: Item) {
        self.state().ready.push(item);
        self.changed.notify_waiters();
    }

    /// Returns once `count` waits were made.
    pub async fn waits(&self, count: u32) {
        for _ in 0..500 {
            if self.state().waits >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no wait arrived");
    }

    pub fn turns(&self) -> Vec<(bool, bool, String, Option<String>)> {
        let turn = |request: &Request| match request.clone() {
            Request::Turn {
                working,
                by_user,
                activity,
                title,
                ..
            } => Some((working, by_user, activity.unwrap_or_default(), title)),
            _ => None,
        };
        self.state().requests.iter().filter_map(turn).collect()
    }
}

async fn serve(stream: Stream, state: Arc<Mutex<State>>, changed: Arc<Notify>) {
    let mut lines = Lines::new(stream);
    let mut handed = Vec::new();
    loop {
        let Ok(Some(request)) = lines.read::<Request>().await else {
            // Nobody has these, so they stay ready.
            let mut state = state.lock().unwrap();
            handed.append(&mut state.ready);
            state.ready = handed;
            changed.notify_waiters();
            return;
        };
        handed.clear();
        // The only one without a reply.
        if request == Request::Received {
            continue;
        }
        let is_for_agent = matches!(
            request,
            Request::Receive { .. } | Request::Wait { .. } | Request::Subagents(_)
        );
        state.lock().unwrap().requests.push(request.clone());
        let reply = match request {
            Request::Wait { claude_session } => wait(&claude_session, &state, &changed).await,
            Request::OpenDialog { claude_session, .. } => dialog(&claude_session, &state).await,
            request => answer(&mut state.lock().unwrap(), request),
        };
        if let Reply::Items { items } = &reply
            && is_for_agent
        {
            handed.clone_from(items);
        }
        // If this fails, so does the next read.
        let _ = lines.write(&reply).await;
    }
}

async fn wait(session: &str, state: &Mutex<State>, changed: &Notify) -> Reply {
    let ticket = {
        let mut state = state.lock().unwrap();
        state.waits += 1;
        state.waits
    };
    changed.notify_waiters();
    loop {
        let change = changed.notified();
        {
            let mut state = state.lock().unwrap();
            if !state.agents.contains_key(session) {
                return not_enabled();
            }
            if state.waits != ticket {
                return Reply::Items { items: vec![] };
            }
            if !state.ready.is_empty() {
                let items = std::mem::take(&mut state.ready);
                return Reply::Items { items };
            }
        }
        // Looks again now and then, in case a change came in between.
        let _ = tokio::time::timeout(Duration::from_millis(20), change).await;
    }
}

async fn dialog(session: &str, state: &Mutex<State>) -> Reply {
    loop {
        {
            let state = state.lock().unwrap();
            if !state.agents.contains_key(session) {
                return not_enabled();
            }
            if let Some(answer) = state.dialog_ends.clone() {
                return Reply::DialogAnswered { answer };
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn answer(state: &mut State, request: Request) -> Reply {
    match request {
        Request::Status => Reply::Status(status(state)),
        Request::Handover { key, .. } => Reply::Handover {
            joined: key == JOINS,
            text: state.handover_by_key.remove(&key).unwrap_or_default(),
        },
        Request::Turn {
            claude_session,
            working,
            activity,
            title,
            ..
        } => match state.agents.get_mut(&claude_session) {
            Some(agent) => {
                agent.status = if working {
                    AgentStatus::Working
                } else {
                    AgentStatus::Idle
                };
                if let Some(activity) = activity {
                    agent.activity = activity;
                }
                retitle(agent, title);
                Reply::Done
            }
            None => not_enabled(),
        },
        Request::EnableAgent {
            claude_session,
            name,
            title,
            ..
        } => {
            let entry = state
                .agents
                .entry(claude_session)
                .or_insert_with(|| agent("app"));
            retitle(entry, title);
            if let Some(name) = name {
                entry.name = name;
            }
            let address = Address {
                agent: entry.name.clone(),
                machine: "desk".parse().unwrap(),
            };
            Reply::Enabled { address }
        }
        Request::FindAgent { claude_session } => match state.agents.get(&claude_session) {
            Some(agent) => Reply::Enabled {
                address: Address {
                    agent: agent.name.clone(),
                    machine: "desk".parse().unwrap(),
                },
            },
            None => not_enabled(),
        },
        Request::AgentOffline { claude_session } => match state.agents.get_mut(&claude_session) {
            Some(agent) => {
                agent.status = AgentStatus::Offline;
                Reply::Done
            }
            None => not_enabled(),
        },
        Request::DisableAgent { claude_session } => match state.agents.remove(&claude_session) {
            Some(_) => Reply::Done,
            None => not_enabled(),
        },
        Request::Receive { claude_session } => match state.agents.get(&claude_session) {
            Some(_) => Reply::Items {
                items: std::mem::take(&mut state.ready),
            },
            None => not_enabled(),
        },
        Request::Subagents(ask) => match state.agents.get(ask.claude_session().unwrap()) {
            Some(_) if matches!(ask, SubagentAsk::Stop { ends: true, .. }) => {
                Reply::Items { items: vec![] }
            }
            Some(_) => Reply::Items {
                items: std::mem::take(&mut state.ready),
            },
            None => not_enabled(),
        },
        Request::Send { .. } => Reply::Sent {
            messages: vec![Sent {
                id: id(DESK, 7),
                to: "reviewer@laptop".parse().unwrap(),
                state: match state.versions {
                    Some(_) => Delivery::Queued,
                    None => Delivery::AwaitingApproval,
                },
            }],
        },
        Request::History { limit, .. } => Reply::Items {
            items: state.history.iter().take(limit.into()).cloned().collect(),
        },
        Request::SaveFile { folder, .. } => Reply::Saved {
            path: folder.join("a.txt"),
        },
        Request::Log(ask) => logs::answer(state, &ask),
        request => state.work.answer(&request),
    }
}

fn retitle(agent: &mut AgentInfo, title: Option<String>) {
    if let Some(title) = title.filter(|title| *title != agent.title) {
        agent.name = title.to_lowercase().replace(' ', "-").parse().unwrap();
        agent.title = title;
    }
}

pub fn not_enabled() -> Reply {
    Reply::Failed(Failure {
        code: "agent.not_enabled".into(),
        message: "this Claude instance is not in the murmur room".into(),
        why: "agents take part only after they are enabled".into(),
        fix: "run /murmur in that Claude instance".into(),
    })
}

fn status(state: &State) -> Status {
    let machine = |id, name: &str, agents| MachineInfo {
        id,
        name: name.parse().unwrap(),
        is_this: id == DESK,
        online: id == DESK,
        round_trip_micros: None,
        queued: 0,
        agents,
        facts: None,
        human: None,
        is_foreign: false,
    };
    let mut own: Vec<_> = state.agents.values().cloned().collect();
    own.sort_by(|a, b| a.name.cmp(&b.name));
    Status {
        version: "0.1.0".into(),
        room: Some("home".parse().unwrap()),
        machines: vec![
            machine(DESK, "desk", own),
            machine(LAPTOP, "laptop", vec![agent("reviewer")]),
        ],
        settings: state.work.settings.clone(),
        tasks: state.work.tasks.clone(),
        approvals: state.approvals.clone(),
        web: None,
        pin_set: false,
        problems: Vec::new(),
        lead: state.work.lead.clone(),
        popups: Default::default(),
        fast_sending: false,
        net: None,
        visits: Vec::new(),
        roles: murmur_proto::Roles::default(),
        versions: state.versions.clone(),
        ..Status::default()
    }
}

pub fn agent(name: &str) -> AgentInfo {
    AgentInfo {
        name: name.parse().unwrap(),
        title: String::new(),
        status: AgentStatus::Idle,
        policy: Resolved {
            policy: Policy::Ask,
            source: PolicySource::Default,
        },
        folder: "/work".into(),
        activity: "Earlier work".into(),
        since: 0,
        joined: 0,
        hue: None,
    }
}
